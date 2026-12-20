//! In-memory file reinitialization and the portable pickle state used by _io.
//! A buffer exporter or index conversion can reenter Python and close the
//! stream. Finish the conversion before borrowing or replacing its storage.
use super::*;

fn memory_stream(obj: &V) -> Py<&Stream> {
    match obj.storage().obj() {
        Some(Obj::File(s)) if matches!(s.kind.as_str(), "BytesIO" | "StringIO") => Ok(s),
        _ => Err(ty("expected an in-memory stream")),
    }
}
impl Vm {
    pub(crate) fn memory_bytes(&mut self, x: &V) -> Py<Vec<u8>> {
        if let Some(Obj::Bytes(data)) = x.obj() {
            return Ok(data.to_vec());
        }
        self.with_buffer(x, false, |_, view| {
            view.read_contiguous(|data| Ok(data.to_vec()))
        })
    }
    pub(crate) fn memory_init(&mut self, obj: &V, args: &[V], kw: &Kw) -> Py {
        let f = memory_stream(obj)?;
        if f.exports.get() != 0 {
            return Err(buffer::pinned());
        }
        if f.binary {
            arity("BytesIO", args, 0, 1)?;
            keywords("BytesIO", kw, &["initial_bytes"])?;
            if !args.is_empty() && kw.contains_key("initial_bytes") {
                return Err(ty("multiple values for 'initial_bytes'"));
            }
            // An omitted initial value truncates an open buffer, but does
            // not allocate storage for an already closed stream.
            if let Some(Access::Memory(cursor)) = f.io.borrow_mut().as_mut() {
                cursor.get_mut().clear();
                cursor.set_position(0);
            }
            let Some(src) = args
                .first()
                .or_else(|| kw.get("initial_bytes"))
                .filter(|x| !x.is_none())
            else {
                return ok();
            };
            let data = self.memory_bytes(src)?;
            if f.exports.get() != 0 {
                return Err(buffer::pinned());
            }
            if f.io.borrow().is_none() && !matches!(src.obj(), Some(Obj::Bytes(_))) {
                return Err(value_error("I/O operation on closed file."));
            }
            f.io.replace(Some(Access::Memory(Cursor::new(data))));
            return ok();
        }
        let tmp = self.memory_file(args, kw, false)?;
        let src = memory_stream(&tmp)?;
        if f.exports.get() != 0 {
            return Err(buffer::pinned());
        }
        f.io.replace(src.io.take());
        f.newline.set(src.newline.get());
        f.newlines.set(src.newlines.get());
        Ok(V::NONE)
    }
    pub(crate) fn memory_getstate(&mut self, obj: &V) -> Py {
        let f = memory_stream(obj)?;
        let mut state = vec![self.file_method(obj.storage(), "getvalue", &[], &Kw::new())?];
        if !f.binary {
            state.push(match f.newline.get() {
                Newline::Universal => V::NONE,
                Newline::Lf => V::str("\n"),
                Newline::Keep => V::str(""),
                Newline::Cr => V::str("\r"),
                Newline::CrLf => V::str("\r\n"),
            });
        }
        state.push(self.file_method(obj.storage(), "tell", &[], &Kw::new())?);
        let attrs = obj.attrs().unwrap_or_else(V::dict);
        state.push(if attrs.map()?.len() == 0 {
            V::NONE
        } else {
            attrs.copy_namespace()?
        });
        Ok(V::tuple(state))
    }
    pub(crate) fn memory_setstate(&mut self, obj: &V, args: &[V], kw: &Kw) -> Py {
        no_kw("__setstate__", kw)?;
        arity("__setstate__", args, 1, 1)?;
        let f = memory_stream(obj)?;
        let closed = || value_error("I/O operation on closed file");
        if f.io.borrow().is_none() {
            return Err(closed());
        }
        let invalid = || ty("invalid in-memory stream state");
        let Some(Obj::Tuple(items)) = args[0].storage().obj() else {
            return Err(invalid());
        };
        let i = if f.binary { 1 } else { 2 };
        if items.len() < i + 2 {
            return Err(invalid());
        }
        let attrs = &items[i + 1];
        if !attrs.is_none() && !attrs.is_dict() {
            return Err(invalid());
        }
        let pos = usize::try_from(self.index(&items[i])?)
            .map_err(|_| value_error("position cannot be negative"))?;
        let mut newline = Newline::Lf;
        let bits = Cell::new(0);
        let stream = if f.binary {
            let mut cursor = Cursor::new(self.memory_bytes(&items[0])?);
            cursor.set_position(pos as u64);
            Access::Memory(cursor)
        } else {
            let text = items[0].as_str()?;
            newline = Newline::parse(Some(&items[1]), true)?;
            newline.note(&bits, text);
            // getstate already returned the translated text.
            Access::Text {
                data: pytext::points(text).collect(),
                pos,
            }
        };
        if f.exports.get() != 0 {
            return Err(buffer::pinned());
        }
        if f.io.borrow().is_none() {
            return Err(closed());
        }
        f.io.replace(Some(stream));
        f.newline.set(newline);
        f.newlines.set(bits.get());
        if !attrs.is_none() {
            self.update(&obj.attrs().ok_or_else(invalid)?, attrs, false)?;
        }
        ok()
    }
}
