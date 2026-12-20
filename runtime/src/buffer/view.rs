use super::format::Item;
use super::*;

/// Each view pins its own exporter. Releasing a parent leaves slices live.
pub struct Memory {
    pub owner: RefCell<V>,
    pub lease: RefCell<V>,
    pub cached_hash: Cell<Option<i64>>,
    consumers: Cell<usize>,
    restricted: Cell<bool>,
    pub storage: RefCell<V>,
    pub readonly: bool,
    item: Item,
    format: String,
    offset: i64,
    shape: Vec<usize>,
    strides: Vec<i64>,
}
fn exports(x: &V) -> Option<&Cell<usize>> {
    match x.storage().obj() {
        Some(Obj::ByteArray(d)) => Some(&d.exports),
        Some(Obj::File(f)) => Some(&f.exports),
        Some(Obj::Mapped(m)) => Some(&m.exports),
        _ => None,
    }
}
fn released() -> V {
    value_error("operation forbidden on released memoryview object")
}
fn bounds() -> V {
    err("BufferError", "invalid buffer bounds")
}
fn strides(shape: &[usize], size: usize) -> Vec<i64> {
    let mut step = size as i64;
    let mut out = vec![0; shape.len()];
    for (n, slot) in shape.iter().zip(out.iter_mut()).rev() {
        *slot = step;
        step = step.saturating_mul(*n as i64)
    }
    out
}
impl Drop for Memory {
    fn drop(&mut self) {
        self.release()
    }
}
impl Memory {
    pub fn create(x: &V, internal: bool) -> Py {
        if let Some(Obj::Memory(m)) = x.obj() {
            return m.derived(m.offset, m.shape.clone(), m.strides.clone(), m.readonly);
        }
        let (source, fmt, item, len) = if let Some((data, format)) = x.exported_buffer() {
            let item = Item::array(&format)?;
            let n = data.buffer_len()? / item.width;
            (data, format, item, n)
        } else {
            if !internal && !matches!(x.storage().obj(), Some(Obj::Bytes(_) | Obj::ByteArray(_))) {
                return Err(ty("memoryview: a bytes-like object is required"));
            }
            (x.clone(), "B".into(), Item::BYTE, x.buffer_len()?)
        };
        let readonly = matches!(source.storage().obj(), Some(Obj::Bytes(_)))
            || matches!(source.storage().obj(),Some(Obj::Mapped(m)) if m.readonly);
        let view = Self {
            lease: RefCell::default(),
            cached_hash: Cell::new(None),
            consumers: Cell::new(0),
            restricted: Cell::new(false),
            owner: RefCell::new(x.clone()),
            storage: RefCell::new(source),
            readonly,
            item,
            format: fmt,
            offset: 0,
            shape: vec![len],
            strides: vec![item.width as i64],
        };
        Ok(view.pin())
    }
    fn pin(self) -> V {
        if let Some(Obj::Memory(m)) = self.lease.borrow().obj() {
            m.consumers.set(m.consumers.get() + 1)
        }
        if let Some(cell) = exports(&self.storage.borrow()) {
            cell.set(cell.get() + 1)
        }
        V::new(Obj::Memory(Box::new(self)))
    }
    fn derived(&self, offset: i64, shape: Vec<usize>, strides: Vec<i64>, readonly: bool) -> Py {
        self.can_derive()?;
        Ok(Self {
            lease: self.lease.clone(),
            cached_hash: Cell::new(None),
            consumers: Cell::new(0),
            restricted: Cell::new(false),
            owner: self.owner.clone(),
            storage: self.storage.clone(),
            readonly,
            item: self.item,
            format: self.format.clone(),
            offset,
            shape,
            strides,
        }
        .pin())
    }
    // Buffer users temporarily prevent release but can still inspect or
    // mutate bytes. This includes calls to __len__ and the exporter's hash.
    pub(super) fn pinned<T>(&self, read: impl FnOnce() -> Py<T>) -> Py<T> {
        self.consumers.set(self.consumers.get() + 1);
        let result = read();
        self.consumers.set(self.consumers.get() - 1);
        result
    }
    pub fn release(&self) {
        let lease = self.lease.take();
        if let Some(Obj::Memory(m)) = lease.obj() {
            m.consumers.set(m.consumers.get() - 1);
        }
        let source = self.storage.take();
        if let Some(cell) = exports(&source) {
            cell.set(cell.get() - 1)
        }
        self.owner.take();
    }
    fn can_derive(&self) -> Py<()> {
        self.active()?;
        if self.restricted.get() {
            return Err(value_error(
                "cannot create new view on restricted memoryview",
            ));
        }
        Ok(())
    }
    pub(super) fn wrap_export(&self, source: &V, view: &V, temporary: bool) -> Py {
        let result = self.derived(
            self.offset,
            self.shape.clone(),
            self.strides.clone(),
            self.readonly,
        )?;
        let Some(Obj::Memory(m)) = result.obj() else {
            unreachable!()
        };
        self.consumers.set(self.consumers.get() + 1);
        let wrapper = V::new(Obj::BufferExport {
            source: RefCell::new(source.clone()),
            view: RefCell::new(view.clone()),
            temporary,
        });
        if temporary {
            m.lease.replace(wrapper);
        } else {
            m.owner.replace(wrapper);
        }
        Ok(result)
    }
    pub(super) fn end_export(&self, temporary: bool) {
        self.consumers.set(self.consumers.get() - 1);
        self.restricted.set(temporary);
    }
    pub fn check_flags(&self, flags: i64) -> Py<()> {
        self.active()?;
        if flags & 1 != 0 && self.readonly {
            return Err(err("BufferError", "underlying buffer is not writable"));
        }
        if (flags & 0x10 == 0 || flags & 0x20 != 0) && !self.contiguous() {
            return Err(err("BufferError", "underlying buffer is not C-contiguous"));
        }
        if flags & 0x40 != 0 && !self.f_contiguous() {
            return Err(err(
                "BufferError",
                "underlying buffer is not Fortran contiguous",
            ));
        }
        if flags & 0x80 != 0 && !self.f_contiguous() && !self.contiguous() {
            return Err(err("BufferError", "underlying buffer is not contiguous"));
        }
        Ok(())
    }
    pub(super) fn release_for(&self, owner: &V) -> Py {
        self.active()?;
        if !self.owner.borrow().identical(owner) {
            return Err(value_error("memoryview's buffer is not this object"));
        }
        if self.consumers.get() > 0 {
            return Err(err("BufferError", "memoryview has exported buffers"));
        }
        self.release();
        ok()
    }
    pub fn active(&self) -> Py<()> {
        if self.storage.borrow().is_none() {
            Err(released())
        } else {
            Ok(())
        }
    }
    pub fn len(&self) -> Py<usize> {
        self.active()?;
        self.shape
            .first()
            .copied()
            .ok_or_else(|| ty("0-dim memory has no length"))
    }
    fn count(&self) -> usize {
        self.shape.iter().product()
    }
    pub(crate) fn nbytes(&self) -> usize {
        self.count() * self.item.width
    }
    pub fn contiguous(&self) -> bool {
        if self.count() == 0 {
            return true;
        }
        let mut step = self.item.width as i64;
        for (&len, &stride) in self.shape.iter().zip(&self.strides).rev() {
            if len > 1 && stride != step {
                return false;
            }
            step = step.saturating_mul(len as i64);
        }
        true
    }
    fn f_contiguous(&self) -> bool {
        self.count() == 0 || self.contiguous() && self.shape.iter().filter(|&&n| n > 1).count() <= 1
    }
    pub fn attribute(&self, name: &str) -> Py<Option<V>> {
        if !matches!(
            name,
            "obj"
                | "readonly"
                | "nbytes"
                | "itemsize"
                | "format"
                | "ndim"
                | "shape"
                | "strides"
                | "suboffsets"
                | "contiguous"
                | "c_contiguous"
                | "f_contiguous"
        ) {
            return Ok(None);
        }
        self.active()?;
        Ok(Some(match name {
            "obj" => self.owner.borrow().clone(),
            "readonly" => V::bool(self.readonly),
            "format" => V::str(&self.format),
            "nbytes" => V::int(self.nbytes() as i64),
            "itemsize" => V::int(self.item.width as i64),
            "ndim" => V::int(self.shape.len() as i64),
            "shape" => V::tuple(self.shape.iter().map(|n| V::int(*n as i64)).collect()),
            "strides" => V::tuple(self.strides.iter().map(|n| V::int(*n)).collect()),
            "suboffsets" => V::tuple(vec![]),
            "f_contiguous" => V::bool(self.f_contiguous()),
            _ => V::bool(self.contiguous()),
        }))
    }
    fn position(&self, mut ordinal: usize, fortran: bool) -> Py<usize> {
        let mut pos = self.offset;
        for i in 0..self.shape.len() {
            let dim = if fortran { i } else { self.shape.len() - 1 - i };
            let size = self.shape[dim];
            if size == 0 {
                return Err(bounds());
            }
            let delta = self.strides[dim]
                .checked_mul((ordinal % size) as i64)
                .ok_or_else(bounds)?;
            pos = pos.checked_add(delta).ok_or_else(bounds)?;
            ordinal /= size;
        }
        usize::try_from(pos).map_err(|_| bounds())
    }
    fn raw<R>(&self, f: impl FnOnce(&[u8]) -> Py<R>) -> Py<R> {
        self.active()?;
        match self.storage.borrow().storage().obj() {
            Some(Obj::Bytes(b)) => f(b),
            Some(Obj::ByteArray(b)) => f(&b.try_borrow().map_err(|_| bounds())?),
            Some(Obj::File(stream)) => {
                let access = stream.io.try_borrow().map_err(|_| bounds())?;
                let Some(Access::Memory(cursor)) = access.as_ref() else {
                    return Err(released());
                };
                f(cursor.get_ref())
            }
            _ => Err(ty("expected a bytes-like object")),
        }
    }
    // Keep the RefCell borrow inside this closure. Only pure decoding,
    // never a Python callback, may execute while the slice is borrowed.
    pub fn read_contiguous<R>(&self, read: impl FnOnce(&[u8]) -> Py<R>) -> Py<R> {
        if !self.contiguous() {
            return Err(err("BufferError", "underlying buffer is not C-contiguous"));
        }
        self.active()?;
        if let Some(Obj::Mapped(map)) = self.storage.borrow().obj() {
            if self.count() == 0 {
                return read(&[]);
            }
            return read(&map.read(self.position(0, false)?, self.nbytes(), 1)?);
        }
        self.raw(|buf| {
            if self.count() == 0 {
                return read(&[]);
            }
            let start = self.position(0, false)?;
            read(buf.get(start..start + self.nbytes()).ok_or_else(bounds)?)
        })
    }
    pub fn bytes(&self, fortran: bool) -> Py<Vec<u8>> {
        self.active()?;
        if let Some(Obj::Mapped(map)) = self.storage.borrow().obj() {
            if self.count() == 0 {
                return Ok(vec![]);
            }
            if self.contiguous() && (!fortran || self.f_contiguous()) {
                return map.read(self.position(0, false)?, self.nbytes(), 1);
            }
            if self.shape.len() == 1 && self.item.width == 1 {
                return map.read(self.position(0, false)?, self.count(), self.strides[0]);
            }
            let mut out = Vec::new();
            out.try_reserve_exact(self.nbytes())
                .map_err(|_| err("MemoryError", ""))?;
            for i in 0..self.count() {
                out.extend(map.read(self.position(i, fortran)?, self.item.width, 1)?)
            }
            return Ok(out);
        }
        self.raw(|buf| {
            if self.count() == 0 {
                return Ok(Vec::new());
            }
            if self.contiguous() && (!fortran || self.f_contiguous()) {
                let start = self.position(0, false)?;
                return buf
                    .get(start..start + self.nbytes())
                    .map(<[u8]>::to_vec)
                    .ok_or_else(bounds);
            }
            let mut out = Vec::with_capacity(self.nbytes());
            for i in 0..self.count() {
                let pos = self.position(i, fortran)?;
                out.extend_from_slice(buf.get(pos..pos + self.item.width).ok_or_else(bounds)?);
            }
            Ok(out)
        })
    }
    pub fn hash_bytes(&self, cx: &mut Vm) -> Py<Vec<u8>> {
        self.active()?;
        if !self.readonly {
            return Err(value_error("cannot hash writable memoryview object"));
        }
        if !self.item.is_byte() {
            return Err(value_error(
                "hashing is restricted to formats 'B', 'b' or 'c'",
            ));
        }
        let owner = self.owner.borrow().clone();
        self.pinned(|| cx.hash_value(&owner))?;
        self.bytes(false)
    }
    fn read(&self, ordinal: usize) -> Py {
        let start = self.position(ordinal, false)?;
        if let Some(Obj::Mapped(map)) = self.storage.borrow().obj() {
            return self.item.read(&map.read(start, self.item.width, 1)?);
        }
        self.raw(|buf| {
            self.item
                .read(buf.get(start..start + self.item.width).ok_or_else(bounds)?)
        })
    }
    fn as_list(&self, level: usize, ordinal: &mut usize) -> Py {
        if level == self.shape.len() {
            let value = self.read(*ordinal)?;
            *ordinal += 1;
            return Ok(value);
        }
        let mut values = vec![];
        for _ in 0..self.shape[level] {
            values.push(self.as_list(level + 1, ordinal)?)
        }
        Ok(V::list(values))
    }
    fn ordinal(&self, cx: &mut Vm, key: &V) -> Py<usize> {
        let indices = if let Some(Obj::Tuple(values)) = key.storage().obj() {
            values.as_slice()
        } else {
            std::slice::from_ref(key)
        };
        if !indices.is_empty()
            && indices
                .iter()
                .all(|v| matches!(v.obj(), Some(Obj::Slice(..))))
        {
            return Err(err(
                "NotImplementedError",
                "multi-dimensional slicing is not implemented",
            ));
        }
        if indices.len() < self.shape.len() {
            return Err(err(
                "NotImplementedError",
                "multi-dimensional sub-views are not implemented",
            ));
        }
        if indices.len() != self.shape.len() {
            return Err(ty("invalid slice key"));
        }
        let mut n = 0;
        for (k, &dim) in indices.iter().zip(&self.shape) {
            let index = sequence::norm(cx.index(k)?, dim)
                .ok_or_else(|| index_error("index out of bounds"))?;
            n = n * dim + index;
        }
        Ok(n)
    }
    pub fn get(&self, cx: &mut Vm, obj: &V, key: &V) -> Py {
        self.active()?;
        if self.shape.is_empty() && key.identical(&V::ellipsis()) {
            return Ok(obj.clone());
        }
        if let Some(Obj::Slice(a, b, c)) = key.obj() {
            // Slice reads acquire an independent export before __index__
            // runs. A release of the parent cannot invalidate that export.
            let saved = self.derived(
                self.offset,
                self.shape.clone(),
                self.strides.clone(),
                self.readonly,
            )?;
            let Some(Obj::Memory(base)) = saved.obj() else {
                unreachable!()
            };
            let (a, b, c) = cx.slice_parts(a, b, c)?;
            let (lo, hi, step) = sequence::indices(&a, &b, &c, base.len()?)?;
            let mut strides = self.strides.clone();
            let mut shape = self.shape.clone();
            let count = sequence::range_len(&lo.into(), &hi.into(), &step.into())
                .to_usize()
                .ok_or_else(bounds)?;
            let offset = if count == 0 {
                self.offset
            } else {
                self.offset
                    .checked_add(lo.checked_mul(strides[0]).ok_or_else(bounds)?)
                    .ok_or_else(bounds)?
            };
            shape[0] = count;
            strides[0] = strides[0].wrapping_mul(step);
            return base.derived(offset, shape, strides, self.readonly);
        }
        let index = self.ordinal(cx, key)?;
        self.read(index)
    }
    pub fn set(&self, cx: &mut Vm, obj: &V, key: &V, value: &V) -> Py {
        self.active()?;
        if self.readonly {
            return Err(ty("cannot modify read-only memory"));
        }
        if matches!(key.obj(), Some(Obj::Slice(..))) {
            if self.shape.len() != 1 {
                return Err(err(
                    "NotImplementedError",
                    "memoryview slice assignments are restricted to ndim = 1",
                ));
            }
            let dest = self.get(cx, obj, key)?;
            self.active()?;
            let Some(Obj::Memory(view)) = dest.obj() else {
                unreachable!()
            };
            let src = Self::create(value, false)?;
            let Some(Obj::Memory(other)) = src.obj() else {
                unreachable!()
            };
            if view.shape != other.shape || view.item != other.item {
                return Err(value_error(
                    "memoryview assignment: lvalue and rvalue have different structures",
                ));
            }
            let bytes = other.bytes(false)?;
            if view.contiguous() {
                view.write_contiguous(0, &bytes)?
            } else {
                let source = view.storage.borrow().clone();
                for (i, chunk) in bytes.chunks_exact(self.item.width).enumerate() {
                    source.write_buffer(view.position(i, false)?, chunk)?;
                }
            }
        } else {
            let ordinal = if self.shape.is_empty() && key.identical(&V::ellipsis()) {
                0
            } else {
                self.ordinal(cx, key)?
            };
            let bytes = self.item.encode(cx, value)?;
            self.active()?;
            self.storage
                .borrow()
                .write_buffer(self.position(ordinal, false)?, &bytes)?;
        }
        ok()
    }
    pub fn writable(&self) -> Py<usize> {
        self.active()?;
        if self.readonly {
            return Err(ty("expected a writable buffer"));
        }
        if !self.contiguous() {
            return Err(err(
                "BufferError",
                "memoryview: underlying buffer is not C-contiguous",
            ));
        }
        Ok(self.nbytes())
    }
    pub fn write_contiguous(&self, start: usize, bytes: &[u8]) -> Py<()> {
        let n = self.writable()?;
        if start > n || bytes.len() > n - start {
            return Err(bounds());
        }
        if bytes.is_empty() {
            return Ok(());
        }
        self.storage
            .borrow()
            .write_buffer(self.position(0, false)? + start, bytes)
    }
    pub fn equal(cx: &mut Vm, a: &V, b: &V) -> Py<bool> {
        let av = match Self::create(a, false) {
            Ok(v) => v,
            Err(_) => return Ok(false),
        };
        let bv = match Self::create(b, false) {
            Ok(v) => v,
            Err(_) => return Ok(false),
        };
        let (Some(Obj::Memory(a)), Some(Obj::Memory(b))) = (av.obj(), bv.obj()) else {
            unreachable!()
        };
        if a.shape != b.shape {
            return Ok(false);
        }
        if a.item == Item::BYTE && b.item == Item::BYTE {
            return Ok(a.bytes(false)? == b.bytes(false)?);
        }
        for i in 0..a.count() {
            if !cx.equal(&a.read(i)?, &b.read(i)?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn cast(&self, cx: &mut Vm, fmt: &V, shape: Option<&V>) -> Py {
        if !self.contiguous() {
            return Err(ty("memoryview: casts are restricted to C-contiguous views"));
        }
        let format = fmt.as_str()?;
        let item = Item::native(format)?;
        if !item.is_byte() && !self.item.is_byte() {
            return Err(ty("memoryview: cannot cast between two non-byte formats"));
        }
        if !self.nbytes().is_multiple_of(item.width) {
            return Err(ty("memoryview: length is not a multiple of itemsize"));
        }
        let len = self.nbytes() / item.width;
        let shape = if let Some(shape) = shape {
            if !matches!(shape.storage().obj(), Some(Obj::List(_) | Obj::Tuple(_))) {
                return Err(ty("shape must be a list or tuple"));
            }
            let dims = cx.collect_iter(shape)?;
            if dims.len() > 64 {
                return Err(value_error(
                    "memoryview: number of dimensions must not exceed 64",
                ));
            }
            if self.shape.len() != 1 && dims.len() != 1 {
                return Err(ty("cast must be 1D -> ND or ND -> 1D"));
            }
            let mut sizes = vec![];
            let mut product = 1usize;
            for dim in dims {
                let size = usize::try_from(cx.index(&dim)?)
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| value_error("invalid shape element"))?;
                product = product
                    .checked_mul(size)
                    .ok_or_else(|| overflow("shape too large"))?;
                sizes.push(size);
            }
            if product != len {
                return Err(ty("product(shape) * itemsize != buffer size"));
            }
            sizes
        } else {
            vec![len]
        };
        self.can_derive()?;
        Ok(Self {
            lease: self.lease.clone(),
            cached_hash: Cell::new(None),
            consumers: Cell::new(0),
            restricted: Cell::new(false),
            owner: self.owner.clone(),
            storage: self.storage.clone(),
            readonly: self.readonly,
            item,
            format: format.into(),
            offset: self.offset,
            strides: strides(&shape, item.width),
            shape,
        }
        .pin())
    }
    pub fn method(&self, cx: &mut Vm, obj: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if !matches!(n, "hex" | "cast" | "tobytes") {
            no_kw(n, kw)?
        }
        if matches!(n, "release" | "__exit__") {
            let count = if n == "__exit__" { 3 } else { 0 };
            arity(n, args, count, count)?;
            if self.consumers.get() > 0 {
                return Err(err("BufferError", "memoryview has exported buffers"));
            }
            self.release();
            return ok();
        }
        self.active()?;
        match n {
            "__enter__" => {
                arity(n, args, 0, 0)?;
                Ok(obj.clone())
            }
            "tolist" => {
                arity(n, args, 0, 0)?;
                self.as_list(0, &mut 0)
            }
            "toreadonly" => {
                arity(n, args, 0, 0)?;
                self.derived(self.offset, self.shape.clone(), self.strides.clone(), true)
            }
            "tobytes" => {
                let [order] = named(n, args, kw, ["order"], 0)?;
                let mode = order.map(V::as_str).transpose()?.unwrap_or("C");
                if !matches!(mode, "C" | "A" | "F") {
                    return Err(value_error("order must be 'C', 'F' or 'A'"));
                }
                Ok(V::bytes(self.bytes(mode == "F")?))
            }
            "hex" => self.pinned(|| cx.hex_buffer(&self.bytes(false)?, args, kw)),
            "__buffer__" => {
                arity(n, args, 1, 1)?;
                let flags = cx.buffer_flags(&args[0])?;
                self.check_flags(flags)?;
                let result = self.derived(
                    self.offset,
                    self.shape.clone(),
                    self.strides.clone(),
                    self.readonly,
                )?;
                if let Some(Obj::Memory(m)) = result.obj() {
                    // A direct __buffer__ export pins this exact view. Slices
                    // inherit that pin even when its first consumer releases.
                    let old = m.lease.replace(obj.clone());
                    if let Some(Obj::Memory(prev)) = old.obj() {
                        prev.consumers.set(prev.consumers.get() - 1);
                    }
                    self.consumers.set(self.consumers.get() + 1);
                    m.owner.replace(obj.clone());
                }
                Ok(result)
            }
            "cast" => {
                let [fmt, shape] = named(n, args, kw, ["format", "shape"], 1)?;
                self.cast(cx, fmt.unwrap(), shape)
            }
            "count" | "index" => cx.sequence_method(obj, n, args, kw),
            _ => Err(attr_error(obj, n)),
        }
    }
}
