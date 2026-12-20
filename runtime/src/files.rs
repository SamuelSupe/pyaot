use super::*;
use std::{
    fs::OpenOptions,
    io::{BufReader, Cursor, Seek, SeekFrom, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
};
use textio::Newline;
mod memory;

fn stream(name: &str, mode: &str, kind: &str, io: Access) -> Stream {
    Stream {
        attrs: V::dict(),
        buffer: Default::default(),
        text: Default::default(),
        fd_name: None,
        byte_name: None,
        exports: Cell::new(0),
        kind: kind.into(),
        name: name.into(),
        mode: mode.into(),
        binary: mode.contains('b'),
        encoding: "utf-8".into(),
        errors: "strict".into(),
        newline: Cell::new(Newline::Universal),
        newlines: Cell::new(0),
        io: Rc::new(RefCell::new(Some(io))),
    }
}
pub fn standard(fd: u8) -> V {
    let (name, mode, io) = match fd {
        0 => ("<stdin>", "r", Access::Stdin),
        1 => ("<stdout>", "w", Access::Stdout),
        _ => ("<stderr>", "w", Access::Stderr),
    };
    V::new(Obj::File(Box::new(stream(name, mode, "TextIOWrapper", io))))
}
pub fn stream_attr(f: &Stream, name: &str) -> Option<V> {
    let mem = matches!(f.kind.as_str(), "StringIO" | "BytesIO");
    Some(match name {
        "name" if !mem => {
            if let Some(fd) = f.fd_name {
                V::int(fd.into())
            } else if let Some(data) = &f.byte_name {
                V::bytes(data.clone())
            } else {
                V::str(&f.name)
            }
        }
        "closefd" if f.kind == "FileIO" => V::bool(
            matches!(f.io.borrow().as_ref(),Some(Access::File(reader)) if reader.get_ref().close),
        ),
        "mode" if !mem => V::str(&f.mode),
        "closed" => V::bool(f.io.borrow().is_none()),
        "line_buffering" if !f.binary => V::FALSE,
        "_CHUNK_SIZE" if !mem && !f.binary => V::int(8192),
        "encoding" if !f.binary => {
            if mem {
                V::NONE
            } else {
                V::str(&f.encoding)
            }
        }
        "errors" if !f.binary => {
            if mem {
                V::NONE
            } else {
                V::str(&f.errors)
            }
        }
        "newlines" if !f.binary => textio::newline_value(f.newlines.get()),
        "buffer" if !mem && !f.binary => f
            .buffer
            .get_or_init(|| {
                let mut buffer = stream(
                    &f.name,
                    &format!("{}b", f.mode),
                    if f.mode.contains('+') {
                        "BufferedRandom"
                    } else if f.mode.contains('r') {
                        "BufferedReader"
                    } else {
                        "BufferedWriter"
                    },
                    Access::Stdin,
                );
                buffer.fd_name = f.fd_name;
                buffer.byte_name = f.byte_name.clone();
                buffer.io = f.io.clone();
                V::new(Obj::File(Box::new(buffer)))
            })
            .clone(),
        _ => return None,
    })
}
fn mode_error() -> V {
    err("UnsupportedOperation", "stream is not seekable")
}
impl Vm {
    pub fn filesystem_path(&mut self, input: &V) -> Py {
        self.convert_path(input, None)
    }
    fn convert_path(&mut self, input: &V, expected: Option<&str>) -> Py {
        let path = if matches!(input.storage().obj(), Some(Obj::Str(_) | Obj::Bytes(_))) {
            input.clone()
        } else if let Some(f) = self.special(input, "__fspath__")?.filter(|f| !f.is_none()) {
            self.call0(&f)?
        } else if let Some(types) = expected {
            return Err(ty(format!(
                "path should be {types}, not {}",
                input.type_name()
            )));
        } else {
            return Err(ty(format!(
                "expected str, bytes or os.PathLike object, not {}",
                input.type_name()
            )));
        };
        if !matches!(path.storage().obj(), Some(Obj::Str(_) | Obj::Bytes(_))) {
            return Err(ty(format!(
                "expected {}.__fspath__() to return str or bytes, not {}",
                input.type_name(),
                path.type_name()
            )));
        }
        Ok(path)
    }
    // Keep the converted Python object as well as its Linux encoding. In
    // particular, OSError.filename must preserve bytes and object identity.
    pub fn path_argument(&mut self, input: &V) -> Py<(V, PathBuf)> {
        self.native_path_argument(input, false)
    }
    pub fn native_path_argument(&mut self, input: &V, accepts_fd: bool) -> Py<(V, PathBuf)> {
        let expected = if accepts_fd {
            "string, bytes, os.PathLike or integer"
        } else {
            "string, bytes or os.PathLike"
        };
        let value = self.convert_path(input, Some(expected))?;
        let path = self.path(&value)?;
        Ok((value, path))
    }
    pub fn path(&mut self, input: &V) -> Py<PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        let path = self.filesystem_path(input)?;
        match path.storage().obj() {
            Some(Obj::Str(s)) => {
                Ok(
                    std::ffi::OsString::from_vec(codec::encode(s, "utf-8", "surrogateescape")?)
                        .into(),
                )
            }
            Some(Obj::Bytes(b)) => Ok(std::ffi::OsString::from_vec(b.to_vec()).into()),
            _ => unreachable!(),
        }
    }
    pub fn resource_children(&self, path: &Path) -> std::collections::BTreeSet<String> {
        let mut children = std::collections::BTreeSet::new();
        if self.program.resources.is_empty() {
            return children;
        }
        let Ok(p) = absolute(path) else {
            return children;
        };
        let Some(key) = p.strip_prefix(&self.base).ok().and_then(Path::to_str) else {
            return children;
        };
        let prefix = if key.is_empty() {
            String::new()
        } else {
            format!("{key}/")
        };
        for (name, _) in self.program.resources.range(prefix.clone()..) {
            let Some(rest) = name.strip_prefix(&prefix) else {
                break;
            };
            if let Some(part) = rest.split('/').next() {
                children.insert(part.to_string());
            }
        }
        children
    }
    pub fn resource(&self, path: &Path) -> Option<&[u8]> {
        if self.program.resources.is_empty() {
            return None;
        }
        let absolute = absolute(path).ok()?;
        let key = absolute.strip_prefix(&self.base).ok()?.to_str()?;
        self.program.resources.get(key).map(Vec::as_slice)
    }
    pub fn open_file(&mut self, args: &[V], kw: &Kw) -> Py {
        let fields = [
            "file",
            "mode",
            "buffering",
            "encoding",
            "errors",
            "newline",
            "closefd",
            "opener",
        ];
        arity("open", args, 0, fields.len())?;
        keywords("open", kw, &fields)?;
        for name in &fields[..args.len()] {
            if kw.contains_key(*name) {
                return Err(ty(format!("multiple values for argument '{name}'")));
            }
        }
        let get = |index: usize| args.get(index).or_else(|| kw.get(fields[index]));
        let input = get(0).ok_or_else(|| ty("open() missing file argument"))?;
        let fd = if input.storage().is_int() {
            Some(self.fd_from(input.storage())?)
        } else {
            None
        };
        if fd.is_some_and(|n| n < 0) {
            return Err(value_error("negative file descriptor"));
        }
        let path = if fd.is_some() {
            PathBuf::new()
        } else {
            self.path(input)?
        };
        if fd.is_none() {
            descriptors::c_path(&path)?;
        }
        let m = get(1).map(V::as_str).transpose()?.unwrap_or("r");
        let binary = m.contains('b');
        if m.chars().filter(|c| "rwax".contains(*c)).count() != 1
            || m.chars().any(|c| !"rwax+bt".contains(c))
            || m.chars().collect::<HashSet<_>>().len() != m.len()
        {
            return Err(value_error(format!("invalid mode: '{m}'")));
        }
        if binary && m.contains('t') {
            return Err(value_error("can't have text and binary mode at once"));
        }
        let buffering = get(2).map(V::as_i64).transpose()?.unwrap_or(-1);
        if !binary && buffering == 0 {
            return Err(value_error("can't have unbuffered text I/O"));
        }
        for (i, field) in fields.iter().enumerate().take(6).skip(3) {
            if binary && get(i).is_some_and(|v| !v.is_none()) {
                return Err(value_error(format!(
                    "binary mode doesn't take a {field} argument"
                )));
            }
        }
        let encoding = get(3)
            .filter(|x| !x.is_none())
            .map(V::as_str)
            .transpose()?
            .unwrap_or("utf-8");
        let encoding = if encoding == "locale" {
            "utf-8"
        } else {
            encoding
        };
        let policy = get(4)
            .filter(|x| !x.is_none())
            .map(V::as_str)
            .transpose()?
            .unwrap_or("strict");
        if !binary && let Some(registry) = self.codec_registry(encoding, policy)? {
            let open = self.get_attr(&registry, "_open")?;
            return self.call(&open, args, kw);
        }
        codec::canonical(encoding)?;
        let newline = Newline::parse(get(5), false)?;
        let closefd = get(6).map(|v| self.truth(v)).transpose()?.unwrap_or(true);
        if fd.is_none() && !closefd {
            return Err(value_error("Cannot use closefd=False with file name"));
        }
        let opener = get(7).filter(|v| !v.is_none());
        let writing = m.contains(['w', 'x', 'a', '+']);
        let name = codec::os_decode(path.as_os_str().as_encoded_bytes());
        let kind = if !binary {
            "TextIOWrapper"
        } else if buffering == 0 {
            "FileIO"
        } else if m.contains('+') {
            "BufferedRandom"
        } else if writing {
            "BufferedWriter"
        } else {
            "BufferedReader"
        };
        let access = if fd.is_none()
            && opener.is_none()
            && let Some(data) = self.resource(&path)
        {
            if writing {
                return Err(err("PermissionError", "embedded resources are read-only"));
            }
            Access::Memory(Cursor::new(data.to_vec()))
        } else {
            let key = if let Some(fd) = fd {
                fd
            } else if let Some(opener) = opener {
                let mut flags = if m.contains('+') {
                    libc::O_RDWR
                } else if writing {
                    libc::O_WRONLY
                } else {
                    libc::O_RDONLY
                };
                if m.contains(['w', 'x', 'a']) {
                    flags |= libc::O_CREAT
                }
                if m.contains('w') {
                    flags |= libc::O_TRUNC
                }
                if m.contains('x') {
                    flags |= libc::O_EXCL
                }
                if m.contains('a') {
                    flags |= libc::O_APPEND
                }
                let result = self.call(
                    opener,
                    &[input.clone(), V::int((flags | libc::O_CLOEXEC).into())],
                    &Kw::new(),
                )?;
                let key = self.fd_from(&result)?;
                if key < 0 {
                    return Err(value_error(format!("opener returned {key}")));
                }
                key
            } else {
                if path.is_dir() || !self.resource_children(&path).is_empty() {
                    let e = err("IsADirectoryError", format!("Is a directory: '{name}'"));
                    e.fault().unwrap().members().put("filename", V::str(&name));
                    return Err(e);
                }
                let file = OpenOptions::new()
                    .read(m.contains(['r', '+']))
                    .write(writing)
                    .create(m.contains(['w', 'a']))
                    .truncate(m.contains('w'))
                    .create_new(m.contains('x'))
                    .append(m.contains('a'))
                    .open(&path)
                    .map_err(|e| {
                        let ex = os_error(e);
                        ex.fault().unwrap().members().put("filename", V::str(&name));
                        ex
                    })?;
                self.remember_file(file)
            };
            let file = self.manage(key, closefd)?;
            let capacity = if buffering > 1 {
                (buffering as usize).min(8 * 1024 * 1024)
            } else if buffering == 0 {
                1
            } else {
                8192
            };
            let mut reader = BufReader::with_capacity(capacity, file);
            if m.contains('a') && reader.get_ref().seekable() {
                reader.seek(SeekFrom::End(0)).map_err(os_error)?;
            }
            Access::File(reader)
        };
        let mut file = stream(&name, m, kind, access);
        file.fd_name = fd;
        if let Some(Obj::Bytes(b)) = input.obj() {
            file.byte_name = Some(b.to_vec());
        }
        file.encoding = encoding.to_owned();
        if !binary
            && m.contains('a')
            && let Some(Access::File(reader)) = file.io.borrow_mut().as_mut()
            && reader.stream_position().is_ok_and(|p| p > 0)
        {
            file.text.position(encoding, 1)?;
        }
        file.errors = policy.to_owned();
        file.newline.set(newline);
        Ok(V::new(Obj::File(Box::new(file))))
    }
    pub fn memory_file(&mut self, args: &[V], kw: &Kw, binary: bool) -> Py {
        let name = if binary { "BytesIO" } else { "StringIO" };
        let param = if binary {
            "initial_bytes"
        } else {
            "initial_value"
        };
        arity(name, args, 0, if binary { 1 } else { 2 })?;
        keywords(
            name,
            kw,
            if binary {
                &["initial_bytes"]
            } else {
                &["initial_value", "newline"]
            },
        )?;
        let value = args
            .first()
            .or_else(|| kw.get(param))
            .filter(|v| !v.is_none());
        if binary {
            let bytes = value
                .map(|v| self.memory_bytes(v))
                .transpose()?
                .unwrap_or_default();
            return Ok(V::new(Obj::File(Box::new(stream(
                "<memory>",
                "r+b",
                name,
                Access::Memory(Cursor::new(bytes)),
            )))));
        }
        let nl = Newline::parse(args.get(1).or_else(|| kw.get("newline")), true)?;
        let initial = value.map(V::as_str).transpose()?.unwrap_or("");
        let data = pytext::points(&nl.translate(initial, true)).collect();
        let file = stream("<memory>", "r+", name, Access::Text { data, pos: 0 });
        file.newline.set(nl);
        nl.note(&file.newlines, initial);
        Ok(V::new(Obj::File(Box::new(file))))
    }
    pub fn file_method(&mut self, obj: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        let Some(Obj::File(f)) = obj.obj() else {
            return Err(ty("file object required"));
        };
        let n = match n {
            "read1" => "read",
            "readinto1" => "readinto",
            name => name,
        };
        let readable = f.mode.contains(['r', '+']);
        let writable = f.mode.contains(['w', 'x', 'a', '+']);
        if f.exports.get() > 0 && matches!(n, "close" | "__exit__" | "write" | "truncate") {
            return Err(buffer::pinned());
        }
        if matches!(n, "close" | "__exit__") {
            f.io.replace(None);
            return ok();
        }
        if f.io.borrow().is_none() {
            return Err(value_error("I/O operation on closed file."));
        }
        if matches!(
            n,
            "_checkClosed" | "_checkReadable" | "_checkWritable" | "_checkSeekable"
        ) {
            arity(n, args, 0, 1)?;
            no_kw(n, kw)?;
            let failed = match n {
                "_checkReadable" if !readable => Some("File or stream is not readable."),
                "_checkWritable" if !writable => Some("File or stream is not writable."),
                "_checkSeekable"
                    if !match f.io.borrow().as_ref() {
                        Some(Access::File(file)) => file.get_ref().seekable(),
                        Some(Access::Memory(_) | Access::Text { .. }) => true,
                        _ => false,
                    } =>
                {
                    Some("File or stream is not seekable.")
                }
                _ => None,
            };
            if let Some(msg) = failed {
                return Err(err(
                    "UnsupportedOperation",
                    args.first().and_then(V::text).unwrap_or(msg),
                ));
            }
            return ok();
        }
        if n == "getbuffer" && f.kind == "BytesIO" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return buffer::Memory::create(obj, true);
        }
        if n == "__next__" {
            return self.next_raw(obj);
        }
        if n == "readlines" {
            arity(n, args, 0, 1)?;
            keywords(n, kw, &["hint"])?;
            let hint = args
                .first()
                .or_else(|| kw.get("hint"))
                .filter(|v| !v.is_none())
                .map(|v| self.index(v))
                .transpose()?
                .unwrap_or(-1);
            let mut lines = vec![];
            let mut size = 0i64;
            while let Some(line) = self.next(obj)? {
                size += self.length(&line)? as i64;
                lines.push(line);
                if hint > 0 && size > hint {
                    break;
                }
            }
            return Ok(V::list(lines));
        }
        if n == "writelines" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            let it = self.iter(&args[0])?;
            while let Some(v) = self.next(&it)? {
                self.file_method(obj, "write", &[v], &Kw::new())?;
            }
            return ok();
        }
        if matches!(n, "write" | "truncate") && !writable {
            return Err(err("UnsupportedOperation", "not writable"));
        }
        if matches!(n, "read" | "readline" | "readinto") && !readable {
            return Err(err("UnsupportedOperation", "not readable"));
        }
        if n == "readinto" && f.binary {
            arity(n, args, 1, 1)?;
            return self.with_buffer(&args[0], true, |cx, view| {
                let size = V::int(view.nbytes() as i64);
                let result = cx.file_method(obj, "read", &[size], &Kw::new())?;
                let Some(Obj::Bytes(data)) = result.obj() else {
                    unreachable!()
                };
                view.write_contiguous(0, data)?;
                Ok(V::int(data.len() as i64))
            });
        }
        if n == "detach" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return Err(err("UnsupportedOperation", "detach"));
        }
        // __index__ and __buffer__ may close, export or modify the file.
        let count = if matches!(n, "read" | "readline" | "truncate") {
            arity(n, args, 0, 1)?;
            keywords(n, kw, &["size"])?;
            args.first()
                .or_else(|| kw.get("size"))
                .filter(|v| !v.is_none())
                .map(|v| self.index(v))
                .transpose()?
        } else {
            None
        };
        let seek_args = if n == "seek" {
            arity(n, args, 1, 2)?;
            keywords(n, kw, &["whence"])?;
            (
                self.index(&args[0])?,
                args.get(1)
                    .or_else(|| kw.get("whence"))
                    .map(|v| self.index(v))
                    .transpose()?
                    .unwrap_or(0),
            )
        } else {
            (0, 1)
        };
        let payload = if n == "write" && f.binary {
            arity(n, args, 1, 1)?;
            self.memory_bytes(&args[0])?
        } else {
            vec![]
        };
        if f.exports.get() > 0 && matches!(n, "write" | "truncate") {
            return Err(buffer::pinned());
        }
        let mut access = f.io.borrow_mut();
        let handle = access
            .as_mut()
            .ok_or_else(|| value_error("I/O operation on closed file."))?;
        if !matches!(n, "read" | "readline" | "seek" | "truncate") {
            no_kw(n, kw)?;
        }
        if matches!(
            n,
            "__enter__"
                | "__iter__"
                | "readable"
                | "writable"
                | "seekable"
                | "flush"
                | "tell"
                | "getvalue"
                | "fileno"
                | "isatty"
        ) {
            arity(n, args, 0, 0)?;
        }
        match n {
            "__enter__" | "__iter__" => Ok(obj.clone()),
            "getvalue" => match handle {
                Access::Text { data, .. } => Ok(V::str(pytext::from_points(data.iter().copied()))),
                Access::Memory(c) => Ok(V::bytes(c.get_ref().clone())),
                _ => Err(attr_error(obj, n)),
            },
            "read" | "readline" => {
                let count = count.and_then(|n| usize::try_from(n).ok());
                let line = n == "readline";
                match handle {
                    Access::Stdin => textio::read(&mut std::io::stdin().lock(), f, count, line),
                    Access::File(file) => textio::read(file, f, count, line),
                    Access::Memory(cursor) => textio::read(cursor, f, count, line),
                    Access::Text { data, pos } => Ok(V::str(textio::memory_read(
                        data,
                        pos,
                        count,
                        line,
                        f.newline.get(),
                    ))),
                    _ => Err(err("UnsupportedOperation", "not readable")),
                }
            }
            "write" => {
                arity(n, args, 1, 1)?;
                let (data, len) = if f.binary {
                    let bytes = payload;
                    let len = bytes.len();
                    (bytes, len)
                } else {
                    let s = args[0].as_str()?;
                    let length = pytext::len(s);
                    if let Access::Text { data, pos } = handle {
                        f.newline.get().note(&f.newlines, s);
                        let text = f.newline.get().translate(s, true);
                        if !text.is_empty() {
                            let end = pos
                                .checked_add(pytext::len(&text))
                                .ok_or_else(|| overflow("string too large"))?;
                            if end > data.len() {
                                data.py_reserve_exact(end - data.len())?;
                                data.resize(end, 0);
                            }
                            for (cell, c) in data[*pos..end].iter_mut().zip(pytext::points(&text)) {
                                *cell = c;
                            }
                            *pos = end;
                        }
                        return Ok(V::int(length as i64));
                    }
                    (
                        f.text.encode(&f.newline.get().translate(s, false), f)?,
                        length,
                    )
                };
                match handle {
                    Access::Stdout => std::io::stdout().write_all(&data),
                    Access::Stderr => std::io::stderr().write_all(&data),
                    Access::File(reader) => {
                        if !reader.buffer().is_empty() || f.text.unread() > 0 {
                            reader
                                .seek(SeekFrom::Current(-f.text.unread()))
                                .map_err(os_error)?;
                            f.text.forget_buffer();
                        }
                        reader.get_mut().write_all(&data)
                    }
                    Access::Memory(cursor) => {
                        let pos = usize::try_from(cursor.position())
                            .map_err(|_| overflow("position out of range"))?;
                        if data.is_empty() {
                            return Ok(V::int(0));
                        }
                        let end = pos
                            .checked_add(data.len())
                            .filter(|n| *n < isize::MAX as usize)
                            .ok_or_else(|| overflow("buffer too large"))?;
                        let more = end.saturating_sub(cursor.get_ref().len());
                        cursor.get_mut().py_reserve(more)?;
                        cursor.write_all(&data)
                    }
                    _ => return Err(err("UnsupportedOperation", "not writable")),
                }
                .map_err(os_error)?;
                Ok(V::int(len as i64))
            }
            "flush" => {
                match handle {
                    Access::File(f) => f.get_mut().flush(),
                    Access::Stdout => std::io::stdout().flush(),
                    Access::Stderr => std::io::stderr().flush(),
                    _ => Ok(()),
                }
                .map_err(os_error)?;
                ok()
            }
            "tell" | "seek" => {
                keywords(n, kw, &["whence"])?;
                let (offset, whence) = seek_args;
                if !f.binary && whence != 0 && offset != 0 {
                    return Err(err(
                        "UnsupportedOperation",
                        "can't do nonzero cur-relative or end-relative seeks",
                    ));
                }
                if n == "tell" {
                    let pos = match handle {
                        Access::File(reader) => reader.stream_position().map_err(os_error)?,
                        Access::Memory(c) => c.position(),
                        Access::Text { pos, .. } => *pos as u64,
                        _ => return Err(mode_error()),
                    };
                    return Ok(V::big(pos.saturating_sub(f.text.unread() as u64).into()));
                }
                let offset = if whence == 1 && !f.binary {
                    offset - f.text.unread()
                } else {
                    offset
                };
                let seek = match whence {
                    0 if offset >= 0 => SeekFrom::Start(offset as u64),
                    1 => SeekFrom::Current(offset),
                    2 => SeekFrom::End(offset),
                    _ => return Err(value_error("invalid seek position")),
                };
                let value = match handle {
                    Access::File(reader) => reader.seek(seek).map_err(os_error)?,
                    Access::Memory(c) => {
                        let base = match whence {
                            0 => 0,
                            1 => c.position() as i64,
                            _ => c.get_ref().len() as i64,
                        };
                        let pos = base
                            .checked_add(offset)
                            .ok_or_else(|| overflow("new position too large"))?
                            .max(0) as u64;
                        c.set_position(pos);
                        pos
                    }
                    Access::Text { data, pos } => {
                        *pos = match whence {
                            0 => offset as usize,
                            1 => *pos,
                            _ => data.len(),
                        };
                        *pos as u64
                    }
                    _ => return Err(mode_error()),
                };
                if !f.binary && !matches!(handle, Access::Text { .. }) {
                    f.text.position(&f.encoding, value)?;
                }
                Ok(V::big(value.into()))
            }
            "truncate" => {
                let size = count
                    .map(|i| usize::try_from(i).map_err(|_| value_error("negative size value")))
                    .transpose()?;
                let new_len = match handle {
                    Access::Text { data, pos } => {
                        let target = size.unwrap_or(*pos);
                        data.truncate(target);
                        target
                    }
                    Access::Memory(c) => {
                        let target = size.unwrap_or(c.position() as usize);
                        c.get_mut().truncate(target);
                        target
                    }
                    Access::File(reader) => {
                        let current = reader.stream_position().map_err(os_error)? as usize;
                        let target = size.unwrap_or(current);
                        reader.get_ref().set_len(target as u64).map_err(os_error)?;
                        target
                    }
                    _ => return Err(mode_error()),
                };
                Ok(V::big(new_len.into()))
            }
            "fileno" => Ok(V::int(match handle {
                Access::Stdin => 0,
                Access::Stdout => 1,
                Access::Stderr => 2,
                Access::File(r) => r.get_ref().as_raw_fd().into(),
                _ => return Err(err("UnsupportedOperation", "fileno")),
            })),
            "readable" => Ok(V::bool(readable)),
            "writable" => Ok(V::bool(writable)),
            "seekable" => Ok(V::bool(match handle {
                Access::File(file) => file.get_ref().seekable(),
                Access::Memory(_) | Access::Text { .. } => true,
                _ => false,
            })),
            "isatty" => {
                let fd = match handle {
                    Access::Stdin => 0,
                    Access::Stdout => 1,
                    Access::Stderr => 2,
                    Access::File(r) => r.get_ref().as_raw_fd(),
                    _ => return Ok(V::FALSE),
                };
                // SAFETY: isatty borrows a descriptor without taking ownership.
                Ok(V::bool(unsafe { libc::isatty(fd) } == 1))
            }
            _ => Err(attr_error(obj, n)),
        }
    }
}
pub fn absolute(p: &Path) -> std::io::Result<PathBuf> {
    let mut normalized = PathBuf::new();
    for c in std::path::absolute(p)?.components() {
        if c == std::path::Component::ParentDir {
            normalized.pop();
        } else {
            normalized.push(c);
        }
    }
    Ok(normalized)
}
pub fn program_base(argv: &[String]) -> PathBuf {
    argv.first()
        .and_then(|p| std::fs::canonicalize(p).ok())
        .or_else(|| std::env::current_exe().ok())
        .and_then(|p| p.parent().map(Path::to_owned))
        .unwrap_or_default()
}
