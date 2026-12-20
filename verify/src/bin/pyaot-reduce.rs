//! Minimize an already failing generated batch by removing independent
//! specimens. Only run locally generated, trusted programs.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[derive(Parser)]
struct Opt {
    input: PathBuf,
    #[arg(long)]
    oracle: PathBuf,
    #[arg(long)]
    compiler: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    release: bool,
}
#[derive(Debug, Clone, PartialEq)]
enum Difference {
    Build,
    Status(Option<i32>),
    Output,
}

fn run(dir: &Path, program: &Path, args: &[&str]) -> Result<Output> {
    Ok(Command::new("timeout")
        .current_dir(dir)
        .args(["-k", "2", "8"])
        .arg(program)
        .args(args)
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .env("PYTHONHASHSEED", "0")
        .env("TZ", "UTC")
        .env("LC_ALL", "C.UTF-8")
        .output()?)
}
fn difference(config: &Opt, specimens: &[&str]) -> Result<Option<Difference>> {
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    fs::write(dir.join("probe.py"), specimens.concat())?;
    let reference = run(
        dir,
        &config.oracle,
        &["-B", "-S", "-W", "ignore", "probe.py"],
    )?;
    if !reference.status.success() {
        return Ok(None);
    }
    let mut args = vec!["build", "probe.py", "-o", "probe"];
    if config.release {
        args.push("--release");
    }
    let build = run(dir, &config.compiler, &args)?;
    if !build.status.success() {
        return Ok(Some(Difference::Build));
    }
    let native = run(dir, &dir.join("probe"), &[])?;
    Ok(if !native.status.success() {
        Some(Difference::Status(native.status.code()))
    } else if (reference.stdout, reference.stderr) != (native.stdout, native.stderr) {
        Some(Difference::Output)
    } else {
        None
    })
}

fn main() -> Result<()> {
    let mut opt = Opt::parse();
    opt.oracle = opt.oracle.canonicalize()?;
    opt.compiler = opt.compiler.canonicalize()?;
    ensure!(
        !opt.output.exists() && !opt.output.is_symlink(),
        "output already exists"
    );
    let source = fs::read_to_string(&opt.input)?;
    let starts = source
        .match_indices("# specimen ")
        .map(|(i, _)| i)
        .chain([source.len()])
        .collect::<Vec<_>>();
    let mut parts = starts
        .windows(2)
        .map(|ab| &source[ab[0]..ab[1]])
        .collect::<Vec<_>>();
    ensure!(!parts.is_empty(), "expected a generated batch");
    let original = parts.len();
    let issue = difference(&opt, &parts)?.context("no failure to reduce")?;
    let mut size = parts.len().div_ceil(2);
    loop {
        let mut progress = false;
        let mut i = 0;
        while i < parts.len() && parts.len() > 1 {
            let end = (i + size).min(parts.len());
            let proposed = [&parts[..i], &parts[end..]].concat();
            if !proposed.is_empty() && difference(&opt, &proposed)?.as_ref() == Some(&issue) {
                parts = proposed;
                progress = true;
            } else {
                i = end;
            }
        }
        if size == 1 && !progress {
            break;
        }
        size = size.div_ceil(2);
    }
    ensure!(
        difference(&opt, &parts)?.as_ref() == Some(&issue),
        "unstable failure"
    );
    fs::write(opt.output, parts.concat())?;
    println!(
        "Reduced {original} specimens to {} while preserving {issue:?}",
        parts.len()
    );
    Ok(())
}
