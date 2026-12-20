use super::*;

impl V {
    pub fn readonly_metadata(&self) -> bool {
        matches!(self.obj(), Some(Obj::Code { .. } | Obj::Pattern(..)))
            || matches!(self.obj(),Some(Obj::Record{kind,..}) if matches!(kind.as_str(),"Template"|"Interpolation"|"Match"|"SRE_Scanner"|"KeyWrapper"|"UCD"|"sentinel"|"code"|"Segment"|"GenericAlias"|"UnionType"|"TypeAliasType"))
    }
    pub fn template_parts(&self) -> Py<Vec<V>> {
        let attrs = self.attrs().ok_or_else(|| ty("expected a Template"))?;
        let strings = attrs
            .attr("strings")
            .ok_or_else(|| ty("missing template strings"))?;
        let fields = attrs
            .attr("interpolations")
            .ok_or_else(|| ty("missing template interpolations"))?;
        let (Some(Obj::Tuple(strings)), Some(Obj::Tuple(fields))) = (strings.obj(), fields.obj())
        else {
            return Err(ty("invalid template"));
        };
        let mut out = vec![];
        for (i, text) in strings.iter().enumerate() {
            if text.text() != Some("") {
                out.push(text.clone())
            }
            if let Some(v) = fields.get(i) {
                out.push(v.clone());
            }
        }
        Ok(out)
    }
}
impl Vm {
    pub fn template_call(&mut self, name: &str, args: &[V], kwargs: &Kw) -> Py {
        match name {
            "sentinel" => {
                arity(name, args, 1, 1)?;
                keywords(name, kwargs, &["repr"])?;
                if args[0].text().is_none() {
                    return Err(ty("sentinel() argument 1 must be str"));
                }
                let display = kwargs
                    .get("repr")
                    .filter(|v| !v.is_none())
                    .unwrap_or(&args[0]);
                if display.text().is_none() {
                    return Err(ty("sentinel() argument 'repr' must be str or None"));
                }
                let attrs = V::dict();
                attrs.put("__name__", args[0].clone());
                attrs.put(
                    "__module__",
                    self.stack
                        .last()
                        .and_then(|s| s.env.as_env().globals.attr("__name__"))
                        .unwrap_or_default(),
                );
                attrs.put("_display", display.clone());
                Ok(V::new(Obj::Record {
                    kind: name.into(),
                    attrs,
                }))
            }
            "Template" => {
                no_kw(name, kwargs)?;
                self.template(&V::tuple(args.to_vec()))
            }
            "Interpolation" => {
                let fields = ["value", "expression", "conversion", "format_spec"];
                arity(name, args, 0, 4)?;
                keywords(name, kwargs, &fields)?;
                let attrs = V::dict();
                for (i, key) in fields.iter().enumerate() {
                    if args.len() > i && kwargs.contains_key(*key) {
                        return Err(ty(format!("duplicate argument '{key}'")));
                    }
                    let v = match args.get(i).or_else(|| kwargs.get(*key)) {
                        Some(v) => v.clone(),
                        None if i == 0 => return Err(ty("Interpolation() requires a value")),
                        None if i == 2 => V::NONE,
                        None => V::str(""),
                    };
                    if i == 1 || i == 3 {
                        v.as_str()?;
                    }
                    if i == 2 && !v.is_none() && !matches!(v.as_str()?, "a" | "s" | "r") {
                        return Err(value_error(
                            "Interpolation() argument 'conversion' must be one of 's', 'a' or 'r'",
                        ));
                    }
                    attrs.put(key, v);
                }
                Ok(V::new(Obj::Record {
                    kind: name.into(),
                    attrs,
                }))
            }
            "convert" => {
                no_kw(name, kwargs)?;
                arity(name, args, 2, 2)?;
                if args[1].is_none() {
                    return Ok(args[0].clone());
                }
                let value = &args[0];
                match args[1]
                    .text()
                    .ok_or_else(|| value_error("invalid conversion specifier"))?
                {
                    "r" => self.repr(value).map(V::str),
                    "s" => self.string(value).map(V::str),
                    "a" => self.ascii(value).map(V::str),
                    n => Err(value_error(format!("invalid conversion specifier: {n}"))),
                }
            }
            _ => Err(unsupported(name)),
        }
    }
}
