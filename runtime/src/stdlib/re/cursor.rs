use super::*;
use engine::{Capture, Input};

#[derive(Clone)]
pub struct Cursor {
    pub pattern: V,
    pub string: V,
    // The export prevents bytearray resize until the scanner goes away.
    pub lease: V,
    text: Rc<str>,
    points: Vec<u32>,
    offsets: Vec<usize>,
    pub binary: bool,
    start: usize,
    end: usize,
    at: usize,
    last_empty: bool,
    done: bool,
}
impl Cursor {
    pub(super) fn new(vm: &mut Vm, o: &V, arg: &V, pos: i64, endpos: i64) -> Py<Self> {
        let Some(Obj::Pattern(pattern, _)) = o.obj() else {
            return Err(ty("expected a compiled pattern"));
        };
        let binary = arg.text().is_none();
        if binary && !arg.is_buffer() && !arg.is_user() {
            return Err(ty(format!(
                "expected string or bytes-like object, got '{}'",
                arg.type_name()
            )));
        }
        if pattern.binary == Some(true) && !binary {
            return Err(ty("cannot use a bytes pattern on a string-like object"));
        }
        if pattern.binary == Some(false) && binary {
            return Err(ty("cannot use a string pattern on a bytes-like object"));
        }
        let mut lease = V::NONE;
        let text = match arg.storage().obj() {
            Some(Obj::Str(s)) => s.shared(),
            Some(Obj::Bytes(_)) => Rc::<str>::from(pattern_text(arg)?),
            _ => {
                lease = vm.acquire_buffer(arg, 0)?;
                let Some(Obj::Memory(view)) = lease.obj() else {
                    return Err(ty("invalid buffer export"));
                };
                view.read_contiguous(|bytes| {
                    Ok(Rc::<str>::from(
                        bytes.iter().copied().map(char::from).collect::<String>(),
                    ))
                })?
            }
        };
        let (points, offsets) = if text.is_ascii() {
            (vec![], vec![])
        } else {
            let mut points = Vec::new();
            let mut offsets = Vec::new();
            let mut index = 0;
            for unit in pytext::units(&text) {
                points.push(pytext::point(unit));
                offsets.push(index);
                index += unit.len();
            }
            offsets.push(index);
            (points, offsets)
        };
        let len = if points.is_empty() {
            text.len()
        } else {
            points.len()
        };
        let start = (pos.max(0) as usize).min(len);
        let end = (endpos.max(0) as usize).min(len);
        Ok(Self {
            pattern: o.clone(),
            string: arg.clone(),
            lease,
            text,
            points,
            offsets,
            binary,
            start,
            end,
            at: start,
            last_empty: false,
            done: false,
        })
    }
    fn offset(&self, index: usize) -> usize {
        self.offsets.get(index).copied().unwrap_or(index)
    }
    pub(super) fn part(&self, from: usize, to: usize) -> &str {
        &self.text[self.offset(from)..self.offset(to)]
    }
    pub(super) fn tail(&self, from: usize) -> &str {
        &self.text[self.offset(from)..]
    }
    pub(super) fn group(&self, hit: &Capture, n: usize) -> V {
        hit.spans[n]
            .map(|(a, b)| from_text(self.part(a, b), self.binary))
            .unwrap_or_default()
    }
    pub(super) fn search(&mut self, mode: &str) -> Py<Option<Capture>> {
        if self.done {
            return Ok(None);
        }
        let Some(Obj::Pattern(pattern, _)) = self.pattern.obj() else {
            return Err(ty("expected a compiled pattern"));
        };
        let input = if self.points.is_empty() {
            Input::Ascii(&self.text.as_bytes()[..self.end])
        } else {
            Input::Wide(&self.points[..self.end])
        };
        let hit = pattern.search(input, self.at, mode, self.last_empty)?;
        if let Some(hit) = &hit {
            let (start, end) = hit.spans[0].unwrap();
            self.at = end;
            self.last_empty = start == end;
        } else {
            self.done = true
        }
        Ok(hit)
    }
    pub(super) fn object(&self, hit: &Capture) -> V {
        let Some(Obj::Pattern(re, _)) = self.pattern.obj() else {
            unreachable!()
        };
        let attrs = V::dict();
        attrs.put("re", self.pattern.clone());
        attrs.put("string", self.string.clone());
        attrs.put("pos", V::int(self.start as i64));
        attrs.put("endpos", V::int(self.end as i64));
        let mut groups = vec![];
        let mut spans = vec![];
        let names = V::dict();
        for (i, name) in re.capture_names().enumerate() {
            if let Some(name) = name {
                names.put(name, V::int(i as i64));
            }
            groups.push(self.group(hit, i));
            let (left, right) = hit.spans[i].map_or((-1, -1), |(a, b)| (a as i64, b as i64));
            spans.push(V::tuple(vec![V::int(left), V::int(right)]));
        }
        attrs.put("_groups", V::tuple(groups));
        attrs.put("regs", V::tuple(spans));
        attrs.put("_names", names);
        attrs.put(
            "lastindex",
            hit.last.map(|i| V::int(i as i64)).unwrap_or_default(),
        );
        attrs.put(
            "lastgroup",
            hit.last
                .and_then(|i| re.names[i].as_deref())
                .map(V::str)
                .unwrap_or_default(),
        );
        V::new(Obj::Record {
            kind: "Match".into(),
            attrs,
        })
    }
    pub fn next_match(&mut self) -> Py<Option<V>> {
        Ok(self.search("finditer")?.map(|hit| self.object(&hit)))
    }
}
