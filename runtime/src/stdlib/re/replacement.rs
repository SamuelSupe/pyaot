use super::*;

pub(super) enum Part {
    Literal(String),
    Group(usize),
}

// Let re._parser own syntax diagnostics and its template cache. The Rust
// representation only has literal spans and validated capture indices.
pub(super) fn template(values: &V) -> Py {
    let Some(Obj::List(items)) = values.obj() else {
        return Err(ty("invalid template"));
    };
    let items = items.borrow();
    if items.len() % 2 == 0 {
        return Err(ty("invalid template"));
    }
    for n in items.iter().skip(1).step_by(2) {
        if !n.storage().is_int() {
            return Err(ty("an integer is required"));
        }
        if n.as_i64()? < 0 {
            return Err(ty("invalid template"));
        }
    }
    Ok(V::tuple(items.clone()))
}

pub(super) fn parse(vm: &mut Vm, pattern: &V, template: &V, binary: bool) -> Py<Vec<Part>> {
    let Some(Obj::Pattern(re, _)) = pattern.obj() else {
        return Err(ty("expected compiled pattern"));
    };
    if template.text().is_none() != binary {
        return Err(ty("replacement must have the same type as the string"));
    }
    let text = pattern_text(template)?;
    if !text.contains('\\') {
        return Ok(vec![Part::Literal(text)]);
    }
    let module = vm.import("re")?;
    let compile = vm.get_attr(&module, "_compile_template")?;
    let repl = if binary && !matches!(template.obj(), Some(Obj::Bytes(_))) {
        from_text(&text, true)
    } else {
        template.clone()
    };
    let data = vm.call(&compile, &[pattern.clone(), repl], &Kw::new())?;
    let Some(Obj::Tuple(items)) = data.obj() else {
        return Err(ty("invalid template"));
    };
    let mut parts = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if i % 2 == 0 {
            parts.push(Part::Literal(pattern_text(item)?));
        } else {
            let n = item.as_i64()? as usize;
            if n >= re.captures_len() {
                return Err(index_error("no such group"));
            }
            parts.push(Part::Group(n));
        }
    }
    Ok(parts)
}
pub(super) fn expand(vm: &mut Vm, obj: &V, template: &V) -> Py {
    let attrs = obj.attrs().ok_or_else(|| ty("invalid match object"))?;
    let pattern = attrs.attr("re").ok_or_else(|| ty("invalid match object"))?;
    let binary = attrs.attr("string").is_some_and(|v| v.text().is_none());
    let mut out = String::new();
    for part in parse(vm, &pattern, template, binary)? {
        match part {
            Part::Literal(s) => out.push_str(&s),
            Part::Group(i) => {
                let value = vm.match_group(obj, i)?;
                if !value.is_none() {
                    out.push_str(&pattern_text(&value)?)
                }
            }
        }
    }
    Ok(from_text(&out, binary))
}
