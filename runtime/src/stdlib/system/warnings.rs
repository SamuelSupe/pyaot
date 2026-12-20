//! Select the calling location from native frames without materializing a
//! traceback. Filtering and presentation live in the linked warnings module.
use super::*;

impl Vm {
    pub fn issue_warning(&mut self, args: &[V], kw: &Kw) -> Py {
        if args.len() > 4 {
            return Err(ty("warn() takes at most 4 positional arguments"));
        }
        let [message, category, level, source, prefixes] = named(
            "warn",
            args,
            kw,
            [
                "message",
                "category",
                "stacklevel",
                "source",
                "skip_file_prefixes",
            ],
            1,
        )?;
        let message = message.unwrap();
        let warning = self.classes["Warning"].clone();
        let category = if self.isinstance(message, &warning)? {
            self.type_of(message)?
        } else if let Some(category) = category.filter(|v| !v.is_none()) {
            let Some(name) = category.class_name() else {
                return Err(ty(format!(
                    "category must be a Warning subclass, not '{}'",
                    category.type_name()
                )));
            };
            if !self.issubclass(category, &warning)? {
                return Err(ty(format!(
                    "category must be a Warning subclass, not class '{name}'"
                )));
            }
            category.clone()
        } else {
            self.classes["UserWarning"].clone()
        };
        let mut depth = level
            .map(|v| self.index(v))
            .transpose()?
            .unwrap_or(1)
            .max(1) as usize;
        let mut skip = vec![];
        if let Some(prefixes) = prefixes {
            let Some(Obj::Tuple(items)) = prefixes.storage().obj() else {
                return Err(ty("skip_file_prefixes must be a tuple of strs."));
            };
            for item in items.iter() {
                skip.push(
                    item.text()
                        .ok_or_else(|| ty("skip_file_prefixes must be a tuple of strs."))?,
                );
            }
            if !skip.is_empty() {
                depth = depth.max(2)
            }
        }
        let mut location = None;
        let mut first = true;
        for entry in self.stack.iter().rev() {
            if self.inline_frame(entry) {
                continue;
            }
            let info = &self.program.functions[entry.code as usize];
            let filename = entry
                .fun
                .obj()
                .and_then(|obj| match obj {
                    Obj::Function(f) => f
                        .metadata
                        .attr("__code__")
                        .and_then(|code| code.attrs()?.attr("co_filename")),
                    _ => None,
                })
                .unwrap_or_else(|| V::str(self.base.join(&info.file).to_string_lossy()));
            if !first
                && skip
                    .iter()
                    .any(|prefix| filename.text().is_some_and(|s| s.starts_with(prefix)))
            {
                continue;
            }
            first = false;
            depth -= 1;
            if depth == 0 {
                let line = info.positions[entry.position as usize][0];
                location = Some((
                    entry.env.as_env().globals.clone(),
                    filename,
                    V::int(line.into()),
                ));
                break;
            }
        }
        let (globals, file, line) = match location {
            Some(loc) => loc,
            None => (
                self.import("sys")?.attrs().unwrap(),
                V::str("<sys>"),
                V::int(0),
            ),
        };
        let module = globals
            .attr("__name__")
            .unwrap_or_else(|| V::str("<string>"));
        let registry = globals.attr("__warningregistry__").unwrap_or_else(|| {
            let reg = V::dict();
            globals.put("__warningregistry__", reg.clone());
            reg
        });
        let warnings = self.import("warnings")?;
        let explicit = self.get_attr(&warnings, "warn_explicit")?;
        let args = [
            message.clone(),
            category,
            file,
            line,
            module,
            registry,
            globals,
            source.cloned().unwrap_or_default(),
        ];
        self.call(&explicit, &args, &Kw::new())
    }
}
