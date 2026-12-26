//! Test the actual linker and target development files without a user project.
use crate::{SourceOptions, compile, diagnostics, llvm, toolchain};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

pub fn check(target: Option<&str>, runtime: Option<PathBuf>, execute: bool) -> Result<()> {
    let mut status = json!({
        "format":1, "compiler":env!("CARGO_PKG_VERSION"),
        "host":std::env::consts::ARCH, "target":target.unwrap_or(std::env::consts::ARCH),
        "run_requested":execute, "executed":false, "stage":"target"
    });
    let result = probe(&mut status, target, runtime, execute);
    match &result {
        Ok(()) => status["status"] = json!("ready"),
        Err(error) => {
            let failure = diagnostics::failed(error);
            status["status"] = json!("failed");
            status["diagnostics"] = failure["diagnostics"].clone();
        }
    }
    println!("{}", serde_json::to_string_pretty(&status)?);
    result
}

fn probe(
    status: &mut Value,
    requested: Option<&str>,
    runtime: Option<PathBuf>,
    execute: bool,
) -> Result<()> {
    let target = toolchain::resolve(requested)?;
    status["target"] = json!(target);
    status["stage"] = json!("source");
    let dir = tempfile::Builder::new().prefix("pyaot-doctor-").tempdir()?;
    let input = dir.path().join("probe.py");
    fs::write(&input, "import sys\nprint(int(sys.argv[1]) + 1)\n")?;
    let source = SourceOptions {
        input: Some(input),
        ..Default::default()
    };
    let (unit, report, protected) = compile(&source, &target)?;
    let config = toolchain::Config {
        target,
        runtime,
        protected,
        output: dir.path().join("probe"),
        release: true,
        specialize: llvm::Options {
            slots: true,
            integer: true,
            scalar: true,
            range: true,
        },
        emit_dir: None,
        cache_dir: None,
        jobs: 1,
    };
    status["stage"] = json!("build");
    let mut manifest = config.build(unit, report)?;
    for field in [
        "abi",
        "compiler_sha256",
        "runtime_sha256",
        "tools",
        "artifact",
    ] {
        status[field] = manifest[field].take();
    }
    if execute {
        status["stage"] = json!("run");
        let child = Command::new(&config.output)
            .current_dir(dir.path())
            .env_clear()
            .env("PATH", "/nonexistent")
            .arg("9223372036854775807")
            .output()
            .context(
                "[E505] cannot start the probe. Check target loader and TMPDIR execute permissions",
            )?;
        status["executed"] = json!(true);
        ensure!(
            child.status.success()
                && child.stdout == b"9223372036854775808\n"
                && child.stderr.is_empty(),
            "[E505] unexpected target probe result ({})\n{}",
            child.status,
            String::from_utf8_lossy(&child.stderr)
        );
    }
    Ok(())
}
