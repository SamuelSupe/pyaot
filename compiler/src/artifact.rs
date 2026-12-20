//! Evidence obtained from the file itself. No system loader or executable
//! contained in a file supplied to "inspect" is ever invoked.
use crate::project::sha;
use anyhow::{Context, Result, bail, ensure};
use object::{
    Object, ObjectSection, ObjectSymbol, elf,
    read::elf::{Dyn, ElfFile64, ProgramHeader},
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn interpreter_symbol(name: &str) -> bool {
    let n = name.trim_start_matches('_');
    n.starts_with("Py_")
        || n.starts_with("PyPy")
        || n.starts_with("pypy_")
        || (n.starts_with("Py")
            && n.as_bytes().get(2).is_some_and(u8::is_ascii_uppercase)
            && n.contains('_'))
        || n.contains("rustpython_vm")
}

pub fn elf(path: &Path) -> Result<Value> {
    let data = fs::read(path).with_context(|| format!("read ELF {}", path.display()))?;
    let obj = ElfFile64::<object::Endianness>::parse(&*data).context("expected a 64-bit ELF")?;
    ensure!(obj.is_little_endian(), "unsupported ELF byte order");
    ensure!(
        matches!(
            obj.kind(),
            object::ObjectKind::Dynamic | object::ObjectKind::Executable
        ) && obj.entry() != 0,
        "expected an executable ELF"
    );
    let (arch, expected) = match obj.architecture() {
        object::Architecture::Aarch64 => ("aarch64", "/lib/ld-linux-aarch64.so.1"),
        object::Architecture::X86_64 => ("x86_64", "/lib64/ld-linux-x86-64.so.2"),
        x => bail!("unsupported ELF architecture {x:?}"),
    };
    let mut interpreter = None;
    let mut wx = false;
    let mut stack_exec = None;
    let mut loads = vec![];
    let mut problems = vec![];
    let endian = obj.endian();
    let mut dynamic_segment = false;
    for seg in obj.elf_program_headers() {
        let flags = seg.p_flags(endian);
        match seg.p_type(endian) {
            elf::PT_INTERP => {
                ensure!(interpreter.is_none(), "duplicate PT_INTERP");
                let name = seg
                    .interpreter(endian, &*data)?
                    .context("invalid PT_INTERP")?;
                interpreter = Some(std::str::from_utf8(name)?);
            }
            elf::PT_LOAD if flags & elf::PF_X != 0 => {
                wx |= flags & elf::PF_W != 0;
                loads.push(json!({"address":seg.p_vaddr(endian),"file_bytes":seg.p_filesz(endian),"flags":flags}));
            }
            elf::PT_GNU_STACK => stack_exec = Some(flags & elf::PF_X != 0),
            elf::PT_DYNAMIC => dynamic_segment = true,
            _ => {}
        }
    }
    let mut needed = vec![];
    let mut search = vec![];
    let sections = obj.elf_section_table();
    if let Some((entries, idx)) = sections.dynamic(endian, &*data)? {
        let strings = sections.strings(endian, &*data, idx)?;
        for item in entries {
            let Some(tag) = item.tag32(endian) else {
                continue;
            };
            if tag == elf::DT_NULL {
                break;
            }
            if matches!(
                tag,
                elf::DT_NEEDED
                    | elf::DT_RPATH
                    | elf::DT_RUNPATH
                    | elf::DT_FILTER
                    | elf::DT_AUXILIARY
            ) {
                let val = std::str::from_utf8(item.string(endian, strings)?)?;
                if tag == elf::DT_NEEDED {
                    needed.push(val)
                } else {
                    search.push(val)
                }
            }
        }
    } else if dynamic_segment {
        problems.push("dynamic section unavailable");
    }
    if interpreter != Some(expected) {
        problems.push("unexpected or missing ELF interpreter");
    }
    if loads.is_empty() {
        problems.push("missing executable segment");
    }
    if wx || stack_exec != Some(false) {
        problems.push("unexpected executable memory permissions");
    }
    if !search.is_empty() {
        problems.push("runtime search or filter directive");
    }
    if needed.iter().any(|n| {
        !matches!(
            *n,
            "libc.so.6"
                | "libm.so.6"
                | "libgcc_s.so.1"
                | "libpthread.so.0"
                | "libdl.so.2"
                | "librt.so.1"
                | "libutil.so.1"
        ) && !expected.ends_with(&format!("/{n}"))
    }) {
        problems.push("library outside the system allowlist");
    }
    let mut suspect = obj
        .symbols()
        .chain(obj.dynamic_symbols())
        .filter_map(|sym| sym.name().ok())
        .filter(|n| interpreter_symbol(n))
        .take(100)
        .collect::<Vec<_>>();
    suspect.sort_unstable();
    suspect.dedup();
    let forbidden = needed
        .iter()
        .chain(&search)
        .any(|s| s.to_ascii_lowercase().contains("python"))
        || !suspect.is_empty();
    if forbidden {
        problems.push("Python linkage detected");
    }
    let metadata = if let Some(section) = obj.section_by_name(".pyaot.meta") {
        let bytes = section.data()?;
        let program = pyaot_abi::Program::decode_metadata(bytes)
            .map_err(|e| anyhow::anyhow!("corrupt pyaot metadata: {e}"))?;
        if program.abi != pyaot_abi::VERSION {
            problems.push("runtime ABI mismatch");
        }
        if !program.valid_metadata() {
            problems.push("invalid metadata references");
        }
        json!({"encoding":"indexed-postcard-v2","bytes":bytes.len(),"constants":program.literals.len(),"sha256":sha(bytes),"abi":program.abi,"functions":program.functions.len(),
            "modules":program.modules.iter().map(|m|&m.name).collect::<Vec<_>>()})
    } else {
        problems.push("pyaot metadata absent");
        Value::Null
    };
    Ok(
        json!({"sha256":sha(&data),"bytes":data.len(),"arch":arch,"needed":needed,"interpreter":interpreter,
        "runtime_paths":search,"executable_segments":loads,"executable_stack":stack_exec,"python_symbols":suspect,
        "python_link_detected":forbidden,"metadata":metadata,"problems":problems}),
    )
}

pub fn validate(info: &Value) -> Result<()> {
    ensure!(
        info["python_link_detected"] == false,
        "Python linkage detected"
    );
    ensure!(
        info["problems"].as_array().is_some_and(Vec::is_empty),
        "ELF policy violation: {}",
        info["problems"]
    );
    Ok(())
}

pub fn archive(path: &Path, target: &str) -> Result<String> {
    let bytes = fs::read(path)?;
    let archive = object::read::archive::ArchiveFile::parse(&*bytes)?;
    let mut found = false;
    for symbol in archive.symbols()?.context("archive symbol index missing")? {
        let symbol = symbol?;
        if symbol.name() == pyaot_abi::START.as_bytes() {
            let member = archive.member(symbol.offset())?;
            let object = object::File::parse(member.data(&*bytes)?)?;
            let arch = match object.architecture() {
                object::Architecture::Aarch64 => "aarch64",
                object::Architecture::X86_64 => "x86_64",
                other => bail!("unsupported runtime target {other:?}"),
            };
            ensure!(
                crate::toolchain::resolve(Some(arch))? == target,
                "runtime is for {arch}, expected {target}"
            );
            found = true;
            break;
        }
    }
    ensure!(found, "missing runtime ABI symbol {}", pyaot_abi::START);
    Ok(sha(&bytes))
}

#[cfg(test)]
mod tests {
    #[test]
    fn namespaces() {
        for symbol in [
            "Py_Initialize",
            "_PyEval_EvalFrameDefault",
            "PyObject_GetAttr",
            "__PyLong_FromLong",
            "pypy_main",
        ] {
            assert!(super::interpreter_symbol(symbol));
        }
        for symbol in [pyaot_abi::START, "Pyrite", "Display", "libpython_helper"] {
            assert!(!super::interpreter_symbol(symbol));
        }
    }
}
