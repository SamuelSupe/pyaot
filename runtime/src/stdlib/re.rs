//! Regular expressions with Python character offsets and distinct text and
//! bytes subjects. Every byte maps to exactly one scalar in the backend input.
use super::*;
mod engine;
use crate::methods::binary::bytes_data;
pub use syntax::Pattern;
mod cursor;
mod replacement;
mod syntax;
pub use cursor::Cursor;

pub(super) fn pattern_text(value: &V) -> Py<String> {
    if let Some(s) = value.text() {
        Ok(s.to_owned())
    } else {
        Ok(bytes_data(value)?.into_iter().map(char::from).collect())
    }
}
pub(super) fn from_text(text: &str, bytes: bool) -> V {
    if bytes {
        V::bytes(text.chars().map(|c| c as u8).collect())
    } else {
        V::str(text)
    }
}
fn group_index(vm: &mut Vm, obj: &V, group: &V) -> Py<usize> {
    let x = match group.text() {
        Some(name) => obj
            .attrs()
            .and_then(|a| a.attr("_names"))
            .and_then(|d| d.attr(name))
            .ok_or_else(|| index_error("no such group"))?
            .as_i64()?,
        None if group.storage().is_int() || vm.special(group, "__index__")?.is_some() => {
            return vm
                .index_integer(group)?
                .to_usize()
                .ok_or_else(|| index_error("no such group"));
        }
        None => return Err(index_error("no such group")),
    };
    usize::try_from(x).map_err(|_| index_error("no such group"))
}
fn nth(obj: &V, field: &str, index: usize) -> Py {
    let v = obj
        .attrs()
        .and_then(|a| a.attr(field))
        .ok_or_else(|| ty("invalid match object"))?;
    let Some(Obj::Tuple(xs)) = v.obj() else {
        return Err(ty("invalid match data"));
    };
    xs.get(index)
        .cloned()
        .ok_or_else(|| index_error("no such group"))
}
impl Vm {
    pub(crate) fn match_group(&mut self, obj: &V, index: usize) -> Py {
        let group = nth(obj, "_groups", index)?;
        let subject = obj
            .attrs()
            .and_then(|a| a.attr("string"))
            .ok_or_else(|| ty("invalid match"))?;
        if group.is_none() || matches!(subject.storage().obj(), Some(Obj::Str(_) | Obj::Bytes(_))) {
            return Ok(group);
        }
        // Match owns the original subject, not a buffer lease. A bytearray
        // may be shorter by the time the user asks for the captured slice.
        let span = nth(obj, "regs", index)?;
        let Some(Obj::Tuple(items)) = span.obj() else {
            return Err(ty("invalid match range"));
        };
        let from = items[0].as_i64()? as usize;
        let to = items[1].as_i64()? as usize;
        self.with_buffer(&subject, false, |_, m| {
            m.read_contiguous(|data| {
                Ok(V::bytes(
                    data[from.min(data.len())..to.min(data.len())].to_vec(),
                ))
            })
        })
    }
    pub(crate) fn pattern_repr(&mut self, pattern: &Pattern, attrs: &V) -> Py<String> {
        let source = attrs.attr("pattern").unwrap_or_default();
        let mut flags = pattern.flags as u32;
        if source.text().is_some() && flags & (4 | 32 | 256) == 32 {
            flags &= !32
        }
        let mut names = vec![];
        for (mask, name) in [
            (2, "IGNORECASE"),
            (4, "LOCALE"),
            (8, "MULTILINE"),
            (16, "DOTALL"),
            (32, "UNICODE"),
            (64, "VERBOSE"),
            (128, "DEBUG"),
            (256, "ASCII"),
        ] {
            if flags & mask != 0 {
                names.push(format!("re.{name}"));
                flags &= !mask
            }
        }
        if flags != 0 {
            names.push(format!("0x{flags:x}"))
        }
        let shown = self.repr(&source)?;
        let shown = pytext::units(&shown).take(200).collect::<String>();
        let suffix = if names.is_empty() {
            String::new()
        } else {
            format!(", {}", names.join("|"))
        };
        Ok(format!("re.compile({shown}{suffix})"))
    }
    pub(crate) fn match_repr(&mut self, m: &V) -> Py<String> {
        let span = nth(m, "regs", 0)?;
        let value = self.match_group(m, 0)?;
        let shown = self.repr(&value)?;
        let shown = pytext::units(&shown).take(50).collect::<String>();
        Ok(format!(
            "<re.Match object; span={}, match={shown}>",
            self.repr(&span)?
        ))
    }
    pub fn init_sre(&self, attrs: &V) {
        export(
            attrs,
            "_sre",
            "compile template unicode_iscased ascii_iscased unicode_tolower ascii_tolower",
        );
        attrs.put("CODESIZE", V::int(4));
        attrs.put("MAGIC", V::int(20230612));
        attrs.put("MAXREPEAT", V::int(4294967295));
        attrs.put("MAXGROUPS", V::int(1073741823));
        for key in ["Pattern", "Match"] {
            self.classes[key]
                .attrs()
                .unwrap()
                .put("__module__", V::str("re"));
        }
    }
    pub fn sre_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if n == "template" {
            arity(n, args, 2, 2)?;
            no_kw(n, kw)?;
            return replacement::template(&args[1]);
        }
        if n != "compile" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            let cp = self.index(&args[0])? as u32;
            return Ok(match n {
                "unicode_iscased" => V::bool(engine::iscased(cp)),
                "ascii_iscased" => V::bool(cp < 128 && (cp as u8).is_ascii_alphabetic()),
                "unicode_tolower" => V::int(syntax::Fold::Unicode.lower(cp) as i64),
                "ascii_tolower" => V::int(syntax::Fold::Ascii.lower(cp) as i64),
                _ => return Err(ty("unknown regular expression primitive")),
            });
        }
        let [source, flags, code, groups, index, names] = named(
            "compile",
            args,
            kw,
            [
                "pattern",
                "flags",
                "code",
                "groups",
                "groupindex",
                "indexgroup",
            ],
            6,
        )?;
        let source = source.unwrap();
        let binary = if source.is_none() {
            None
        } else if source.text().is_some() {
            Some(false)
        } else if matches!(source.storage().obj(), Some(Obj::Bytes(_))) {
            Some(true)
        } else {
            return Err(ty("first argument must be string or compiled pattern"));
        };
        let flags = self.index(flags.unwrap())?;
        let groups =
            usize::try_from(self.index(groups.unwrap())?).map_err(|_| syntax::invalid())?;
        if groups > 1073741823 {
            return Err(syntax::invalid());
        }
        let Some(Obj::List(code)) = code.unwrap().obj() else {
            return Err(ty("code must be list"));
        };
        let Some(Obj::Tuple(names)) = names.unwrap().obj() else {
            return Err(ty("indexgroup must be tuple"));
        };
        let index = index.unwrap();
        if !index.is_dict() {
            return Err(ty("groupindex must be dict"));
        }
        let words = code
            .borrow()
            .iter()
            .map(|v| {
                u32::try_from(v.as_i64()?)
                    .map_err(|_| overflow("regular expression code size limit exceeded"))
            })
            .collect::<Py<Vec<_>>>()?;
        if names.len() > groups + 1 || groups > words.len() {
            return Err(syntax::invalid());
        }
        let mut label = names
            .iter()
            .map(|v| {
                if v.is_none() {
                    Ok(None)
                } else {
                    Ok(Some(v.as_str()?.to_owned()))
                }
            })
            .collect::<Py<Vec<_>>>()?;
        label.resize(groups + 1, None);
        let pattern = syntax::decode(words, label, binary, flags)?;
        let attrs = V::dict();
        attrs.put("pattern", source.clone());
        attrs.put("flags", V::int(flags));
        attrs.put("groups", V::int(groups as i64));
        attrs.put("groupindex", V::new(Obj::Proxy(index.clone())));
        Ok(V::new(Obj::Pattern(Box::new(pattern), attrs)))
    }
    pub fn scanner_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        arity(n, args, 0, 0)?;
        no_kw(n, kw)?;
        let state = o
            .attrs()
            .and_then(|a| a.attr("_cursor"))
            .ok_or_else(syntax::invalid)?;
        let Some(Obj::Iter(iter)) = state.obj() else {
            return Err(syntax::invalid());
        };
        let mut borrowed = iter
            .try_borrow_mut()
            .map_err(|_| value_error("scanner already executing"))?;
        let IteratorState::Matches(cursor) = &mut *borrowed else {
            return ok();
        };
        Ok(cursor
            .search(n)?
            .map(|m| cursor.object(&m))
            .unwrap_or_default())
    }
    pub fn pattern_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(n, "__copy__" | "__deepcopy__") {
            return Ok(o.clone());
        }
        let n = if n == "prefixmatch" { "match" } else { n };
        let sub = matches!(n, "sub" | "subn");
        let splitting = n == "split";
        let mut start = 0;
        let mut end = i64::MAX;
        let (arg, repl, count) = if sub {
            let [repl, s, count] = named(n, args, kw, ["repl", "string", "count"], 2)?;
            (s.unwrap(), repl, count)
        } else if splitting {
            let [s, count] = named(n, args, kw, ["string", "maxsplit"], 1)?;
            (s.unwrap(), None, count)
        } else {
            let [s, pos, endpos] = named(n, args, kw, ["string", "pos", "endpos"], 1)?;
            if let Some(v) = pos {
                start = self.index(v)?
            }
            if let Some(v) = endpos {
                end = self.index(v)?
            }
            (s.unwrap(), None, None)
        };
        let mut cursor = Cursor::new(self, o, arg, start, end)?;
        if n == "scanner" {
            let attrs = V::dict();
            attrs.put("pattern", o.clone());
            attrs.put(
                "_cursor",
                V::iterator(IteratorState::Matches(Box::new(cursor))),
            );
            return Ok(V::new(Obj::Record {
                kind: "SRE_Scanner".into(),
                attrs,
            }));
        }
        if matches!(n, "match" | "fullmatch" | "search") {
            return Ok(cursor
                .search(n)?
                .map(|hit| cursor.object(&hit))
                .unwrap_or_default());
        }
        if n == "finditer" {
            return Ok(V::iterator(IteratorState::Matches(Box::new(cursor))));
        }
        let limit = count.map(|v| self.index(v)).transpose()?.unwrap_or(0);
        let limit = if limit == 0 {
            usize::MAX
        } else {
            limit.max(0) as usize
        };
        let parts = match repl {
            Some(v) if !self.is_callable(v)? => {
                Some(replacement::parse(self, o, v, cursor.binary)?)
            }
            _ => None,
        };
        let mut items = vec![];
        let mut out = String::new();
        let mut last = 0;
        let mut count = 0;
        while count < limit {
            let Some(hit) = cursor.search(n)? else { break };
            count += 1;
            let (start, end) = hit.spans[0].unwrap();
            if n == "findall" {
                let value = |i: usize| {
                    from_text(
                        hit.spans[i].map_or("", |(a, b)| cursor.part(a, b)),
                        cursor.binary,
                    )
                };
                items.push(match hit.spans.len() {
                    1 => value(0),
                    2 => value(1),
                    n => V::tuple((1..n).map(value).collect()),
                });
            } else if splitting {
                items.push(from_text(cursor.part(last, start), cursor.binary));
                for i in 1..hit.spans.len() {
                    items.push(cursor.group(&hit, i))
                }
            } else if let Some(repl) = repl {
                out.push_str(cursor.part(last, start));
                if let Some(parts) = &parts {
                    for part in parts {
                        match part {
                            replacement::Part::Literal(s) => out.push_str(s),
                            replacement::Part::Group(i) => {
                                if let Some((start, end)) = hit.spans[*i] {
                                    out.push_str(cursor.part(start, end))
                                }
                            }
                        }
                    }
                } else {
                    let result = self.call1(repl, &cursor.object(&hit))?;
                    if !result.is_none() {
                        if result.text().is_none() != cursor.binary {
                            return Err(ty("replacement type does not match input type"));
                        }
                        out.push_str(&pattern_text(&result)?)
                    }
                }
            } else {
                return Err(unsupported(format!("Pattern.{n}")));
            }
            last = end;
        }
        if sub {
            out.push_str(cursor.tail(last));
            let value = from_text(&out, cursor.binary);
            return Ok(if n == "subn" {
                V::tuple(vec![value, V::int(count as i64)])
            } else {
                value
            });
        }
        if splitting {
            items.push(from_text(cursor.tail(last), cursor.binary))
        }
        Ok(V::list(items))
    }
    pub fn match_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(n, "__copy__" | "__deepcopy__") {
            return Ok(o.clone());
        }
        if n == "expand" {
            let [template] = named(n, args, kw, ["template"], 1)?;
            return replacement::expand(self, o, template.unwrap());
        }
        if matches!(n, "groups" | "groupdict") {
            arity(n, args, 0, 1)?;
            keywords(n, kw, &["default"])?;
            let default = args
                .first()
                .or_else(|| kw.get("default"))
                .cloned()
                .unwrap_or_default();
            let fill = |v: V| if v.is_none() { default.clone() } else { v };
            if n == "groups" {
                let groups = self.get_attr(o, "_groups")?;
                let count = self.length(&groups)?;
                return Ok(V::tuple(
                    (1..count)
                        .map(|i| self.match_group(o, i).map(fill))
                        .collect::<Py<_>>()?,
                ));
            }
            let names = self.get_attr(o, "_names")?;
            let result = V::dict();
            for (k, i) in names.map()?.snapshot() {
                result.put(
                    k.as_str()?,
                    fill(self.match_group(o, i.as_i64()? as usize)?),
                );
            }
            return Ok(result);
        }
        no_kw(n, kw)?;
        if n == "group" && args.len() > 1 {
            let groups = args
                .iter()
                .map(|arg| {
                    let i = group_index(self, o, arg)?;
                    self.match_group(o, i)
                })
                .collect::<Py<_>>()?;
            return Ok(V::tuple(groups));
        }
        arity(n, args, 0, 1)?;
        let i = args
            .first()
            .map(|v| group_index(self, o, v))
            .transpose()?
            .unwrap_or(0);
        if n == "group" {
            return self.match_group(o, i);
        }
        let span = nth(o, "regs", i)?;
        if n == "span" {
            Ok(span)
        } else {
            self.get_item(&span, &V::int(i64::from(n == "end")))
        }
    }
}
