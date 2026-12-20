//! Mutable buffer exports pin the underlying length, not its contents.
//! All writes are checked against the current bounds after user conversions.
use super::*;
use std::ops::Deref;
pub(crate) mod format;
mod view;
pub use view::Memory;

pub struct ByteArray {
    bytes: RefCell<Vec<u8>>,
    pub exports: Cell<usize>,
}
impl Deref for ByteArray {
    type Target = RefCell<Vec<u8>>;
    fn deref(&self) -> &Self::Target {
        &self.bytes
    }
}
pub fn pinned() -> V {
    err(
        "BufferError",
        "Existing exports of data: object cannot be re-sized",
    )
}
impl ByteArray {
    pub fn check_resize(&self, changed: bool) -> Py<()> {
        if changed && self.exports.get() != 0 {
            Err(pinned())
        } else {
            Ok(())
        }
    }
}
impl V {
    pub fn bytearray(data: Vec<u8>) -> Self {
        Self::new(Obj::ByteArray(ByteArray {
            bytes: RefCell::new(data),
            exports: Cell::new(0),
        }))
    }
    pub fn binary_data(mutable: bool, buf: Vec<u8>) -> Self {
        if mutable {
            Self::bytearray(buf)
        } else {
            Self::bytes(buf)
        }
    }
    pub fn is_buffer(&self) -> bool {
        matches!(
            self.storage().obj(),
            Some(Obj::ByteArray(_) | Obj::Bytes(_) | Obj::Memory(_))
        ) || self.exported_buffer().is_some()
    }
}
impl Vm {
    pub fn byte(&mut self, item: &V) -> Py<u8> {
        self.index_integer(item)?
            .to_u8()
            .ok_or_else(|| value_error("byte must be in range(0, 256)"))
    }
    pub fn buffer_bytes(&mut self, value: &V) -> Py<Vec<u8>> {
        if self.custom_buffer(value)? || matches!(value.storage().obj(), Some(Obj::Memory(_))) {
            return self.with_buffer(value, false, |_, view| {
                if !view.contiguous() {
                    return Err(err("BufferError", "underlying buffer is not C-contiguous"));
                }
                view.bytes(false)
            });
        }
        methods::binary::bytes_data(value)
    }
    pub fn collect_bytes(&mut self, value: &V) -> Py<Vec<u8>> {
        if self.custom_buffer(value)? {
            return methods::binary::bytes_data(&self.memoryview(value)?);
        }
        if value.is_buffer() {
            return methods::binary::bytes_data(value);
        }
        let it = self.iter(value)?;
        let mut result = Vec::with_capacity(if value.is_user() {
            self.size_hint(value)?.min(65536)
        } else {
            0
        });
        while let Some(x) = self.next(&it)? {
            result.push(self.byte(&x)?);
        }
        Ok(result)
    }
    pub fn bytes_protocol(&mut self, first: &V) -> Py<Option<V>> {
        if matches!(first.obj(), Some(Obj::Bytes(_))) {
            return Ok(Some(first.clone()));
        }
        let Some(m) = self.special(first, "__bytes__")? else {
            return Ok(None);
        };
        let v = self.call0(&m)?;
        if !matches!(v.storage().obj(), Some(Obj::Bytes(_))) {
            return Err(ty(format!(
                "__bytes__ returned non-bytes (type {})",
                v.type_name()
            )));
        }
        Ok(Some(v))
    }
    pub fn reinit_bytearray(&mut self, receiver: &ByteArray, args: &[V], kw: &Kw) -> Py {
        let [src, encoding, errors] =
            named("bytearray", args, kw, ["source", "encoding", "errors"], 0)?;
        receiver.check_resize(!receiver.borrow().is_empty())?;
        receiver.take();
        // General iterators can observe the partially populated receiver.
        // Keep fast sequences atomic and never borrow across user code.
        if let Some(value) = src
            && encoding.is_none()
            && errors.is_none()
            && value.text().is_none()
            && !value.is_buffer()
            && !self.custom_buffer(value)?
            && !matches!(value.obj(), Some(Obj::List(_) | Obj::Tuple(_)))
            && !value.storage().is_int()
            && self
                .class_lookup(&self.type_of(value)?, "__index__")
                .is_none()
        {
            let it = self.iter(value)?;
            while let Some(item) = self.next(&it)? {
                let byte = self.byte(&item)?;
                receiver.check_resize(true)?;
                receiver.borrow_mut().push(byte);
            }
        } else {
            let data = self.make_bytes(true, args, kw)?;
            let Some(Obj::ByteArray(other)) = data.obj() else {
                unreachable!()
            };
            receiver.check_resize(!other.borrow().is_empty())?;
            receiver.borrow_mut().append(&mut other.borrow_mut());
        }
        ok()
    }
    pub fn make_bytes(&mut self, mutable: bool, args: &[V], kw: &Kw) -> Py {
        let name = if mutable { "bytearray" } else { "bytes" };
        let [source, enc, errors] = named(name, args, kw, ["source", "encoding", "errors"], 0)?;
        if !mutable && kw.contains_key("source") {
            return Err(ty("invalid keyword argument for bytes()"));
        }
        let Some(first) = source else {
            if enc.is_some() || errors.is_some() {
                return Err(ty("encoding without a string argument"));
            }
            return Ok(V::binary_data(mutable, vec![]));
        };
        if enc.is_some() || errors.is_some() {
            let text = first.as_str()?;
            let enc = enc
                .ok_or_else(|| ty("string argument without an encoding"))?
                .as_str()?;
            let policy = errors.map(V::as_str).transpose()?;
            return Ok(V::binary_data(
                mutable,
                self.encode_string(text, enc, policy)?,
            ));
        }
        if !mutable && let Some(v) = self.bytes_protocol(first)? {
            return Ok(v);
        }
        if first.text().is_some() {
            return Err(ty("string argument without an encoding"));
        }
        if first.storage().is_int()
            || self
                .class_lookup(&self.type_of(first)?, "__index__")
                .is_some()
        {
            let n = match self.index_integer(first) {
                Ok(n) => n,
                Err(e) if e.is_err("TypeError") => {
                    return Ok(V::binary_data(mutable, self.collect_bytes(first)?));
                }
                Err(e) => return Err(e),
            };
            if n.is_negative() {
                return Err(value_error("negative count"));
            }
            let count = n
                .to_isize()
                .ok_or_else(|| overflow("byte count too large"))? as usize;
            if !mutable {
                crate::capacity::bytes_length(count)?;
            }
            let mut data = vec![];
            data.py_reserve_exact(count)?;
            data.resize(count, 0);
            return Ok(V::binary_data(mutable, data));
        }
        Ok(V::binary_data(mutable, self.collect_bytes(first)?))
    }
}

