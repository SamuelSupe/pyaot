//! Native data only. The first block indexes modules, names and resources.
//! Length-prefixed records let the loader borrow function descriptions and
//! literals from the ELF until first use. The inspector decodes every row.
use super::{Code, Literal, Program, Scope, SourceConstant};
use serde::{Serialize, de::DeserializeOwned};

const MAGIC: &[u8; 8] = b"PYAOTM02";
pub type IndexedProgram<'a> = Program<Vec<&'a [u8]>, Vec<&'a [u8]>, &'a str>;

#[derive(Clone, Copy)]
pub struct TableBounds {
    names: usize,
    functions: usize,
    literals: usize,
}

pub trait MetadataRecord: DeserializeOwned {
    fn valid(&self, index: usize, limits: TableBounds) -> bool;
    fn read(row: &[u8], index: usize, limits: TableBounds) -> Result<Self, &'static str> {
        let (item, tail) = postcard::take_from_bytes::<Self>(row).map_err(|_| "invalid record")?;
        if !tail.is_empty() || !item.valid(index, limits) {
            return Err("invalid record references");
        }
        Ok(item)
    }
}

impl MetadataRecord for Code {
    fn valid(&self, index: usize, limits: TableBounds) -> bool {
        !self.positions.is_empty()
            && self.signature.pos_only <= self.signature.positional.len()
            && self.edges.iter().all(|&[from, kind, to]| {
                (1..=5).contains(&kind)
                    && (from as usize) < self.positions.len()
                    && (to as usize) < self.positions.len()
            })
            && self
                .names
                .iter()
                .chain(&self.global_reads)
                .chain(&self.attr_reads)
                .chain(&self.local_order)
                .all(|&i| (i as usize) < limits.names)
            && self.constants.iter().all(|item| match *item {
                SourceConstant::Literal(i) => (i as usize) < limits.literals,
                SourceConstant::Child(i) => i as usize > index && (i as usize) < limits.functions,
            })
    }
}
impl MetadataRecord for Literal {
    fn valid(&self, index: usize, _: TableBounds) -> bool {
        match self {
            Literal::Tuple(indices) => indices.iter().all(|&i| (i as usize) < index),
            Literal::Int(value) => {
                let digits = value.strip_prefix('-').unwrap_or(value);
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            }
            _ => true,
        }
    }
}

fn append<T: Serialize>(mut output: Vec<u8>, rows: &[T]) -> Result<Vec<u8>, &'static str> {
    let count = u32::try_from(rows.len()).map_err(|_| "too many records")?;
    output.extend_from_slice(&count.to_le_bytes());
    for row in rows {
        let start = output.len();
        output.extend_from_slice(&[0; 4]);
        output = postcard::to_extend(row, output).map_err(|_| "metadata encoding failed")?;
        let size = u32::try_from(output.len() - start - 4).map_err(|_| "record exceeds 4 GiB")?;
        output[start..start + 4].copy_from_slice(&size.to_le_bytes());
    }
    Ok(output)
}
fn number(input: &mut &[u8]) -> Result<usize, &'static str> {
    let (bytes, tail) = input
        .split_first_chunk::<4>()
        .ok_or("truncated directory")?;
    *input = tail;
    Ok(u32::from_le_bytes(*bytes) as usize)
}
fn rows<'a>(input: &mut &'a [u8]) -> Result<Vec<&'a [u8]>, &'static str> {
    let count = number(input)?;
    if count > input.len() / 5 {
        return Err("invalid record count");
    }
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        let size = number(input)?;
        if size == 0 {
            return Err("empty metadata record");
        }
        let (row, tail) = input.split_at_checked(size).ok_or("truncated record")?;
        result.push(row);
        *input = tail;
    }
    Ok(result)
}

impl IndexedProgram<'_> {
    pub fn bounds(&self) -> TableBounds {
        TableBounds {
            names: self.names.len(),
            functions: self.functions.len(),
            literals: self.literals.len(),
        }
    }
}

