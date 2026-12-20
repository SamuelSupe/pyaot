//! Expand only the requested dependency groups. They are build inputs, not
//! Provides-Extra fields in the package installed into the application.
use super::*;

#[derive(Serialize)]
pub(super) struct Group {
    pub name: String,
    #[serde(skip)]
    pub requirements: Vec<String>,
}

struct Frame<'a> {
    name: &'a str,
    items: std::slice::Iter<'a, toml::Value>,
}

#[derive(Default)]
struct Budget {
    items: usize,
    bytes: usize,
}

fn group_key(name: &str) -> Result<String> {
    ensure!(
        wheel::valid_name(name),
        "[E214] invalid dependency group name"
    );
    Ok(wheel::normalize(name))
}

pub(super) fn select(table: Option<&toml::Value>, requests: &[String]) -> Result<Vec<Group>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let table = table
        .and_then(toml::Value::as_table)
        .context("[E214] expected a [dependency-groups] table")?;
    let mut names = BTreeMap::new();
    for (name, items) in table {
        let key = group_key(name)?;
        ensure!(
            names.insert(key, (name.as_str(), items)).is_none(),
            "[E214] duplicate normalized dependency group '{name}'"
        );
    }
    let frame = |name: &str| -> Result<Frame<'_>> {
        let &(original, value) = names
            .get(&group_key(name)?)
            .with_context(|| format!("[E214] unknown dependency group '{name}'"))?;
        let items = value
            .as_array()
            .with_context(|| format!("[E214] dependency group '{original}' must be an array"))?;
        Ok(Frame {
            name: original,
            items: items.iter(),
        })
    };
    let mut selected = Vec::new();
    let mut budget = Budget::default();
    for request in requests {
        let first = frame(request)?;
        let mut group = Group {
            name: first.name.to_owned(),
            requirements: vec![],
        };
        let mut active = BTreeSet::from([first.name]);
        let mut stack = vec![first];
        while let Some(top) = stack.last_mut() {
            let Some(item) = top.items.next() else {
                active.remove(top.name);
                stack.pop();
                continue;
            };
            // An acyclic graph can still expand exponentially. Preserve
            // repetitions and their order, with bounded work and memory.
            budget.items += 1;
            ensure!(
                budget.items <= archive::MAX_ENTRIES,
                "[E214] dependency group expansion exceeds {} items",
                archive::MAX_ENTRIES
            );
            if let Some(req) = item.as_str() {
                budget.bytes += req.len();
                ensure!(
                    budget.bytes <= 8 * 1024 * 1024,
                    "[E214] expanded dependencies exceed 8 MiB"
                );
                group.requirements.push(req.to_owned());
                continue;
            }
            let include = item
                .as_table()
                .filter(|t| t.len() == 1)
                .and_then(|t| t.get("include-group"))
                .and_then(toml::Value::as_str)
                .with_context(|| {
                    format!("[E214] invalid item in dependency group '{}'", top.name)
                })?;
            let next = frame(include)?;
            ensure!(
                active.insert(next.name),
                "[E214] dependency group cycle from '{}' to '{}'",
                top.name,
                next.name
            );
            stack.push(next);
        }
        selected.push(group);
    }
    Ok(selected)
}
