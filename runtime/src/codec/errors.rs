//! Unicode exceptions keep their original args, while str(error) follows
//! the mutable error fields that a codec handler may have changed.
use super::*;

#[derive(Clone, Copy)]
enum Conversion {
    Decode,
    Encode,
    Translate,
}

impl Vm {
    fn conversion(&self, x: &V) -> Option<Conversion> {
        let cls = self.type_of(x).ok()?;
        if !self.subtype(&cls, &self.classes["UnicodeError"]) {
            return None;
        }
        if self.subtype(&cls, &self.classes["UnicodeDecodeError"]) {
            Some(Conversion::Decode)
        } else if self.subtype(&cls, &self.classes["UnicodeEncodeError"]) {
            Some(Conversion::Encode)
        } else if self.subtype(&cls, &self.classes["UnicodeTranslateError"]) {
            Some(Conversion::Translate)
        } else {
            None
        }
    }
    pub(crate) fn init_codec_error(&mut self, x: &V, args: &[V]) -> Py<()> {
        let Some(kind) = self.conversion(x) else {
            return Ok(());
        };
        let offset = usize::from(!matches!(kind, Conversion::Translate));
        let n = offset + 4;
        if args.len() != n {
            return Err(ty(format!(
                "function takes exactly {n} arguments ({} given)",
                args.len()
            )));
        }
        let string = |i: usize| {
            let v = &args[i];
            if v.text().is_none() {
                Err(ty(format!(
                    "argument {} must be str, not {}",
                    i + 1,
                    v.type_name()
                )))
            } else {
                Ok(v.clone())
            }
        };
        let encoding = if offset == 0 { V::NONE } else { string(0)? };
        let value = if matches!(kind, Conversion::Decode) {
            let data = &args[offset];
            if matches!(data.obj(), Some(Obj::Bytes(_))) {
                data.clone()
            } else {
                V::bytes(methods::binary::bytes_data(data).map_err(|_| {
                    ty(format!(
                        "a bytes-like object is required, not '{}'",
                        data.type_name()
                    ))
                })?)
            }
        } else {
            string(offset)?
        };
        let start = V::int(self.index(&args[offset + 1])?);
        let end = V::int(self.index(&args[offset + 2])?);
        let reason = string(offset + 3)?;
        let fields = x.fault().unwrap().members();
        for (key, v) in [
            ("encoding", encoding),
            ("object", value),
            ("start", start),
            ("end", end),
            ("reason", reason),
        ] {
            fields.put(key, v);
        }
        Ok(())
    }
    pub(crate) fn codec_error_text(&mut self, x: &V) -> Py<Option<String>> {
        let Some(kind) = self.conversion(x) else {
            return Ok(None);
        };
        let attrs = x.fault().unwrap().members();
        if attrs.attr("object").is_none_or(|o| o.is_none()) {
            return Ok(Some(String::new()));
        }
        let start = attrs.attr("start").unwrap_or_else(|| V::int(0)).as_i64()?;
        let end = attrs.attr("end").unwrap_or_else(|| V::int(0)).as_i64()?;
        let reason = self.string(&attrs.attr("reason").unwrap_or_default())?;
        let codec = self.string(&attrs.attr("encoding").unwrap_or_default())?;
        // Conversion can execute user code which replaces the error object.
        let obj = attrs.attr("object").unwrap_or_default();
        if matches!(kind, Conversion::Decode) {
            if !matches!(obj.storage().obj(), Some(Obj::Bytes(_))) {
                return Err(ty("object attribute must be bytes"));
            }
        } else if obj.text().is_none() {
            return Err(ty("object attribute must be str"));
        }
        let (action, unit) = match kind {
            Conversion::Translate => ("can't translate".to_owned(), "character"),
            Conversion::Encode => (format!("'{codec}' codec can't encode"), "character"),
            Conversion::Decode => (format!("'{codec}' codec can't decode"), "byte"),
        };
        let item = if start >= 0 && start.checked_add(1) == Some(end) {
            match kind {
                Conversion::Decode => methods::binary::bytes_data(&obj)?
                    .get(start as usize)
                    .map(|b| format!("0x{b:02x}")),
                _ => pytext::points(obj.as_str()?)
                    .nth(start as usize)
                    .map(|c| format!("'{}'", pytext::escaped(c))),
            }
        } else {
            None
        };
        let phrase = match item {
            Some(v) => format!("{unit} {v} in position {start}"),
            None => format!("{unit}s in position {start}-{}", i128::from(end) - 1),
        };
        Ok(Some(format!("{action} {phrase}: {reason}")))
    }
}
