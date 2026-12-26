mod artifact;
mod bundled;
mod cache;
mod diagnostics;
mod doctor;
mod llvm;
mod lower;
mod mir;
mod project;
mod publish;
mod scalar;
mod sema;
mod toolchain;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use publish::safe_output;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const LANGUAGE_TARGET: &str = "3.15";

#[derive(Parser)]
#[command(version, about = "Ahead-of-time Python 3 compiler for Linux")]
struct Cli {
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// List bundled sources, native module names and optional source adapters as JSON.
    Modules,
    /// Compile and link a temporary probe. Report tool versions and target compatibility as JSON.
    Doctor {
        #[arg(long)]
        target: Option<String>,
        /// Use this target's libpyaot_runtime.a.
        #[arg(long)]
        runtime: Option<PathBuf>,
        /// Also execute the probe here and verify the output. Requires a runnable target.
        #[arg(long)]
        run: bool,
    },
    /// Resolve, parse, bind and lower the entire import graph without executing it.
    Check {
        #[command(flatten)]
        source: SourceOptions,
        /// Evaluate dependency markers for this Linux target without linking.
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Compile Python source to a native ELF. The program never needs pyaot installed.
    Build {
        #[command(flatten)]
        source: SourceOptions,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Enable checked integer specialization and LLVM optimization.
        #[arg(long)]
        release: bool,
        #[arg(long)]
        target: Option<String>,
        /// Use this target's libpyaot_runtime.a.
        #[arg(long)]
        runtime: Option<PathBuf>,
        /// Retain MIR, LLVM IR, object file and link map for inspection.
        #[arg(long)]
        emit_dir: Option<PathBuf>,
        /// Reuse per-module LLVM bitcode and objects in a trusted local directory.
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        /// Maximum concurrent LLVM workers for large builds and cached modules (1 to 64).
        #[arg(long,value_parser=clap::value_parser!(u16).range(1..=64))]
        jobs: Option<u16>,
        /// Do not specialize operations even in release mode.
        #[arg(long)]
        no_specialize: bool,
        /// Disable per-operation integer guards.
        #[arg(long)]
        no_integer_guards: bool,
        /// Disable local scalar promotion and guarded numeric functions.
        #[arg(long)]
        no_scalar: bool,
        /// Keep range objects and iteration on the general path.
        #[arg(long)]
        no_range: bool,
        /// Keep ordinary reference-counted copies and slot writes.
        #[arg(long)]
        no_slot_opt: bool,
        /// Also print individual optional and platform imports from the bundled library.
        /// Reports always include the full list.
        #[arg(long)]
        show_stdlib_warnings: bool,
    },
    /// Check file format, linkage and digest against a build manifest.
    Inspect {
        binary: PathBuf,
        #[arg(long)]
        manifest: Option<PathBuf>,
        /// Verify all retained files from build --emit-dir against the manifest.
        #[arg(long)]
        evidence_dir: Option<PathBuf>,
    },
}

#[derive(Args, Default)]
struct SourceOptions {
    /// Entry script, or a directory, ZIP or .pyz containing __main__.py.
    #[arg(required_unless_present_any=["module","console_script"],conflicts_with_all=["module","console_script"])]
    input: Option<PathBuf>,
    /// Run a module or a package's __main__ with the build directory on the search path.
    #[arg(short = 'm', long)]
    module: Option<String>,
    /// Compile a console_scripts entry from a wheel or selected distribution.
    #[arg(long, conflicts_with = "module")]
    console_script: Option<String>,
    /// Keep optional paths with eval/exec/compile. Calls still stop with R301.
    #[arg(long)]
    defer_dynamic_code: bool,
    /// Source directory, pure Python wheel, or ZIP. May be repeated in search order.
    #[arg(long)]
    root: Vec<PathBuf>,
    /// Adapt a pinned third-party source module in memory. Repeat for multiple packages.
    #[arg(long = "adapter", value_enum)]
    adapters: Vec<project::Adapter>,
    /// Explicitly require a module, even if it is only imported dynamically.
    #[arg(long)]
    include: Vec<String>,
    #[command(flatten)]
    packages: project::PackageOptions,
    /// Embed a read-only asset, relative to the entry directory (or NAME=PATH).
    #[arg(long = "resource")]
    resources: Vec<String>,
}
fn compile(
    opts: &SourceOptions,
    target: &str,
) -> Result<(lower::Unit, serde_json::Value, Vec<PathBuf>)> {
    let start = std::time::Instant::now();
    let entry = opts.entry()?;
    let project = project::discover(
        &entry,
        &opts.root,
        &opts.include,
        &opts.adapters,
        &opts.packages,
        target,
    )?;
    let discover_us = start.elapsed().as_micros();
    let mut unit =
        lower::Unit::compile(&project.sources, opts.defer_dynamic_code).map_err(|mut e| {
            if let Some(blockers) = e.downcast_mut::<diagnostics::Blockers>() {
                blockers.suggest(&project);
            }
            e
        })?;
    unit.program.entry_module = project.entry_module;
    unit.warnings.extend(project.warnings);
    let assets = project::resources(
        &entry.root,
        &opts.resources,
        project.archives.assets,
        &mut unit.program,
    )?;
    let diagnostics = unit
        .warnings
        .iter()
        .map(|s| diagnostics::located(s))
        .collect::<Vec<_>>();
    let report = json!({"format":1,"compiler":env!("CARGO_PKG_VERSION"),"language_target":LANGUAGE_TARGET,"defer_dynamic_code":opts.defer_dynamic_code,
        "abi":unit.program.abi,"entry_module":unit.program.entry_module,"console_script":project.console_script,"sources":project.inputs,"imports":project.edges,"native_imports":project.native,"warnings":unit.warnings,
        "timings_us":{"discover_and_parse":discover_us,"analyze_and_lower":start.elapsed().as_micros()-discover_us},
        "resources":assets,"archives":project.archives.reports,"distributions":project.distributions,"entry_points":project.entry_points,
        "dependency_check":project.dependency_check, "pyproject":project.pyproject,
        "script_metadata":project.script_metadata,
        "adapters":project.adapters,"diagnostics":diagnostics,"status":"lowered","native_functions":unit.functions.len(),"blocks":unit.functions.iter().map(|x|x.blocks.len()).sum::<usize>()});
    Ok((unit, report, project.protected))
}
fn write_report(path: &Path, value: &serde_json::Value) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)
        .with_context(|| format!("write {}", path.display()))
}
impl SourceOptions {
    fn entry(&self) -> Result<project::Entry> {
        let mut entry = match (&self.input, &self.module, &self.console_script) {
            (Some(file), None, None) => project::Entry::path(file),
            (None, Some(name), None) => project::Entry::module(name),
            (None, None, Some(name)) => project::Entry::console(name),
            _ => anyhow::bail!("[E200] specify a script, -m MODULE or --console-script NAME"),
        }?;
        if self.input.is_none()
            && let Some(root) = self.packages.project_root()?
        {
            // Resolving a project command should not import an unrelated
            // module from the build tool's current working directory.
            entry.root = root;
        }
        Ok(entry)
    }
    fn default_output(&self) -> PathBuf {
        if let Some(path) = &self.input {
            let base = path.with_extension("");
            return if path.is_dir() || base == *path || base.is_dir() {
                let mut filename = path
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("app"))
                    .to_owned();
                filename.push(".bin");
                if path.file_name().is_some() {
                    path.with_file_name(filename)
                } else {
                    PathBuf::from(filename)
                }
            } else {
                base
            };
        }
        let name = self
            .module
            .as_ref()
            .or(self.console_script.as_ref())
            .map_or("app", String::as_str);
        PathBuf::from(format!("{name}.bin"))
    }
    fn protected(&self, report: Option<&Path>) -> Result<Vec<PathBuf>> {
        let executable = std::env::current_exe()?.canonicalize()?;
        let compiler = toolchain::compiler_path()?.canonicalize()?;
        let mut paths = vec![executable];
        if compiler != paths[0] {
            paths.push(compiler);
        }
        for root in self
            .root
            .iter()
            .chain(&self.packages.pyproject)
            .chain(&self.packages.wheelhouse)
        {
            paths.push(publish::path_key(root)?);
        }
        // This also runs before invalid entries can produce a diagnostic.
        // Keep their resource paths and the other search roots protected.
        let dir = if let Some(input) = &self.input {
            let mut root = publish::path_key(input)?;
            paths.push(root.clone());
            if !root.is_dir() {
                root.pop();
            }
            root
        } else {
            self.packages.declared_root().unwrap_or_else(|| ".".into())
        };
        for arg in &self.resources {
            let filename = arg.split_once('=').map_or(arg.as_str(), |(_, path)| path);
            paths.push(publish::path_key(&dir.join(filename))?);
        }
        if let Some(report) = report {
            self.packages.protect_report(report, &dir, &self.root)?;
        }
        Ok(paths)
    }
}
fn modules() -> Result<()> {
    use clap::ValueEnum;
    let mut native = pyaot_abi::MODULES.to_vec();
    native.sort_unstable();
    let adapters: Vec<_> = project::Adapter::value_variants()
        .iter()
        .flat_map(|adapter| {
            adapter.recipes().iter().map(move |r| json!({
            "name":adapter, "module":r.module, "version":r.version, "source_sha256":r.source_sha256
        }))
        })
        .collect();
    let targets = ["aarch64", "x86_64"]
        .into_iter()
        .map(|t| toolchain::resolve(Some(t)))
        .collect::<Result<Vec<_>>>()?;
    let report = json!({
        "format":1, "compiler":env!("CARGO_PKG_VERSION"), "abi":pyaot_abi::VERSION,
        "language_target":LANGUAGE_TARGET, "targets":targets,
        "scope":"Compiler inventory only. Module names do not imply full API compatibility.",
        "native_names":native, "source_modules":bundled::catalogue(), "opt_in_adapters":adapters,
    });
    serde_json::to_writer_pretty(std::io::stdout().lock(), &report)?;
    println!();
    Ok(())
}
fn run() -> Result<()> {
    match Cli::parse().action {
        Action::Modules => modules()?,
        Action::Doctor {
            target,
            runtime,
            run,
        } => doctor::check(target.as_deref(), runtime, run)?,
        Action::Check {
            source,
            target,
            report,
        } => {
            if let Some(p) = &report {
                safe_output(p, &source.protected(Some(p))?)?;
            }
            let r =
                toolchain::resolve(target.as_deref()).and_then(|target| compile(&source, &target));
            let value = match &r {
                Ok((_, x, _)) => x.clone(),
                Err(e) => diagnostics::failed(e),
            };
            if let Some(p) = report {
                if let Ok((_, _, paths)) = &r {
                    safe_output(&p, paths)?;
                }
                publish::atomic_report(&p, &value)?;
            }
            println!("{}", serde_json::to_string_pretty(&value)?);
            r?;
        }
        Action::Build {
            source,
            output,
            release,
            target,
            runtime,
            emit_dir,
            cache_dir,
            jobs,
            no_specialize,
            no_integer_guards,
            no_scalar,
            no_range,
            no_slot_opt,
            show_stdlib_warnings,
        } => {
            let path = output.unwrap_or_else(|| source.default_output());
            source.packages.protect_wheels(&path)?;
            let mut protected = source.protected(None)?;
            safe_output(&path, &protected)?;
            let target = toolchain::resolve(target.as_deref())?;
            let (unit, report, inputs) = compile(&source, &target)?;
            protected.extend(inputs);
            safe_output(&path, &protected)?;
            let mut library_warnings = 0;
            for warning in &unit.warnings {
                if !show_stdlib_warnings
                    && warning.starts_with("<stdlib>/")
                    && !warning.contains("[W301]")
                {
                    library_warnings += 1;
                } else {
                    eprintln!("{warning}");
                }
            }
            if library_warnings != 0 {
                eprintln!(
                    "note: {library_warnings} unresolved or dynamic imports inside the bundled library. See --show-stdlib-warnings or the build manifest for details."
                );
            }
            let enabled = release && !no_specialize;
            let specialize = llvm::Options {
                slots: enabled && !no_slot_opt,
                integer: enabled && !no_integer_guards,
                scalar: enabled && !no_scalar,
                range: enabled && !no_scalar && !no_range,
            };
            let cfg = toolchain::Config {
                target,
                release,
                specialize,
                output: path,
                runtime,
                emit_dir,
                protected,
                cache_dir,
                jobs: usize::from(jobs.unwrap_or(4)),
            };
            let manifest = cfg.build(unit, report)?;
            println!(
                "{} ({}, {} bytes, {} integer guards)",
                cfg.output.display(),
                cfg.target,
                manifest["artifact"]["bytes"],
                manifest["integer_guards"]
            );
        }
        Action::Inspect {
            binary,
            manifest,
            evidence_dir,
        } => toolchain::inspect(&binary, manifest.as_deref(), evidence_dir.as_deref())?,
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pyaot: {e:#}");
            ExitCode::FAILURE
        }
    }
}
