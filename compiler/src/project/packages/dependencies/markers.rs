use pep508_rs::{ExtraName, MarkerEnvironment, MarkerTree, MarkerTreeKind, MarkerValueString};

fn kernel(key: &MarkerValueString) -> bool {
    matches!(
        key,
        MarkerValueString::PlatformRelease
            | MarkerValueString::PlatformVersion
            | MarkerValueString::PlatformVersionDeprecated
    )
}

// The deployment kernel is not known while cross-compiling. Follow every
// possible branch for its values and accept a result only if all agree.
pub(super) fn applies(
    tree: &MarkerTree,
    env: &MarkerEnvironment,
    extra: Option<&ExtraName>,
) -> Option<bool> {
    use MarkerTreeKind::*;
    let branch = |child: MarkerTree| applies(&child, env, extra);
    match tree.kind() {
        True => Some(true),
        False => Some(false),
        Version(node) => {
            let value = env.get_version(node.key());
            branch(node.edges().find(|(range, _)| range.contains(value))?.1)
        }
        String(node) if kernel(node.key()) => {
            agree(node.children().map(|(_, child)| branch(child)))
        }
        In(node) if kernel(node.key()) => agree(node.children().map(|(_, child)| branch(child))),
        Contains(node) if kernel(node.key()) => {
            agree(node.children().map(|(_, child)| branch(child)))
        }
        String(node) => {
            let value = env.get_string(node.key()).to_owned();
            branch(node.children().find(|(range, _)| range.contains(&value))?.1)
        }
        In(node) => branch(node.edge(node.value().contains(env.get_string(node.key())))),
        Contains(node) => branch(node.edge(env.get_string(node.key()).contains(node.value()))),
        Extra(node) => branch(node.edge(match node.name() {
            pep508_rs::MarkerValueExtra::Extra(name) => extra == Some(name),
            pep508_rs::MarkerValueExtra::Arbitrary(name) => name.is_empty() && extra.is_none(),
        })),
    }
}

fn agree(mut values: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let first = values.next()??;
    values.all(|value| value == Some(first)).then_some(first)
}
