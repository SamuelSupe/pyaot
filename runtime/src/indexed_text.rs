//! Immutable string storage. Offsets in Python count code points, including
//! lone surrogates. Long non-ASCII strings keep one byte offset per block,
//! shared by indexing, slicing and searches on the same object.
use super::pytext;
use std::{cell::OnceCell, fmt, ops::Deref, rc::Rc};

const STRIDE: usize = 64;

pub struct IndexedText {
    data: Rc<str>,
    index: OnceCell<Index>,
}
struct Index {
    chars: usize,
    blocks: Box<[usize]>,
}

impl From<Rc<str>> for IndexedText {
    fn from(data: Rc<str>) -> Self {
        Self {
            data,
            index: OnceCell::new(),
        }
    }
}
impl Deref for IndexedText {
    type Target = str;
    fn deref(&self) -> &str {
        &self.data
    }
}
impl AsRef<str> for IndexedText {
    fn as_ref(&self) -> &str {
        &self.data
    }
}
impl fmt::Display for IndexedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.data)
    }
}

impl IndexedText {
    pub fn shared(&self) -> Rc<str> {
        self.data.clone()
    }

    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let data = &*self.data;
            if data.is_ascii() {
                return Index {
                    chars: data.len(),
                    blocks: Box::default(),
                };
            }
            let mut blocks = Vec::new();
            let mut bytes = 0;
            let mut chars = 0;
            for unit in pytext::units(data) {
                if chars != 0 && chars % STRIDE == 0 {
                    blocks.push(bytes)
                }
                bytes += unit.len();
                chars += 1;
            }
            Index {
                chars,
                blocks: blocks.into_boxed_slice(),
            }
        })
    }

    pub fn chars_len(&self) -> usize {
        self.index().chars
    }

    fn byte_pos(&self, pos: usize) -> usize {
        let index = self.index();
        if index.chars == self.len() {
            return pos;
        }
        if pos == index.chars {
            return self.len();
        }
        let block = pos / STRIDE;
        let start = if block == 0 {
            0
        } else {
            index.blocks[block - 1]
        };
        start
            + pytext::units(&self.data[start..])
                .take(pos % STRIDE)
                .map(str::len)
                .sum::<usize>()
    }

    pub fn range(&self, start: usize, end: usize) -> &str {
        &self.data[self.byte_pos(start)..self.byte_pos(end)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_match_python_units() {
        let data = pytext::from_points(
            [65, 0xd800, 0xf0841, 0x1f42f, 0x20ac, 0xdcff]
                .into_iter()
                .cycle()
                .take(257),
        );
        let text = IndexedText::from(Rc::<str>::from(data.as_str()));
        let offsets: Vec<_> = std::iter::once(0)
            .chain(pytext::units(&data).scan(0, |p, unit| {
                *p += unit.len();
                Some(*p)
            }))
            .collect();
        assert_eq!(text.chars_len() + 1, offsets.len());
        for (n, start) in offsets.iter().enumerate() {
            assert_eq!(text.range(n, text.chars_len()), &data[*start..]);
        }
    }
}