impl V {
    pub fn exported_buffer(&self) -> Option<(V, String)> {
        let Obj::Instance { class, slots, .. } = self.obj()? else {
            return None;
        };
        let cls = class.borrow();
        let Obj::Class(typ) = cls.obj()? else {
            return None;
        };
        let mro = typ.mro.borrow();
        let attrs = std::iter::once(&*cls)
            .chain(mro.iter())
            .filter_map(V::attrs)
            .find(|a| {
                ["_native_array", "_native_mmap"]
                    .iter()
                    .any(|key| a.attr(key).is_some_and(|v| v.identical(&V::TRUE)))
            })?;
        // Use the declaring class's descriptors, including for subclasses with
        // additional slots. Reading a buffer must not call Python attributes.
        let items = slots.as_list().ok()?.borrow();
        let slot = |name: &str| {
            let d = attrs.attr(name)?;
            let Obj::Member(_, _, i) = d.obj()? else {
                return None;
            };
            items.get(*i).cloned()
        };
        let data = slot("_buffer")?;
        if matches!(data.obj(), Some(Obj::Mapped(_))) {
            return Some((data, "B".into()));
        }
        if !matches!(data.obj(), Some(Obj::ByteArray(_))) {
            return None;
        }
        Some((data, slot("_code")?.as_str().ok()?.to_owned()))
    }
    pub fn buffer_len(&self) -> Py<usize> {
        match self.storage().obj() {
            Some(Obj::Bytes(b)) => Ok(b.len()),
            Some(Obj::Mapped(m)) => m.len(),
            Some(Obj::ByteArray(b)) => Ok(b.borrow().len()),
            Some(Obj::File(f)) if f.kind == "BytesIO" => {
                let data = f.io.try_borrow().map_err(|_| pinned())?;
                let Some(Access::Memory(c)) = data.as_ref() else {
                    return Err(value_error("I/O operation on closed file"));
                };
                Ok(c.get_ref().len())
            }
            _ => Err(ty("expected a bytes-like object")),
        }
    }
    pub fn writable_size(&self) -> Py<usize> {
        match self.storage().obj() {
            Some(Obj::ByteArray(b)) => Ok(b.borrow().len()),
            Some(Obj::Memory(m)) => m.writable(),
            Some(Obj::Mapped(m)) => m.writable(),
            _ if let Some((b, _)) = self.exported_buffer() => b.writable_size(),
            _ => Err(ty("expected a writable bytes-like object")),
        }
    }
    pub fn write_buffer(&self, at: usize, bytes: &[u8]) -> Py<()> {
        let write = |out: &mut [u8]| {
            let end = at
                .checked_add(bytes.len())
                .ok_or_else(|| overflow("buffer too large"))?;
            let area = out
                .get_mut(at..end)
                .ok_or_else(|| value_error("buffer is too small"))?;
            area.copy_from_slice(bytes);
            Ok(())
        };
        match self.storage().obj() {
            Some(Obj::ByteArray(b)) => write(&mut b.borrow_mut()),
            Some(Obj::Memory(m)) => m.write_contiguous(at, bytes),
            Some(Obj::Mapped(m)) => m.write(at, bytes, 1),
            Some(Obj::File(f)) if f.kind == "BytesIO" => {
                let mut data = f.io.try_borrow_mut().map_err(|_| pinned())?;
                let Some(Access::Memory(c)) = data.as_mut() else {
                    return Err(value_error("I/O operation on closed file"));
                };
                write(c.get_mut())
            }
            _ if let Some((b, _)) = self.exported_buffer() => b.write_buffer(at, bytes),
            _ => Err(ty("expected a writable bytes-like object")),
        }
    }
}

