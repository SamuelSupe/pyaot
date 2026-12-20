//! Python marshal formats 0–6, strictly for data. Native code descriptors
//! cannot be replaced by, or constructed from, CPython bytecode.
use super::*;
use crate::methods::binary::bytes_data;
mod reader;
mod writer;

pub(super) const VERSION: i32 = 6;
const REF: u8 = 0x80;
const DEPTH: usize = 2000;
fn code_error(allow: bool) -> V {
    value_error(if allow {
        "marshal code objects are not supported by a native executable"
    } else {
        "code object not allowed"
    })
}
fn too_deep() -> V {
    value_error("object too deeply nested to marshal")
}

impl Vm {
    pub(super) fn marshal_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        let writing = matches!(n, "dumps" | "dump");
        let base = if n == "dump" { 2 } else { 1 };
        arity(n, args, base, base + usize::from(writing))?;
        keywords(n, kw, &["allow_code"])?;
        let allow = match kw.get("allow_code") {
            Some(v) => self.truth(v)?,
            None => true,
        };
        if writing {
            let version = match args.get(base) {
                Some(v) => i32::try_from(self.index(v)?)
                    .map_err(|_| overflow("Python int too large to convert to C int"))?,
                None => VERSION,
            };
            let bytes = V::bytes(writer::write(self, &args[0], version, allow, 0)?);
            if n == "dump" {
                self.call_method(&args[1], "write", &[bytes])
            } else {
                Ok(bytes)
            }
        } else {
            let src = if n == "loads" {
                reader::Input::Bytes(bytes_data(&args[0])?, 0)
            } else {
                let zero = self.call_method(&args[0], "read", &[V::int(0)])?;
                if !matches!(zero.storage().obj(), Some(Obj::Bytes(_))) {
                    return Err(ty("file.read() returned non-bytes"));
                }
                reader::Input::File(args[0].clone())
            };
            reader::read(self, src, allow)
        }
    }
}
