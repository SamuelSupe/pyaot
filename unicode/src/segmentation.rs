//! Streaming extended grapheme clusters. State is local to the current cluster,
//! so many extending marks or consecutive regional indicators stay linear.
use super::*;
use std::rc::Rc;

#[derive(Clone)]
pub struct Graphemes {
    text: Rc<str>,
    offset: usize,
    index: usize,
}
#[derive(Debug)]
pub struct Segment {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl Graphemes {
    pub fn new(text: Rc<str>) -> Self {
        Self {
            text,
            offset: 0,
            index: 0,
        }
    }
}
#[derive(Default)]
struct Cluster {
    prev: &'static str,
    regional: usize,
    pictograph: bool,
    pictograph_zwj: bool,
    consonant: bool,
    linked: bool,
}
impl Cluster {
    fn joins(&self, row: &Row) -> bool {
        match (self.prev, row.gcb()) {
            ("CR", "LF") => true,
            ("CR" | "LF" | "Control", _) | (_, "CR" | "LF" | "Control") => false,
            ("L", "L" | "V" | "LV" | "LVT") | ("LV" | "V", "V" | "T") | ("LVT" | "T", "T") => true,
            (_, "Extend" | "ZWJ" | "SpacingMark") | ("Prepend", _) => true,
            _ if self.linked && row.incb() == "Consonant" => true,
            _ if self.pictograph_zwj && row.pictographic() => true,
            ("Regional_Indicator", "Regional_Indicator") => self.regional % 2 == 1,
            _ => false,
        }
    }
    fn push(&mut self, row: &Row) {
        self.prev = row.gcb();
        self.regional = if self.prev == "Regional_Indicator" {
            self.regional + 1
        } else {
            0
        };
        self.pictograph_zwj = self.pictograph && self.prev == "ZWJ";
        self.pictograph = row.pictographic() || (self.pictograph && self.prev == "Extend");
        match row.incb() {
            "Consonant" => {
                self.consonant = true;
                self.linked = false;
            }
            "Linker" => {
                self.linked = self.consonant;
            }
            "Extend" => {}
            _ => {
                self.consonant = false;
                self.linked = false;
            }
        }
    }
}
impl Iterator for Graphemes {
    type Item = Segment;
    fn next(&mut self) -> Option<Segment> {
        let mut it = self.text[self.offset..].char_indices();
        let (_, first) = it.next()?;
        let mut cluster = Cluster::default();
        cluster.push(properties(first));
        let start = self.index;
        let mut end = start + 1;
        let mut stop = self.text.len();
        for (offset, c) in it {
            let row = properties(c);
            if !cluster.joins(row) {
                stop = self.offset + offset;
                break;
            }
            cluster.push(row);
            end += 1;
        }
        let text = self.text[self.offset..stop].to_string();
        self.offset = stop;
        self.index = end;
        Some(Segment { start, end, text })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_grapheme_boundaries() {
        let mut text = String::new();
        flate2::read::GzDecoder::new(&include_bytes!("../data/GraphemeBreakTest.txt.gz")[..])
            .read_to_string(&mut text)
            .unwrap();
        let mut count = 0;
        for (i, line) in text.lines().enumerate() {
            let row = line.split('#').next().unwrap().trim();
            if row.is_empty() {
                continue;
            }
            let mut positions = vec![];
            let mut s = String::new();
            let mut n = 0;
            for token in row.split_whitespace() {
                match token {
                    "÷" => positions.push(n),
                    "×" => {}
                    _ => {
                        s.push(decode(token));
                        n += 1;
                    }
                }
            }
            let actual = std::iter::once(0)
                .chain(Graphemes::new(Rc::from(s)).map(|p| p.end))
                .collect::<Vec<_>>();
            assert_eq!(actual, positions, "line {}", i + 1);
            count += 1;
        }
        assert_eq!(count, 766);
    }
}