impl Vm {
    // Acquire before converting any offsets, indexes or scalar values.
    // __index__ and __float__ may resize the exporter or release a view.
    pub fn with_buffer<R>(
        &mut self,
        obj: &V,
        writable: bool,
        op: impl FnOnce(&mut Self, &Memory) -> Py<R>,
    ) -> Py<R> {
        let view;
        let m = if let Some(Obj::Memory(m)) = obj.obj() {
            m
        } else {
            view = self.acquire_buffer(obj, i64::from(writable))?;
            let Some(Obj::Memory(m)) = view.obj() else {
                unreachable!()
            };
            m
        };
        m.active()?;
        if writable && (m.readonly || !m.contiguous()) {
            return Err(ty("argument must be a writable bytes-like object"));
        }
        m.pinned(|| op(self, m))
    }
    pub fn memoryview(&mut self, obj: &V) -> Py {
        self.acquire_buffer(obj, 0x11c)
    }
    pub fn custom_buffer(&self, obj: &V) -> Py<bool> {
        if !obj.is_user() {
            return Ok(false);
        }
        let cls = self.type_of(obj)?;
        Ok(self.class_lookup(&cls, "__buffer__").is_some()
            || obj.is_buffer() && self.class_lookup(&cls, "__release_buffer__").is_some())
    }
    pub fn buffer_flags(&mut self, v: &V) -> Py<i64> {
        i32::try_from(self.index(v)?)
            .map(i64::from)
            .map_err(|_| overflow("buffer flags out of range"))
    }
    pub fn acquire_buffer(&mut self, obj: &V, flags: i64) -> Py {
        if !self.custom_buffer(obj)? {
            return Memory::create(obj, false);
        }
        let hook = self.special(obj, "__buffer__")?;
        let temporary = hook.is_none();
        let target = if let Some(get) = hook {
            self.call1(&get, &V::int(flags))?
        } else {
            Memory::create(obj, false)?
        };
        let Some(Obj::Memory(m)) = target.obj() else {
            return Err(ty("__buffer__ returned a non-memoryview object"));
        };
        m.check_flags(flags)?;
        // PickleBuffer is a transparent holder. A fresh view acquired from
        // it must expose the original exporter for protocol 5 zero-copy I/O.
        if self
            .modules
            .attr("_pickle")
            .and_then(|module| module.attrs()?.attr("PickleBuffer"))
            .is_some_and(|pb| self.type_of(obj).is_ok_and(|cls| cls.identical(&pb)))
        {
            return Ok(target);
        }
        m.wrap_export(obj, &target, temporary)
    }
    // The wrapper is shared by slices and casts. Its last reference queues
    // exactly one managed callback, outside Rust destructors and GC tracing.
    pub fn finish_export(&mut self, source: V, view: V, temporary: bool) -> Py {
        let Some(Obj::Memory(m)) = view.obj() else {
            return ok();
        };
        m.end_export(temporary);
        // A view obtained through a native base class owns its release hook.
        // It can outlive this outer export if __buffer__ saved a reference.
        if !temporary && m.owner.borrow().identical(&source) {
            return ok();
        }
        let result = (|| {
            if let Some(release) = self.special(&source, "__release_buffer__")? {
                self.call1(&release, &view)?;
            }
            ok()
        })();
        if temporary {
            m.release()
        }
        result
    }
    pub fn native_buffer_method(&mut self, x: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        arity(n, args, 1, 1)?;
        if n == "__release_buffer__" {
            let Some(Obj::Memory(m)) = args[0].obj() else {
                return Err(ty("expected a memoryview object"));
            };
            return m.release_for(x);
        }
        if let Some(Obj::Memory(m)) = x.obj() {
            return m.method(self, x, n, args, kw);
        }
        let flags = self.buffer_flags(&args[0])?;
        let view = Memory::create(x, false)?;
        if let Some(Obj::Memory(m)) = view.obj() {
            m.check_flags(flags)?;
            if x.is_user()
                && self
                    .class_lookup(&self.type_of(x)?, "__release_buffer__")
                    .is_some()
            {
                return m.wrap_export(x, &view, true);
            }
        }
        Ok(view)
    }
}
