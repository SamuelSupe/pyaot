//! Linux scatter/gather and ancillary data. No Python callback is invoked
//! between taking a descriptor borrow and the system call.
use super::*;
use std::alloc::{Layout, alloc_zeroed};
use std::os::fd::FromRawFd;
use std::{mem, ptr};

const HEADER: usize = size_of::<libc::cmsghdr>();
const ALIGN: usize = size_of::<usize>();
const LIMIT: usize = i32::MAX as usize;
const _: () = assert!(HEADER == ALIGN + 2 * size_of::<i32>());
fn aligned(n: usize) -> usize {
    n.next_multiple_of(ALIGN)
}
fn space(length: usize) -> Py<usize> {
    if length > LIMIT - aligned(HEADER + 1) {
        return Err(overflow("CMSG_SPACE() argument out of range"));
    }
    Ok(HEADER + aligned(length))
}
fn payload(size: usize) -> Py<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    // A very large receive limit should not touch every page if the next
    // datagram is tiny. Zeroing also covers header padding and MSG_TRUNC.
    let layout = Layout::array::<u8>(size).map_err(|_| err("MemoryError", ""))?;
    // SAFETY: the nonzero allocation uses the global allocator and exactly
    // the capacity, alignment and initialized element count adopted by Vec.
    let data = unsafe { alloc_zeroed(layout) };
    if data.is_null() {
        return Err(err("MemoryError", ""));
    }
    Ok(unsafe { Vec::from_raw_parts(data, size, size) })
}
fn control_bytes(vm: &mut Vm, items: &V) -> Py<Vec<u8>> {
    let mut bytes = Vec::new();
    for item in vm.collect_iter(items)? {
        let Some(Obj::Tuple(fields)) = item.storage().obj() else {
            return Err(ty("ancillary data must contain tuples"));
        };
        let [level, kind, value] = fields.as_slice() else {
            return Err(ty("ancillary data must contain 3-tuples"));
        };
        let (level, kind) = (number(level)?, number(kind)?);
        let data = vm.buffer_bytes(value)?;
        let size = space(data.len())?;
        let base = bytes.len();
        if base > LIMIT - size {
            return Err(overflow("too much ancillary data"));
        }
        bytes.py_reserve_exact(size)?;
        bytes.extend_from_slice(&(HEADER + data.len()).to_ne_bytes());
        bytes.extend_from_slice(&level.to_ne_bytes());
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(&data);
        bytes.resize(base + size, 0);
    }
    // Validate rights only after all iterable and buffer callbacks. A
    // callback may have closed a descriptor supplied by an earlier item.
    for (level, kind, range) in controls(&bytes) {
        if level == libc::SOL_SOCKET && kind == libc::SCM_RIGHTS {
            for raw in bytes[range].as_chunks_mut::<4>().0 {
                let id = i32::from_ne_bytes(*raw);
                let handle = vm.file_handle(id)?;
                let guard = handle.borrow();
                let fd = guard
                    .as_ref()
                    .ok_or_else(|| fd_error(libc::EBADF))?
                    .as_raw_fd();
                raw.copy_from_slice(&fd.to_ne_bytes());
            }
        }
    }
    Ok(bytes)
}
fn controls(bytes: &[u8]) -> Vec<(i32, i32, std::ops::Range<usize>)> {
    let mut cursor = 0;
    let mut parts = vec![];
    while let Some(chunk) = bytes.get(cursor..).filter(|s| s.len() >= HEADER) {
        // Parse by value: the Vec itself is not necessarily header-aligned.
        let len = usize::from_ne_bytes(chunk[..ALIGN].try_into().unwrap());
        if len < HEADER {
            break;
        }
        let level = i32::from_ne_bytes(chunk[ALIGN..ALIGN + 4].try_into().unwrap());
        let kind = i32::from_ne_bytes(chunk[ALIGN + 4..HEADER].try_into().unwrap());
        let end = cursor + len.min(chunk.len());
        parts.push((level, kind, cursor + HEADER..end));
        cursor = aligned(end);
    }
    parts
}
fn unpack_control(bytes: &[u8]) -> (V, Vec<File>) {
    let mut parts = vec![];
    let mut files = vec![];
    for (level, kind, range) in controls(bytes) {
        let data = &bytes[range];
        if level == libc::SOL_SOCKET && kind == libc::SCM_RIGHTS {
            for raw in data.as_chunks::<4>().0 {
                let fd = i32::from_ne_bytes(*raw);
                // SAFETY: only called on a successful recvmsg result. Each
                // complete SCM_RIGHTS entry is a new, uniquely owned fd.
                // Keep it under RAII until the output buffers are committed.
                files.push(unsafe { File::from_raw_fd(fd) });
            }
        }
        parts.push(V::tuple(vec![
            num(level),
            num(kind),
            V::bytes(data.to_vec()),
        ]))
    }
    (V::list(parts), files)
}
impl Vm {
    pub(super) fn send_message(&mut self, args: &[V]) -> Py {
        let data = self
            .collect_iter(&args[1])?
            .iter()
            .map(|b| self.buffer_bytes(b))
            .collect::<Py<Vec<_>>>()?;
        let mut iov = data
            .iter()
            .map(|b| libc::iovec {
                iov_base: b.as_ptr().cast_mut().cast(),
                iov_len: b.len(),
            })
            .collect::<Vec<_>>();
        let address = if args[4].is_none() {
            None
        } else {
            Some(address::from_value(self, &args[4])?)
        };
        let mut control = control_bytes(self, &args[2])?;
        let flags = number(&args[3])? | libc::MSG_NOSIGNAL;
        let handle = self.file_handle(number(&args[0])?)?;
        let guard = handle.borrow();
        let fd = guard
            .as_ref()
            .ok_or_else(|| fd_error(libc::EBADF))?
            .as_raw_fd();
        // SAFETY: zero represents an empty Linux msghdr. All input memory
        // remains live throughout sendmsg, which only reads the buffers.
        let mut header: libc::msghdr = unsafe { mem::zeroed() };
        header.msg_iov = iov.as_mut_ptr();
        header.msg_iovlen = iov.len();
        if let Some(peer) = &address {
            header.msg_name = peer.as_ptr().cast_mut().cast();
            header.msg_namelen = peer.len();
        }
        if !control.is_empty() {
            header.msg_control = control.as_mut_ptr().cast();
            header.msg_controllen = control.len();
        }
        let sent = unsafe { libc::sendmsg(fd, &header, flags) };
        if sent < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        Ok(num(sent as i64))
    }
    pub(super) fn receive_message(&mut self, args: &[V]) -> Py {
        let views = if let Some(Obj::Tuple(items)) = args[1].obj() {
            Some(items)
        } else {
            None
        };
        let total = if let Some(items) = views {
            if items.len() > libc::UIO_MAXIOV as usize {
                return Err(fd_error(libc::EMSGSIZE));
            }
            let mut total = 0usize;
            for obj in items {
                let Some(Obj::Memory(m)) = obj.obj() else {
                    return Err(ty("expected writable buffer"));
                };
                m.active()?;
                if m.readonly || !m.contiguous() {
                    return Err(ty("expected writable contiguous buffer"));
                }
                total = total
                    .checked_add(m.nbytes())
                    .ok_or_else(|| overflow("buffer size overflow"))?;
            }
            total
        } else {
            usize::try_from(args[1].as_i64()?)
                .map_err(|_| value_error("negative buffer size in recvmsg()"))?
        };
        let ancillary = args[2].as_i64()?;
        if !(0..=LIMIT as i64).contains(&ancillary) {
            return Err(value_error("invalid ancillary data buffer length"));
        }
        let flags = number(&args[3])?;
        let mut data = payload(total)?;
        let mut control = payload(ancillary as usize)?;
        let mut iov = libc::iovec {
            iov_base: data.as_mut_ptr().cast(),
            iov_len: total,
        };
        let handle = self.file_handle(number(&args[0])?)?;
        let guard = handle.borrow();
        let fd = guard
            .as_ref()
            .ok_or_else(|| fd_error(libc::EBADF))?
            .as_raw_fd();
        // SAFETY: the kernel can write at most the declared sizes. try_init
        // supplies zeroed sockaddr_storage with its capacity in *length.
        let ((count, used, status), peer) = unsafe {
            SockAddr::try_init(|peer, length| {
                let mut header: libc::msghdr = mem::zeroed();
                header.msg_name = peer.cast();
                header.msg_namelen = *length;
                header.msg_iov = ptr::from_mut(&mut iov);
                header.msg_iovlen = 1;
                if !control.is_empty() {
                    header.msg_control = control.as_mut_ptr().cast();
                    header.msg_controllen = control.len();
                }
                let count = libc::recvmsg(fd, &mut header, flags);
                if count < 0 {
                    return Err(io::Error::last_os_error());
                }
                *length = header.msg_namelen.min(*length);
                Ok((count as usize, header.msg_controllen, header.msg_flags))
            })
        }
        .map_err(os_error)?;
        drop(guard);
        control.truncate(used);
        let (ancillary, files) = unpack_control(&control);
        data.truncate(count);
        let first = if let Some(items) = views {
            let mut bytes = data.as_slice();
            for item in items {
                if bytes.is_empty() {
                    break;
                }
                let Some(Obj::Memory(m)) = item.obj() else {
                    unreachable!()
                };
                let n = m.nbytes().min(bytes.len());
                m.write_contiguous(0, &bytes[..n])?;
                bytes = &bytes[n..];
            }
            num(count as i64)
        } else {
            V::bytes(data)
        };
        let address = if peer.len() == 0 {
            V::NONE
        } else {
            address::to_value(&peer)
        };
        for file in files {
            self.remember_file(file);
        }
        Ok(V::tuple(vec![first, ancillary, num(status), address]))
    }
}
