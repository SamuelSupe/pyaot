use super::*;
use pyaot_unicode as ucd;

pub fn init(vm: &Vm, attrs: &V) {
    export(
        attrs,
        "unicodedata",
        "category bidirectional combining mirrored east_asian_width \
        decomposition decimal digit numeric name lookup normalize is_normalized block \
        extended_pictographic grapheme_cluster_break indic_conjunct_break isxidstart isxidcontinue iter_graphemes",
    );
    attrs.put("unidata_version", V::str(ucd::VERSION));
    let legacy = V::dict();
    export(
        &legacy,
        "unicodedata.ucd_3_2_0",
        "category bidirectional combining mirrored east_asian_width decomposition decimal digit numeric name lookup normalize is_normalized",
    );
    legacy.put("unidata_version", V::str("3.2.0"));
    attrs.put("UCD", vm.classes["UCD"].clone());
    attrs.put(
        "ucd_3_2_0",
        V::new(Obj::Record {
            kind: "UCD".into(),
            attrs: legacy,
        }),
    );
    for t in ["UCD", "GraphemeBreakIterator", "Segment"] {
        if let Some(ns) = vm.classes[t].attrs() {
            ns.put("__module__", V::str("unicodedata"));
        }
    }
}

impl Vm {
    pub fn unicode_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let (n, old) = n
            .strip_prefix("ucd_3_2_0.")
            .map_or((n, false), |name| (name, true));
        if matches!(n, "normalize" | "is_normalized") {
            arity(n, args, 2, 2)?;
            let form = args[0].as_str()?;
            let s = args[1].as_str()?;
            if s.is_empty() {
                return Ok(if n == "normalize" {
                    V::str("")
                } else {
                    V::TRUE
                });
            }
            let value = if old {
                ucd::normalize_32(form, s)
            } else {
                ucd::normalize(form, s)
            }
            .ok_or_else(|| value_error("invalid normalization form"))?;
            return Ok(if n == "normalize" {
                if s == value {
                    args[1].storage().clone()
                } else {
                    V::str(value)
                }
            } else {
                V::bool(s == value)
            });
        }
        if n == "iter_graphemes" {
            arity(n, args, 1, 3)?;
            let Some(Obj::Str(text)) = args[0].storage().obj() else {
                return Err(ty("expected str"));
            };
            let (start, text) = if args.len() == 1 {
                (0, text.shared())
            } else {
                let size = text.chars().count() as i64;
                let clamp = |i: i64| {
                    (if i < 0 {
                        (i + size).max(0)
                    } else {
                        i.min(size)
                    }) as usize
                };
                let start = clamp(self.index(&args[1])?);
                let end = if let Some(v) = args.get(2) {
                    clamp(self.index(v)?)
                } else {
                    size as usize
                };
                (
                    start,
                    Rc::from(
                        text.chars()
                            .skip(start)
                            .take(end.saturating_sub(start))
                            .collect::<String>(),
                    ),
                )
            };
            return Ok(V::iterator(IteratorState::Graphemes(
                ucd::Graphemes::new(text),
                start,
                args[0].clone(),
            )));
        }
        arity(
            n,
            args,
            1,
            if matches!(n, "decimal" | "digit" | "numeric" | "name") {
                2
            } else {
                1
            },
        )?;
        let s = args[0].as_str()?;
        if n == "lookup" {
            return ucd::lookup(s)
                .filter(|value| {
                    if !old {
                        return true;
                    }
                    // The 3.2 database has neither aliases nor named sequences.
                    let mut chars = value.chars();
                    let Some(ch) = chars.next() else { return false };
                    chars.next().is_none()
                        && !ucd::compat::change(ch as u32).unassigned()
                        && ucd::name(ch).is_some_and(|canonical| canonical.eq_ignore_ascii_case(s))
                })
                .map(V::str)
                .ok_or_else(|| self.key_error(&V::str(format!("undefined character name '{s}'"))));
        }
        let Some(cp) = pytext::single(s) else {
            return Err(ty(format!("{n}() argument must be a unicode character")));
        };
        let row = ucd::properties_of(cp);
        let optional = |value: Option<V>, why: &str| {
            value
                .or_else(|| args.get(1).cloned())
                .ok_or_else(|| value_error(why))
        };
        if old {
            let delta = ucd::compat::change(cp);
            match n {
                "category" => return Ok(V::str(delta.category(row))),
                "bidirectional" => return Ok(V::str(delta.bidi(row))),
                "mirrored" => return Ok(V::int(delta.mirrored(row).into())),
                "east_asian_width" => return Ok(V::str(delta.width(row))),
                "decimal" => {
                    return optional(
                        delta.decimal(row).map(|d| V::int(d.into())),
                        "not a decimal",
                    );
                }
                "numeric" => {
                    return optional(delta.numeric(row).map(V::float), "not a numeric character");
                }
                "name" if delta.unassigned() => return optional(None, "no such name"),
                "decomposition" if delta.unassigned() => return Ok(V::str("")),
                "combining" if delta.unassigned() => return Ok(V::int(0)),
                _ => {}
            }
        }
        Ok(match n {
            "category" => V::str(row.category()),
            "block" => V::str(row.block()),
            "combining" => V::int(row.combining().into()),
            "mirrored" => V::int(row.mirrored().into()),
            "bidirectional" => V::str(row.bidi()),
            "east_asian_width" => V::str(row.width()),
            "grapheme_cluster_break" => V::str(row.gcb()),
            "indic_conjunct_break" => V::str(row.incb()),
            "extended_pictographic" => V::bool(row.pictographic()),
            "isxidstart" => V::bool(row.xid_start()),
            "isxidcontinue" => V::bool(row.xid_continue()),
            "decomposition" => V::str(
                char::from_u32(cp)
                    .map(ucd::decomposition)
                    .unwrap_or_default(),
            ),
            "name" => {
                return optional(
                    char::from_u32(cp).and_then(ucd::name).map(V::str),
                    "no such name",
                );
            }
            "decimal" => return optional(row.decimal().map(|v| V::int(v.into())), "not a decimal"),
            "digit" => return optional(row.digit().map(|v| V::int(v.into())), "not a digit"),
            "numeric" => return optional(row.numeric().map(V::float), "not a numeric character"),
            _ => return Err(unsupported(format!("unicodedata.{n}"))),
        })
    }
}
