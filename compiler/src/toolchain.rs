mod image;

pub fn compiler_path() -> Result<PathBuf> {
    image::path()
}

use crate::{
    artifact::{archive, elf, validate},
    publish::Outputs,
};
use crate::{llvm, lower::Unit, project::sha, write_report};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::time::Instant;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Config {
    pub target: String,
    pub release: bool,
    pub specialize: llvm::Options,
    pub output: PathBuf,
    pub protected: Vec<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub emit_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub jobs: usize,
}
pub fn resolve(target: Option<&str>) -> Result<String> {
    match target.unwrap_or(env::consts::ARCH) {
        "aarch64" | "arm64" | "aarch64-unknown-linux-gnu" => Ok("aarch64-unknown-linux-gnu".into()),
        "x86_64" | "amd64" | "x86_64-unknown-linux-gnu" => Ok("x86_64-unknown-linux-gnu".into()),
        t => bail!("unsupported Linux target '{t}'"),
    }
}
pub(crate) fn tool(name: &str) -> PathBuf {
    match env::var_os("PYAOT_LLVM_BIN") {
        Some(path) => PathBuf::from(path).join(name),
        None => PathBuf::from(name),
    }
}
pub(crate) fn execute(cmd: &mut Command) -> Result<String> {
    let out = cmd.output().with_context(|| {
        format!(
            "[E502] cannot execute {}",
            cmd.get_program().to_string_lossy()
        )
    })?;
    ensure!(
        out.status.success(),
        "[E502] {cmd:?} failed ({})\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
fn manifest_name(p: &Path) -> PathBuf {
    let mut name = p.as_os_str().to_os_string();
    name.push(".build.json");
    name.into()
}
fn linker() -> Option<PathBuf> {
    if let Some(p) = env::var_os("PYAOT_LLD") {
        return Some(p.into());
    }
    if let Some(path) = env::var_os("PYAOT_LLVM_BIN") {
        let p = PathBuf::from(path).join("ld.lld");
        if p.is_file() {
            return Some(p);
        }
    }
    let envpath = env::var_os("PATH").unwrap_or_default();
    if let Some(p) = env::split_paths(&envpath)
        .map(|d| d.join("ld.lld"))
        .find(|p| p.is_file())
    {
        return Some(p);
    }
    // When a cross-built compiler runs under an explicit loader, rustc
    // and clang still belong to the build host. Select the host's LLD.
    let rust = execute(Command::new("rustc").args(["--print", "sysroot", "--print", "host-tuple"]))
        .ok()?;
    let mut lines = rust.lines();
    let p = Path::new(lines.next()?)
        .join("lib/rustlib")
        .join(lines.next()?)
        .join("bin/gcc-ld/ld.lld");
    p.is_file().then_some(p)
}
impl Config {
    fn library(&self, bin: &Path) -> Result<PathBuf> {
        if let Some(p) = &self.runtime {
            return Ok(p.canonicalize()?);
        }
        let parent = bin.parent().context("missing binary parent")?;
        let lib = "libpyaot_runtime.a";
        let mut dirs = vec![];
        if let Some(base) = env::var_os("PYAOT_LIB") {
            dirs.push(PathBuf::from(base).join(&self.target));
        }
        dirs.push(parent.join("../lib").join(&self.target));
        dirs.push(parent.join("lib").join(&self.target));
        if self.target == resolve(None)? {
            dirs.push(parent.to_owned());
        }
        let profile = parent.file_name().context("missing profile")?;
        dirs.push(parent.join("..").join(&self.target).join(profile));
        for dir in dirs {
            let f = dir.join(lib);
            if f.is_file() {
                return Ok(f.canonicalize()?);
            }
        }
        bail!(
            "runtime for {} not found. Build the full workspace or pass --runtime PATH",
            self.target
        )
    }
    pub fn build(&self, unit: Unit, mut report: Value) -> Result<()> {
        let start = Instant::now();
        let image = compiler_path()?;
        let compiler = image::open(&image)?;
        let runtime = self
            .library(&image)
            .context("[E503] missing target runtime")?;
        let mut protected = self.protected.clone();
        protected.push(runtime.clone());
        report["runtime_sha256"] =
            json!(archive(&runtime, &self.target).context("[E503] invalid runtime archive")?);
        report["timings_us"]["runtime"] = json!(start.elapsed().as_micros());
        let parent = self
            .output
            .parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let tmp = tempfile::Builder::new()
            .prefix(".pyaot-")
            .tempdir_in(parent.canonicalize()?)?;
        let dir = tmp.path();
        let ll = dir.join("app.ll");
        let bc = dir.join("opt.bc");
        let obj = dir.join("app.o");
        let bin = dir.join("executable");
        let map = dir.join("link.map");
        let stage = Instant::now();
        let output = llvm::emit(
            &unit.program,
            &unit.functions,
            &self.target,
            self.specialize,
            self.cache_dir.is_some(),
        )?;
        let split = self.cache_dir.is_some() || output.needs_batches();
        if !split || self.emit_dir.is_some() {
            fs::write(&ll, &output.ir)?;
        }
        report["timings_us"]["llvm_ir"] = json!(stage.elapsed().as_micros());
        let stage = Instant::now();
        let mut versions = vec![];
        for t in ["opt", "llc", "clang"] {
            let v = execute(Command::new(tool(t)).arg("--version"))?;
            versions.push(v.lines().next().unwrap_or_default().trim().to_owned());
        }
        report["timings_us"]["versions"] = json!(stage.elapsed().as_micros());
        let stage = Instant::now();
        let pipeline = if self.release {
            "-passes=verify,default<O2>,verify"
        } else {
            "-passes=verify"
        };
        let backend = crate::cache::Backend {
            target: &self.target,
            release: self.release,
            pipeline,
        };
        let (objects, mut evidence) = if split {
            let units = output.partitions(&unit.program, &self.target)?;
            let compiled = backend
                .build(dir, self.cache_dir.as_deref(), self.jobs, &units, &versions)
                .context("[E504] parallel code generation")?;
            report[if self.cache_dir.is_some() {
                "cache"
            } else {
                "batches"
            }] = compiled.report;
            (compiled.objects, compiled.evidence)
        } else {
            backend.generate(&ll, &bc, &obj)?;
            (
                vec![obj.clone()],
                vec!["opt.bc".to_owned(), "app.o".to_owned()],
            )
        };
        report["timings_us"]["opt_and_codegen"] = json!(stage.elapsed().as_micros());
        let stage = Instant::now();
        let mut link = Command::new(tool("clang"));
        link.arg(format!("--target={}", self.target))
            .arg("--gcc-toolchain=/usr");
        if let Some(p) = linker() {
            link.arg(format!("--ld-path={}", p.display()));
        }
        link.args(&objects)
            .arg(&runtime)
            .args([
                "-Wl,--gc-sections",
                "-Wl,-z,noexecstack",
                "-pie",
                "-lgcc_s",
                "-lutil",
                "-lrt",
                "-lpthread",
                "-lm",
                "-ldl",
                "-lc",
            ])
            .arg("-Xlinker")
            .arg("-Map")
            .arg("-Xlinker")
            .arg(&map)
            .arg("-o")
            .arg(&bin);
        execute(&mut link)?;
        report["timings_us"]["link"] = json!(stage.elapsed().as_micros());
        let stage = Instant::now();
        let info = elf(&bin)?;
        validate(&info)?;
        ensure!(
            resolve(info["arch"].as_str())? == self.target,
            "ELF architecture mismatch"
        );
        report["status"] = json!("built");
        report["target"] = json!(self.target);
        report["release"] = json!(self.release);
        report["integer_guards"] = json!(output.guards);
        report["tools"] = json!(versions);
        report["artifact"] = info;
        let mut executable = vec![];
        std::io::Read::read_to_end(&mut &compiler, &mut executable)?;
        report["compiler_sha256"] = json!(sha(&executable));
        report["native_metadata_sha256"] = report["artifact"]["metadata"]["sha256"].clone();
        report["specialize"] = json!(self.specialize);
        report["optimizations"] = json!(output.decisions);
        report["llvm_passes"] = json!(pipeline);
        report["llvm_ir_sha256"] = json!(sha(output.ir.as_bytes()));
        if objects.len() == 1 {
            report["object_sha256"] = json!(sha(&fs::read(&obj)?));
        }
        report["link_input_count"] = json!(objects.len());
        report["link_map_sha256"] = json!(sha(&fs::read(&map)?));
        let mut outputs = Outputs::default();
        if let Some(out) = &self.emit_dir {
            fs::write(dir.join("app.mir"), format!("{:#?}", unit.functions))?;
            fs::write(dir.join("link.txt"), format!("{link:?}\n"))?;
            fs::write(
                dir.join("runtime-members.txt"),
                execute(Command::new("ar").arg("t").arg(&runtime))?,
            )?;
            evidence.extend(
                [
                    "app.ll",
                    "link.map",
                    "app.mir",
                    "link.txt",
                    "runtime-members.txt",
                ]
                .map(str::to_owned),
            );
            for item in evidence {
                let path = dir.join(&item);
                report["evidence"][&item] = json!(sha(&fs::read(&path)?));
                outputs.add(&path, &out.join(&item), &protected)?;
            }
        }
        report["timings_us"]["audit"] = json!(stage.elapsed().as_micros());
        let manifest = dir.join("build.json");
        write_report(&manifest, &report)?;
        outputs.add(&manifest, &manifest_name(&self.output), &protected)?;
        outputs.add(&bin, &self.output, &protected)?;
        outputs.commit()?;
        println!(
            "{} ({}, {} bytes, {} integer guards)",
            self.output.display(),
            self.target,
            report["artifact"]["bytes"],
            output.guards
        );
        Ok(())
    }
}
pub fn inspect(path: &Path, manifest: Option<&Path>, evidence: Option<&Path>) -> Result<()> {
    let info = elf(path)?;
    let default_name = manifest_name(path);
    let m = manifest.unwrap_or(&default_name);
    let mut result = json!({"elf":info,"verification":"ELF only. Static inputs and runtime behavior require separate audit."});
    if m.exists() || manifest.is_some() || evidence.is_some() {
        let manifest: Value = serde_json::from_slice(&fs::read(m)?)?;
        ensure!(
            manifest["artifact"]["sha256"] == info["sha256"],
            "binary and manifest digest mismatch"
        );
        ensure!(
            manifest["artifact"]["arch"] == info["arch"],
            "binary and manifest architecture mismatch"
        );
        ensure!(
            manifest["artifact"] == info,
            "ELF properties and manifest mismatch"
        );
        ensure!(
            manifest["status"] == "built"
                && manifest["target"] == resolve(info["arch"].as_str())?
                && manifest["abi"] == info["metadata"]["abi"],
            "build target or ABI mismatch"
        );
        if let Some(root) = evidence {
            let records = manifest["evidence"]
                .as_object()
                .context("[E505] no evidence recorded in manifest")?;
            ensure!(!records.is_empty(), "[E505] no evidence in manifest");
            for (name, hash) in records {
                let item = Path::new(name);
                ensure!(
                    item.file_name().is_some_and(|n| n == item.as_os_str()),
                    "[E505] invalid evidence path"
                );
                let path = root.join(item);
                ensure!(
                    path.is_file() && !path.is_symlink(),
                    "[E505] missing or invalid evidence file {name}"
                );
                ensure!(
                    sha(&fs::read(path)?) == hash.as_str().unwrap_or_default(),
                    "[E505] digest mismatch for evidence {name}"
                );
            }
            for (file, field) in [
                ("app.ll", "llvm_ir_sha256"),
                ("link.map", "link_map_sha256"),
            ] {
                ensure!(
                    records.get(file) == Some(&manifest[field]),
                    "[E505] inconsistent evidence digest for {file}"
                );
            }
            if let Some(units) = manifest["cache"]["units"]
                .as_array()
                .or_else(|| manifest["batches"]["units"].as_array())
            {
                for unit in units {
                    let name = unit["object"]
                        .as_str()
                        .context("[E505] missing unit object name")?;
                    ensure!(
                        records.get(name) == Some(&unit["object_sha256"]),
                        "[E505] inconsistent object digest: {name}"
                    );
                }
            } else {
                ensure!(
                    records.get("app.o") == Some(&manifest["object_sha256"]),
                    "[E505] inconsistent object digest"
                );
            }
            result["evidence_files_verified"] = json!(records.len());
        }
        result["build"] = manifest;
        result["verification"] = json!(
            "ELF and manifest digest match. Audit link inputs and runtime behavior independently."
        );
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    validate(&info)?;
    Ok(())
}
