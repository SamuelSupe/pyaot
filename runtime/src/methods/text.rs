use super::*;
use pyaot_unicode::{self as ucd, properties};
fn whitespace(c: char) -> bool {
    properties(c).space()
}
fn trim<'a>(s: &'a str, n: &str, args: &[V]) -> Py<&'a str> {
    arity(n, args, 0, 1)?;
    let chars = args
        .first()
        .filter(|v| !v.is_none())
        .map(V::as_str)
        .transpose()?;
    if let Some(chars) = chars
        && pytext::wide(s)
    {
        let mut from = 0;
        let mut to = 0;
        let mut leading = n != "rstrip";
        for unit in pytext::units(s) {
            if chars.contains(unit) {
                if leading {
                    from += unit.len();
                    to = from
                }
            } else {
                leading = false;
                to = unit.as_ptr() as usize - s.as_ptr() as usize + unit.len()
            }
        }
        return Ok(&s[from..if n == "lstrip" { s.len() } else { to }]);
    }
    let test = |c: char| chars.map_or_else(|| whitespace(c), |v| v.contains(c));
    Ok(match n {
        "strip" => s.trim_matches(test),
        "lstrip" => s.trim_start_matches(test),
        _ => s.trim_end_matches(test),
    })
}
fn split_space(s: &str, n: i64, right: bool) -> Vec<&str> {
    let mut parts = vec![];
    let mut rest = s;
    loop {
        rest = if right {
            rest.trim_end_matches(whitespace)
        } else {
            rest.trim_start_matches(whitespace)
        };
        if rest.is_empty() {
            break;
        }
        if n >= 0 && parts.len() == n as usize {
            parts.push(rest);
            break;
        }
        let pos = if right {
            rest.rfind(whitespace)
        } else {
            rest.find(whitespace)
        };
        let Some(i) = pos else {
            parts.push(rest);
            break;
        };
        if right {
            let end = i + rest[i..].chars().next().unwrap().len_utf8();
            parts.push(&rest[end..]);
            rest = &rest[..i];
        } else {
            parts.push(&rest[..i]);
            rest = &rest[i..];
        }
    }
    if right {
        parts.reverse()
    }
    parts
}
fn split_lines(text: &str, keep: bool) -> Vec<V> {
    let mut start = 0;
    let mut lines = vec![];
    let mut chars = text.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        if matches!(
            ch,
            '\r' | '\n' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            let mut end = i + ch.len_utf8();
            if ch == '\r' && chars.next_if(|(_, ch)| *ch == '\n').is_some() {
                end += 1;
            }
            lines.push(V::str(&text[start..if keep { end } else { i }]));
            start = end;
        }
    }
    if start < text.len() {
        lines.push(V::str(&text[start..]))
    }
    lines
}
fn split(s: &str, right: bool, args: &[V], kw: &Kw) -> Py {
    arity("split", args, 0, 2)?;
    keywords("split", kw, &["sep", "maxsplit"])?;
    let sep = args
        .first()
        .or_else(|| kw.get("sep"))
        .filter(|v| !v.is_none())
        .map(V::as_str)
        .transpose()?;
    let count = args
        .get(1)
        .or_else(|| kw.get("maxsplit"))
        .map(V::as_i64)
        .transpose()?
        .unwrap_or(-1);
    let max = if count < 0 {
        usize::MAX
    } else {
        count as usize + 1
    };
    let pieces = match sep {
        None => split_space(s, count, right),
        Some("") => return Err(value_error("empty separator")),
        Some(p) if right => {
            let mut pieces = s.rsplitn(max, p).collect::<Vec<_>>();
            pieces.reverse();
            pieces
        }
        Some(p) => s.splitn(max, p).collect(),
    };
    Ok(V::list(pieces.into_iter().map(V::str).collect()))
}
fn title(s: &str) -> bool {
    let mut any = false;
    let mut cased = false;
    for row in s.chars().map(properties) {
        if row.cased() {
            if row.lowercase() != cased {
                return false;
            }
            any = true;
        }
        cased = row.cased();
    }
    any
}
pub fn codec<'a>(args: &'a [V], kw: &'a Kw) -> Py<(&'a str, Option<&'a str>)> {
    let [encoding, errors] = named("codec", args, kw, ["encoding", "errors"], 0)?;
    let enc = encoding.map(V::as_str).transpose()?.unwrap_or("utf-8");
    let errors = errors.map(V::as_str).transpose()?;
    if enc.contains('\0') || errors.is_some_and(|s| s.contains('\0')) {
        return Err(value_error("embedded null character"));
    }
    Ok((enc, errors))
}
impl Vm {
    pub(super) fn text_method(&mut self, source: &IndexedText, n: &str, args: &[V], kw: &Kw) -> Py {
        let s = source.as_ref();
        if !matches!(
            n,
            "format"
                | "format_map"
                | "split"
                | "rsplit"
                | "splitlines"
                | "replace"
                | "encode"
                | "expandtabs"
        ) {
            no_kw(n, kw)?
        }
        match n {
            "strip" | "lstrip" | "rstrip" => return trim(s, n, args).map(V::str),
            "split" | "rsplit" => return split(s, n == "rsplit", args, kw),
            "join" => {
                arity(n, args, 1, 1)?;
                let iter = self.iter(&args[0])?;
                let mut result = String::new();
                let mut i = 0;
                let mut first = None;
                while let Some(part) = self.next(&iter)? {
                    if i == 0 && matches!(part.obj(), Some(Obj::Str(_))) {
                        first = Some(part.clone())
                    }
                    let segment = part.text().ok_or_else(|| {
                        ty(format!(
                            "sequence item {i}: expected str instance, {} found",
                            part.type_name()
                        ))
                    })?;
                    if i != 0 {
                        result.push_str(s)
                    }
                    result.push_str(segment);
                    i += 1;
                }
                if i == 1
                    && let Some(part) = first
                {
                    return Ok(part);
                }
                return Ok(V::str(result));
            }
            "format" => return self.braces(s, args, kw, None).map(V::str),
            "format_map" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                return self.braces(s, &[], kw, Some(&args[0])).map(V::str);
            }
            "splitlines" => {
                arity(n, args, 0, 1)?;
                keywords(n, kw, &["keepends"])?;
                let keep = if let Some(v) = args.first().or_else(|| kw.get("keepends")) {
                    self.truth(v)?
                } else {
                    false
                };
                return Ok(V::list(split_lines(s, keep)));
            }
            "startswith" | "endswith" | "find" | "rfind" | "index" | "rindex" | "count" => {
                arity(n, args, 1, 3)?;
                let begin = args.get(1).cloned().unwrap_or_default();
                let end = args.get(2).cloned().unwrap_or_default();
                let len = source.chars_len();
                let (begin, end, _) = self.slice_parts(&begin, &end, &V::NONE)?;
                let (i, j, _) = sequence::indices(&begin, &end, &V::NONE, len)?;
                let invalid = begin.integer().is_some_and(|v| v > BigInt::from(len)) || i > j;
                let slice = if invalid {
                    ""
                } else {
                    source.range(i as usize, j as usize)
                };
                if matches!(n, "startswith" | "endswith") {
                    let tests = if let Some(Obj::Tuple(t)) = args[0].storage().obj() {
                        t.as_slice()
                    } else {
                        if args[0].text().is_none() {
                            return Err(ty(format!(
                                "{n} first arg must be str or a tuple of str, not {}",
                                args[0].type_name()
                            )));
                        }
                        &args[..1]
                    };
                    for part in tests {
                        let needle = part.as_str()?;
                        if !invalid
                            && if n == "startswith" {
                                slice.starts_with(needle)
                            } else {
                                slice.ends_with(needle)
                            }
                        {
                            return Ok(V::TRUE);
                        }
                    }
                    return Ok(V::FALSE);
                }
                let needle = args[0].as_str()?;
                if n == "count" {
                    return Ok(V::int(if invalid {
                        0
                    } else if needle.is_empty() {
                        j - i + 1
                    } else {
                        slice.matches(needle).count() as i64
                    }));
                }
                let pos = if invalid {
                    None
                } else if n.starts_with('r') {
                    slice.rfind(needle)
                } else {
                    slice.find(needle)
                };
                if pos.is_none() && n.ends_with("index") {
                    return Err(value_error("substring not found"));
                }
                return Ok(V::int(
                    pos.map(|p| pytext::len(&slice[..p]) as i64 + i)
                        .unwrap_or(-1),
                ));
            }
            "replace" => {
                arity(n, args, 2, 3)?;
                keywords(n, kw, &["count"])?;
                let count = args
                    .get(2)
                    .or_else(|| kw.get("count"))
                    .map(V::as_i64)
                    .transpose()?
                    .unwrap_or(-1);
                if args[0].as_str()?.is_empty() && pytext::wide(s) {
                    let mut out = String::new();
                    let add = args[1].as_str()?;
                    let mut remaining = usize::try_from(count).unwrap_or(usize::MAX);
                    for unit in pytext::units(s).chain(std::iter::once("")) {
                        if remaining != 0 {
                            out.push_str(add);
                            remaining -= 1
                        }
                        out.push_str(unit);
                    }
                    return Ok(V::str(out));
                }
                return Ok(V::str(s.replacen(
                    args[0].as_str()?,
                    args[1].as_str()?,
                    usize::try_from(count).unwrap_or(usize::MAX),
                )));
            }
            "partition" | "rpartition" => {
                arity(n, args, 1, 1)?;
                let sep = args[0].as_str()?;
                if sep.is_empty() {
                    return Err(value_error("empty separator"));
                }
                let result = if n == "partition" {
                    s.split_once(sep)
                } else {
                    s.rsplit_once(sep)
                };
                let (l, m, r) = if let Some((a, b)) = result {
                    (a, sep, b)
                } else if n == "partition" {
                    (s, "", "")
                } else {
                    ("", "", s)
                };
                return Ok(V::tuple(vec![V::str(l), V::str(m), V::str(r)]));
            }
            "removeprefix" | "removesuffix" => {
                arity(n, args, 1, 1)?;
                let needle = args[0].as_str()?;
                return Ok(V::str(
                    if n == "removeprefix" {
                        s.strip_prefix(needle)
                    } else {
                        s.strip_suffix(needle)
                    }
                    .unwrap_or(s),
                ));
            }
            "ljust" | "rjust" | "center" | "zfill" => {
                arity(n, args, 1, if n == "zfill" { 1 } else { 2 })?;
                let width = args[0].as_i64()?.max(0) as usize;
                let extra = width.saturating_sub(source.chars_len());
                if extra > 100_000_000 {
                    return Err(err("MemoryError", ""));
                }
                if n == "zfill" {
                    let pos = usize::from(s.starts_with(['+', '-']));
                    return Ok(V::str(format!(
                        "{}{}{}",
                        &s[..pos],
                        "0".repeat(extra),
                        &s[pos..]
                    )));
                }
                let fill = args.get(1).map(V::as_str).transpose()?.unwrap_or(" ");
                if pytext::single(fill).is_none() {
                    return Err(ty("fill character must be exactly one character long"));
                }
                let left = match n {
                    "ljust" => 0,
                    "rjust" => extra,
                    _ => extra / 2 + (extra & width & 1),
                };
                return Ok(V::str(format!(
                    "{}{s}{}",
                    fill.repeat(left),
                    fill.repeat(extra - left)
                )));
            }
            "encode" => {
                let (encoding, policy) = codec(args, kw)?;
                return self.encode_string(s, encoding, policy).map(V::bytes);
            }
            "expandtabs" => {
                arity(n, args, 0, 1)?;
                let k = args
                    .first()
                    .or_else(|| kw.get("tabsize"))
                    .map(V::as_i64)
                    .transpose()?
                    .unwrap_or(8)
                    .max(0) as usize;
                if k > 10_000_000 {
                    return Err(overflow("tab size too large"));
                }
                return Ok(V::str(pytext::expand_tabs(s, k)));
            }
            "translate" => {
                arity(n, args, 1, 1)?;
                let mut result = String::new();
                for unit in pytext::units(s) {
                    match self.get_item(&args[0], &V::int(pytext::point(unit) as i64)) {
                        Ok(v) if v.is_none() => {}
                        Ok(v) if v.is_int() => pytext::push(
                            &mut result,
                            v.integer()
                                .and_then(|i| i.to_u32())
                                .filter(|cp| *cp <= 0x10ffff)
                                .ok_or_else(|| value_error("invalid Unicode code point"))?,
                        ),
                        Ok(v) => result.push_str(v.as_str()?),
                        Err(e) if matches!(e.type_name().as_ref(), "KeyError" | "IndexError") => {
                            result.push_str(unit)
                        }
                        Err(e) => return Err(e),
                    }
                }
                return Ok(V::str(result));
            }
            _ => {}
        }
        arity(n, args, 0, 0)?;
        Ok(match n {
            "upper" | "lower" | "casefold" | "title" | "swapcase" | "capitalize" => {
                V::str(ucd::change_case(s, n))
            }
            "isascii" => V::bool(s.is_ascii()),
            "isprintable" => V::bool(s.chars().all(ucd::printable)),
            "isspace" => V::bool(!s.is_empty() && s.chars().all(whitespace)),
            "isalpha" => V::bool(!s.is_empty() && s.chars().all(|c| properties(c).alpha())),
            "isalnum" => V::bool(
                !s.is_empty()
                    && s.chars()
                        .map(properties)
                        .all(|r| r.alpha() || r.numeric().is_some()),
            ),
            "isnumeric" => {
                V::bool(!s.is_empty() && s.chars().all(|c| properties(c).numeric().is_some()))
            }
            "isdigit" => {
                V::bool(!s.is_empty() && s.chars().all(|c| properties(c).digit().is_some()))
            }
            "isdecimal" => {
                V::bool(!s.is_empty() && s.chars().all(|c| properties(c).decimal().is_some()))
            }
            "islower" | "isupper" => {
                let mut cased = s.chars().map(properties).filter(|r| r.cased()).peekable();
                V::bool(
                    cased.peek().is_some()
                        && cased.all(|r| {
                            if n == "islower" {
                                r.lowercase()
                            } else {
                                r.uppercase()
                            }
                        }),
                )
            }
            "istitle" => V::bool(title(s)),
            "isidentifier" => V::bool(ucd::identifier(s)),
            _ => return Err(unsupported(format!("str.{n}"))),
        })
    }
}
