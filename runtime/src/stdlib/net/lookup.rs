//! POSIX protocol, service, and local interface names. These libc calls are
//! performed on the runtime owner thread and never in address lookup workers.
use super::*;
use std::ffi::{CStr, CString};
use std::ptr;

fn text(value: &V) -> Py<CString> {
    CString::new(value.as_str()?).map_err(|_| value_error("embedded null character"))
}

pub(super) fn lookup(name: &str, args: &[V]) -> Py {
    match name {
        "getprotobyname" => {
            let protocol = text(&args[0])?;
            // SAFETY: libc owns the returned entry. The name remains live
            // for the call and the integer is copied before any other lookup.
            let entry = unsafe { libc::getprotobyname(protocol.as_ptr()) };
            if entry.is_null() {
                return Err(err("OSError", "protocol not found"));
            }
            Ok(num(unsafe { (*entry).p_proto }))
        }
        "getservbyname" | "getservbyport" => {
            let protocol = if args[1].is_none() {
                None
            } else {
                Some(text(&args[1])?)
            };
            let proto = protocol.as_ref().map_or(ptr::null(), |p| p.as_ptr());
            // SAFETY: arguments are live C strings or a nullable protocol.
            // Copy out the result before another call can reuse libc storage.
            if name == "getservbyname" {
                let service = text(&args[0])?;
                let entry = unsafe { libc::getservbyname(service.as_ptr(), proto) };
                if entry.is_null() {
                    return Err(err("OSError", "service/proto not found"));
                }
                Ok(num(u16::from_be(unsafe { (*entry).s_port } as u16)))
            } else {
                let port = u16::try_from(args[0].as_i64()?)
                    .map_err(|_| overflow("port must be 0-65535"))?;
                let entry = unsafe { libc::getservbyport(port.to_be().into(), proto) };
                if entry.is_null() {
                    return Err(err("OSError", "port/proto not found"));
                }
                let answer = unsafe { CStr::from_ptr((*entry).s_name) };
                Ok(V::str(answer.to_string_lossy()))
            }
        }
        "if_nametoindex" => {
            let bytes = methods::binary::bytes_data(&args[0])?;
            let name = CString::new(bytes).map_err(|_| value_error("embedded null character"))?;
            // SAFETY: name is NUL terminated and remains live.
            let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
            if index == 0 {
                return Err(fd_error(
                    io::Error::last_os_error()
                        .raw_os_error()
                        .filter(|c| *c != 0)
                        .unwrap_or(libc::ENODEV),
                ));
            }
            Ok(num(index))
        }
        "if_indextoname" => {
            let index = u32::try_from(args[0].as_i64()?)
                .map_err(|_| overflow("interface index out of range"))?;
            let mut data = [0 as libc::c_char; libc::IF_NAMESIZE];
            // SAFETY: data has the size required by POSIX and is terminated
            // on success.
            let ptr = unsafe { libc::if_indextoname(index, data.as_mut_ptr()) };
            if ptr.is_null() {
                return Err(os_error(io::Error::last_os_error()));
            }
            Ok(V::str(codec::os_decode(
                unsafe { CStr::from_ptr(ptr) }.to_bytes(),
            )))
        }
        "if_nameindex" => {
            let mut items = vec![];
            // SAFETY: if_nameindex returns a list terminated by a zero index
            // and null name. No pointer escapes past if_freenameindex.
            unsafe {
                let head = libc::if_nameindex();
                if head.is_null() {
                    return Err(os_error(io::Error::last_os_error()));
                }
                let mut entry = head;
                while !(*entry).if_name.is_null() {
                    let name = CStr::from_ptr((*entry).if_name);
                    items.push(V::tuple(vec![
                        num((*entry).if_index),
                        V::str(codec::os_decode(name.to_bytes())),
                    ]));
                    entry = entry.add(1);
                }
                libc::if_freenameindex(head);
            }
            Ok(V::list(items))
        }
        _ => unreachable!(),
    }
}
