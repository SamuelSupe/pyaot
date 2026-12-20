//! Borrow record payloads from read-only ELF storage. Only a linked
//! function that is actually used needs a Rust Code value or Python objects.
use super::*;
use abi::MetadataRecord;
use std::{cell::OnceCell, ops::Index};

pub type Loaded = abi::Program<Table<abi::Code>, Table<abi::Literal>, &'static str>;

pub struct Table<T> {
    data: Vec<&'static [u8]>,
    slots: Vec<OnceCell<Box<T>>>,
    bounds: abi::TableBounds,
}

#[cold]
fn invalid() -> ! {
    eprintln!("pyaot: malformed metadata in native executable");
    std::process::exit(70)
}

impl<T: MetadataRecord> Table<T> {
    fn new(data: Vec<&'static [u8]>, bounds: abi::TableBounds) -> Self {
        let slots = (0..data.len()).map(|_| OnceCell::new()).collect();
        Self {
            data,
            slots,
            bounds,
        }
    }
    pub fn len(&self) -> usize {
        self.data.len()
    }
    #[inline]
    pub fn get(&self, index: usize) -> Option<&T> {
        let slot = self.slots.get(index)?;
        Some(slot.get_or_init(|| {
            Box::new(T::read(self.data[index], index, self.bounds).unwrap_or_else(|_| invalid()))
        }))
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.len()).map(|i| &self[i])
    }
}
impl<T: MetadataRecord> Index<usize> for Table<T> {
    type Output = T;
    #[inline]
    fn index(&self, index: usize) -> &T {
        self.get(index).unwrap_or_else(|| invalid())
    }
}

pub fn load(input: abi::IndexedProgram<'static>) -> Loaded {
    let bounds = input.bounds();
    abi::Program {
        abi: input.abi,
        entry_module: input.entry_module,
        resources: input.resources,
        names: input.names,
        modules: input.modules,
        literals: Table::new(input.literals, bounds),
        functions: Table::new(input.functions, bounds),
    }
}

impl Vm {
    #[inline]
    pub fn constant(&self, index: usize) -> &V {
        self.constants[index]
            .get_or_init(|| allocations::code_metadata(|| self.make_constant(index)))
    }

    fn make_constant(&self, index: usize) -> V {
        match &self.program.literals[index] {
            abi::Literal::Text(s) if s.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()) => {
                self.intern_text(s, None)
            }
            abi::Literal::Text(s) => V::str(s),
            abi::Literal::Int(s) => V::big(s.parse().unwrap_or_else(|_| invalid())),
            abi::Literal::Float(x) => V::float(f64::from_bits(*x)),
            abi::Literal::Complex(x, y) => V::complex(f64::from_bits(*x), f64::from_bits(*y)),
            abi::Literal::Bytes(data) => V::bytes(data.clone()),
            abi::Literal::None => V::NONE,
            abi::Literal::Ellipsis => V::ellipsis(),
            abi::Literal::Boolean(v) => V::bool(*v),
            abi::Literal::Tuple(items) => V::tuple(
                items
                    .iter()
                    .map(|&i| self.constant(i as usize).clone())
                    .collect(),
            ),
        }
    }
}