impl Program {
    pub fn encode_metadata(&self) -> Result<Vec<u8>, &'static str> {
        if !self.valid_metadata() {
            return Err("invalid input for native metadata");
        }
        let header = (
            self.abi,
            &self.modules,
            &self.entry_module,
            &self.names,
            &self.resources,
        );
        let bytes =
            postcard::to_extend(&header, MAGIC.to_vec()).map_err(|_| "invalid metadata header")?;
        append(append(bytes, &self.functions)?, &self.literals)
    }

    pub fn index_metadata(bytes: &[u8]) -> Result<IndexedProgram<'_>, &'static str> {
        let input = bytes.strip_prefix(MAGIC).ok_or("unknown metadata format")?;
        let ((abi, modules, entry_module, names, resources), mut tail) =
            postcard::take_from_bytes(input).map_err(|_| "invalid metadata header")?;
        let functions = rows(&mut tail)?;
        let literals = rows(&mut tail)?;
        if !tail.is_empty() {
            return Err("unexpected trailing data");
        }
        let program = Program {
            abi,
            modules,
            entry_module,
            names,
            resources,
            functions,
            literals,
        };
        if program.modules.is_empty()
            || program
                .modules
                .iter()
                .any(|m| m.entry as usize >= program.functions.len())
        {
            return Err("invalid module entry");
        }
        Ok(program)
    }

    pub fn decode_metadata(bytes: &[u8]) -> Result<Self, &'static str> {
        let index = Self::index_metadata(bytes)?;
        let limits = index.bounds();
        let functions = index
            .functions
            .iter()
            .enumerate()
            .map(|(i, row)| Code::read(row, i, limits))
            .collect::<Result<_, _>>()?;
        let literals = index
            .literals
            .iter()
            .enumerate()
            .map(|(i, row)| Literal::read(row, i, limits))
            .collect::<Result<_, _>>()?;
        Ok(Program {
            abi: index.abi,
            functions,
            literals,
            entry_module: index.entry_module,
            names: index.names.into_iter().map(str::to_owned).collect(),
            modules: index.modules,
            resources: index.resources,
        })
    }

    pub fn valid_metadata(&self) -> bool {
        let limits = TableBounds {
            names: self.names.len(),
            functions: self.functions.len(),
            literals: self.literals.len(),
        };
        !self.modules.is_empty()
            && self.modules.iter().all(|module| {
                self.functions
                    .get(module.entry as usize)
                    .is_some_and(|code| code.scope == Scope::Module && code.module == module.name)
            })
            && self
                .functions
                .iter()
                .enumerate()
                .all(|(i, code)| code.valid(i, limits))
            && self
                .literals
                .iter()
                .enumerate()
                .all(|(i, lit)| lit.valid(i, limits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Literal, Module, SourceConstant, VERSION};

    #[test]
    fn nested_metadata_and_untrusted_lengths() {
        let mut program: Program = Program {
            abi: VERSION,
            ..Program::default()
        };
        program.modules.push(Module {
            name: "lib".into(),
            entry: 0,
            package: false,
            namespace: false,
        });
        program.functions.push(Code {
            module: "lib".into(),
            positions: vec![[1, 1, 0, 9]],
            constants: vec![SourceConstant::Literal(1)],
            edges: vec![[0, 5, 0]],
            ..Code::default()
        });
        program.literals = vec![Literal::Text("汉字\0".into()), Literal::Tuple(vec![0])];
        program.resources.insert("raw".into(), vec![0, 128, 255]);
        let mut bytes = program.encode_metadata().unwrap();
        let mut result = Program::decode_metadata(&bytes).unwrap();
        assert!(result.valid_metadata());
        assert_eq!(result.literals, program.literals);
        assert_eq!(result.resources, program.resources);
        assert_eq!(
            result.functions[0].positions,
            program.functions[0].positions
        );
        result.functions[0].edges[0][2] = 1;
        assert!(!result.valid_metadata());
        result.functions[0].edges.clear();
        result.modules[0].entry = u32::MAX;
        assert!(!result.valid_metadata());
        for cut in 0..bytes.len() {
            assert!(Program::decode_metadata(&bytes[..cut]).is_err());
        }
        bytes.push(0);
        assert!(Program::decode_metadata(&bytes).is_err());
    }
}
