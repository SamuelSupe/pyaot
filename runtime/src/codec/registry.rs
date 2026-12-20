//! Custom codecs run as compiled callbacks in the program's own registry.
//! Native conversions stay on a direct path until a search function or an
//! override for the selected policy becomes visible in this module context.
use super::*;

impl Vm {
    pub(crate) fn codec_registry(&mut self, encoding: &str, errors: &str) -> Py<Option<V>> {
        validate_name(encoding)?;
        validate_name(errors)?;
        if canonical(encoding).is_err()
            && self.modules.attr("_codecs").is_none()
            && self.program.modules.iter().any(|m| m.name == "_codecs")
        {
            self.import("_codecs")?;
        }
        Ok(self.active_registry(encoding, errors))
    }
    fn active_registry(&self, encoding: &str, errors: &str) -> Option<V> {
        let registry = self.modules.attr("_codecs")?;
        let attrs = registry.attrs()?;
        if attrs.attr("_custom")?.attr(errors).is_some() || canonical(encoding).is_err() {
            Some(registry)
        } else {
            None
        }
    }
    pub(crate) fn encode_string(
        &mut self,
        text: &str,
        encoding: &str,
        errors: Option<&str>,
    ) -> Py<Vec<u8>> {
        let policy = errors.unwrap_or("strict");
        let Some(registry) = self.codec_registry(encoding, policy)? else {
            return encode(text, encoding, policy);
        };
        let data = self.call_method(
            &registry,
            "_convert",
            &[
                V::str(text),
                V::str(encoding),
                errors.map(V::str).unwrap_or_default(),
                V::FALSE,
            ],
        )?;
        methods::binary::bytes_data(&data)
    }
    pub(crate) fn decode_bytes(
        &mut self,
        data: Vec<u8>,
        encoding: &str,
        errors: Option<&str>,
    ) -> Py {
        let policy = errors.unwrap_or("strict");
        let Some(registry) = self.codec_registry(encoding, policy)? else {
            return decode(&data, encoding, policy).map(V::str);
        };
        self.call_method(
            &registry,
            "_convert",
            &[
                V::bytes(data),
                V::str(encoding),
                errors.map(V::str).unwrap_or_default(),
                V::TRUE,
            ],
        )
    }
    // Codec classes use the low-level functions as unbound class attributes.
    // Native descriptors preserve their calling convention and pickle identity.
    pub(crate) fn codec_primitives(&self) -> V {
        let d = V::dict();
        for enc in [
            "utf_7",
            "utf_8",
            "utf_16",
            "utf_16_le",
            "utf_16_be",
            "utf_32",
            "utf_32_le",
            "utf_32_be",
            "ascii",
            "latin_1",
            "unicode_escape",
            "raw_unicode_escape",
        ] {
            for op in ["encode", "decode"] {
                let name = format!("{enc}_{op}");
                d.put(&name, self.native_descriptor(format!("_codecs.{name}")));
            }
        }
        for name in ["readbuffer_encode", "utf_16_ex_decode", "utf_32_ex_decode"] {
            d.put(name, self.native_descriptor(format!("_codecs.{name}")));
        }
        d
    }
    pub(crate) fn codec_primitive(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        let registry = self
            .modules
            .attr("_codecs")
            .ok_or_else(|| err("RuntimeError", "codec module not initialized"))?;
        let mut params = Vec::with_capacity(args.len() + 1);
        params.push(V::str(name));
        params.extend_from_slice(args);
        self.call_method(&registry, "_primitive", &params)
    }
    pub(crate) fn multibyte_call(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("_multibyte", args, 6, 6)?;
        no_kw("_multibyte", kw)?;
        let codec = canonical(args[0].as_str()?)?;
        if !is_cjk(codec) {
            return Err(ty("expected a multibyte encoding"));
        }
        let policy = args[2].as_str()?;
        let final_chunk = self.truth(&args[3])?;
        let bits = self
            .index_integer(&args[4])?
            .to_u64()
            .ok_or_else(|| overflow("invalid codec state"))?;
        let (result, consumed, state) = if self.truth(&args[5])? {
            let input = methods::binary::bytes_data(&args[1])?;
            let (s, n, bits) = decode_chunk(codec, &input, policy, final_chunk, bits)?;
            (V::str(s), n, bits)
        } else {
            let (b, n, bits) = encode_chunk(codec, args[1].as_str()?, policy, final_chunk, bits)?;
            (V::bytes(b), n, bits)
        };
        Ok(V::tuple(vec![
            result,
            V::int(consumed as i64),
            V::big(state.into()),
        ]))
    }
    pub(crate) fn raw_codec(&mut self, args: &[V], kw: &Kw) -> Py {
        no_kw("_raw_codec", kw)?;
        arity("_raw_codec", args, 4, 4)?;
        let codec = args[1].as_str()?;
        let policy = args[2].as_str()?;
        if self.truth(&args[3])? {
            decode(&methods::binary::bytes_data(&args[0])?, codec, policy).map(V::str)
        } else {
            encode(args[0].as_str()?, codec, policy).map(V::bytes)
        }
    }
}
