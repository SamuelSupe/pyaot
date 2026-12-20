//! Native named arguments. Normal keywords take the String-only path. A **map
//! may also carry a str subclass whose identity and hooks remain observable.
use super::*;
#[derive(Clone, Default)]
pub(crate) struct Kw {
    values: IndexMap<String, V>,
    originals: Option<Box<IndexMap<String, (Key, V)>>>,
}
impl Kw {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn from_map(map: &Map) -> Py<Self> {
        let mut args = Kw::new();
        for (tag, (key, value)) in map.pairs.borrow().iter() {
            let name = key.text().ok_or_else(|| ty("keywords must be strings"))?;
            if key.is_user() {
                args.originals
                    .get_or_insert_with(Default::default)
                    .insert(name.into(), (tag.clone(), key.clone()));
            }
            args.values.insert(name.into(), value.clone());
        }
        Ok(args)
    }
    pub fn original(&self, name: &str) -> Option<&(Key, V)> {
        self.originals.as_ref()?.get(name)
    }
    pub fn custom(&self) -> bool {
        self.originals.is_some()
    }
    pub fn write(&self, d: &V, name: &str, value: &V) {
        if let Some((tag, key)) = self.original(name) {
            d.map()
                .expect("keyword dictionary")
                .put(tag.clone(), key.clone(), value.clone())
        } else {
            d.put(name, value.clone())
        }
    }
    pub fn extend(&mut self, other: Kw) {
        if let Some(keys) = other.originals {
            self.originals
                .get_or_insert_with(Default::default)
                .extend(*keys)
        }
        self.values.extend(other.values)
    }
}
impl std::ops::Deref for Kw {
    type Target = IndexMap<String, V>;
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
impl std::ops::DerefMut for Kw {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.values
    }
}
impl<'a> IntoIterator for &'a Kw {
    type Item = (&'a String, &'a V);
    type IntoIter = indexmap::map::Iter<'a, String, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}
impl FromIterator<(String, V)> for Kw {
    fn from_iter<I: IntoIterator<Item = (String, V)>>(values: I) -> Self {
        Self {
            values: values.into_iter().collect(),
            originals: None,
        }
    }
}
