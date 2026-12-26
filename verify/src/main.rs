//! Standalone process comparator. The reference generator and the compiler are
//! mutually exclusive execution modes. Neither is a runtime dependency.
use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    os::unix::process::CommandExt,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

#[derive(Debug, Parser)]
struct Options {
    #[arg(long)]
    suite: PathBuf,
    #[arg(long)]
    output: PathBuf,
    /// Independent reference-only invocation. Does not build or start native programs.
    #[arg(long,conflicts_with_all=["compiler","reference","loader"])]
    oracle: Option<PathBuf>,
    #[arg(long, requires = "reference", required_unless_present = "oracle")]
    compiler: Option<PathBuf>,
    #[arg(long, required_unless_present = "oracle")]
    reference: Option<PathBuf>,
    #[arg(long,default_value=std::env::consts::ARCH)]
    target: String,
    #[arg(long,value_enum,default_value_t=Mode::Generic)]
    mode: Mode,
    #[arg(long, requires = "libdir")]
    loader: Option<PathBuf>,
    #[arg(long)]
    libdir: Option<PathBuf>,
    /// Store native programs and manifests for isolated replay.
    #[arg(long)]
    keep: Option<PathBuf>,
    /// Reuse relocatable AOT objects in a private local cache.
    #[arg(long, requires = "compiler")]
    cache_dir: Option<PathBuf>,
    #[arg(long, requires = "cache_dir")]
    compiler_jobs: Option<usize>,
    #[arg(long, default_value_t = 4)]
    jobs: usize,
    #[arg(long, default_value_t = 45)]
    timeout: u64,
    #[arg(long, default_value_t = 300)]
    build_timeout: u64,
    /// Permit declared, verified Unsupported diagnostics without counting them as passes.
    #[arg(long, requires = "compiler")]
    accept_declared_limits: bool,
    /// Comma-separated case IDs for local diagnosis. Always recorded in reports.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
}
#[derive(Debug, Copy, Clone, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    Generic,
    Optimized,
    NoSpecialize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    base: PathBuf,
    cases: Vec<Case>,
}
#[derive(Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Case {
    id: String,
    input: PathBuf,
    roots: Vec<PathBuf>,
    include: Vec<String>,
    resources: Vec<PathBuf>,
    runs: Vec<Run>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    text_fixtures: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    adapters: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    distributions: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    entry_points: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    collect_data: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    defer_dynamic_code: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    restriction: Option<Restriction>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Restriction {
    code: String,
    target: String,
}
#[derive(Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Run {
    args: Vec<String>,
    stdin: String,
    files: BTreeMap<PathBuf, String>,
    status: i32,
}
fn is_false(flag: &bool) -> bool {
    !*flag
}
fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn text(v: Vec<u8>) -> Value {
    match String::from_utf8(v) {
        Ok(s) => json!(s),
        Err(e) => json!({"bytes":e.into_bytes()}),
    }
}
fn safe_rel(p: &Path) -> Result<()> {
    ensure!(
        p.components().all(|x| matches!(x, Component::Normal(_))),
        "expected a relative path: {}",
        p.display()
    );
    Ok(())
}
fn contents(base: &Path, path: &Path, results: &mut BTreeMap<String, Value>) -> Result<()> {
    for f in fs::read_dir(path)? {
        let p = f?.path();
        let name = p.strip_prefix(base)?.to_string_lossy().into_owned();
        if p.is_symlink() {
            results.insert(name, json!({"link":fs::read_link(&p)?}));
        } else if p.is_dir() {
            results.insert(format!("{name}/"), Value::Null);
            contents(base, &p, results)?;
        } else {
            results.insert(name, text(fs::read(p)?));
        }
    }
    Ok(())
}
fn execute(
    opt: &Options,
    source: &Path,
    exe: &Path,
    roots: &[PathBuf],
    input: &Run,
) -> Result<Value> {
    let wd = tempfile::tempdir()?;
    for (path, data) in &input.files {
        safe_rel(path)?;
        let path = wd.path().join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
    }
    let mut cmd = Command::new("timeout");
    cmd.args(["--kill-after=2", &opt.timeout.to_string()]);
    if let Some(python) = &opt.oracle {
        cmd.arg(python).args(["-B", "-S"]).arg(source);
        if !roots.is_empty() {
            cmd.env("PYTHONPATH", std::env::join_paths(roots)?);
        }
    } else {
        if let Some(loader) = &opt.loader {
            cmd.arg(loader)
                .arg("--library-path")
                .arg(opt.libdir.as_ref().unwrap());
        }
        cmd.arg(exe);
    }
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(input.stdin.as_bytes())?;
    std::io::Seek::rewind(&mut stdin)?;
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    cmd.current_dir(wd.path())
        .args(&input.args)
        .envs([
            ("LC_ALL", "C.UTF-8"),
            ("TZ", "UTC"),
            ("PYTHONHASHSEED", "0"),
            ("PYTHONUTF8", "1"),
            ("PYTHONWARNINGS", "ignore"),
        ])
        .env_remove("PYTHONHOME")
        .env_remove("VIRTUAL_ENV")
        .stdin(Stdio::from(stdin))
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    if roots.is_empty() || opt.oracle.is_none() {
        cmd.env_remove("PYTHONPATH");
    }
    // Only async-signal-safe libc operations between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            // Non-interactive shells set SIGINT and SIGQUIT to SIG_IGN for
            // background jobs. Give both sides the same starting dispositions
            // even when the frozen oracle was recorded in the foreground.
            let mut defaults: libc::sigaction = std::mem::zeroed();
            defaults.sa_sigaction = libc::SIG_DFL;
            libc::sigemptyset(&mut defaults.sa_mask);
            let mut unblock = defaults.sa_mask;
            for signal in [libc::SIGINT, libc::SIGQUIT] {
                libc::sigaddset(&mut unblock, signal);
                if libc::sigaction(signal, &defaults, std::ptr::null_mut()) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            if libc::sigprocmask(libc::SIG_UNBLOCK, &unblock, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for (resource, size) in [
                (libc::RLIMIT_CORE, 0),
                (libc::RLIMIT_FSIZE, 16 * 1024 * 1024),
                (libc::RLIMIT_NOFILE, 256),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: size,
                    rlim_max: size,
                };
                if libc::setrlimit(resource, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let status = cmd.status()?;
    let read = |mut f: fs::File| -> Result<Value> {
        use std::io::{Read, Seek};
        f.rewind()?;
        let mut v = vec![];
        f.read_to_end(&mut v)?;
        Ok(text(v))
    };
    let mut files = BTreeMap::new();
    contents(wd.path(), wd.path(), &mut files)?;
    Ok(json!({"stdout":read(stdout)?,"stderr":read(stderr)?,"files":files,"status":status.code()}))
}
fn check(opt: &Options, base: &Path, case: &Case, dir: &Path, reference: &Value) -> Result<Value> {
    safe_rel(&case.input)?;
    let source = base.join(&case.input);
    let source = source.canonicalize()?;
    let roots = case
        .roots
        .iter()
        .map(|p| base.join(p).canonicalize())
        .collect::<std::io::Result<Vec<_>>>()?;
    // Retain the whole suite only when --keep was requested. Otherwise
    // remove each image after its final run, including failed builds.
    let scratch = if opt.keep.is_none() && opt.compiler.is_some() {
        Some(tempfile::tempdir_in(dir)?)
    } else {
        None
    };
    let dir = scratch.as_ref().map_or(dir, |temp| temp.path());
    let exe = dir.join(&case.id);
    let key = digest(&serde_json::to_vec(&case)?);
    let sha = digest(&fs::read(&source)?);
    let mut record = json!({"case_sha256":key,"source_sha256":sha,"input":case.input,"pass":false});
    let expected = &reference["results"][&case.id];
    if let Some(compiler) = &opt.compiler {
        ensure!(
            expected["case_sha256"] == key && expected["source_sha256"] == sha,
            "fixture differs from frozen reference"
        );
        let mut cmd = Command::new("timeout");
        cmd.args(["--kill-after=5", &opt.build_timeout.to_string()])
            .arg(compiler)
            .arg("build")
            .arg(&source)
            .arg("--target")
            .arg(&opt.target)
            .arg("-o")
            .arg(&exe);
        if let Some(path) = &opt.cache_dir {
            cmd.arg("--cache-dir")
                .arg(path)
                .arg("--jobs")
                .arg(opt.compiler_jobs.unwrap_or(1).to_string());
        }
        if case.defer_dynamic_code {
            cmd.arg("--defer-dynamic-code");
        }
        for p in &roots {
            cmd.arg("--root").arg(p);
        }
        for n in &case.adapters {
            cmd.arg("--adapter").arg(n);
        }
        for n in &case.include {
            cmd.arg("--include").arg(n);
        }
        for (option, names) in [
            ("--distribution", &case.distributions),
            ("--entry-point", &case.entry_points),
            ("--collect-data", &case.collect_data),
        ] {
            for name in names {
                cmd.arg(option).arg(name);
            }
        }
        for p in &case.resources {
            cmd.arg("--resource").arg(p);
        }
        match opt.mode {
            Mode::Generic => {}
            Mode::Optimized => {
                cmd.arg("--release");
            }
            Mode::NoSpecialize => {
                cmd.args(["--release", "--no-specialize"]);
            }
        }
        let started = Instant::now();
        let output = cmd.output()?;
        let elapsed = started.elapsed();
        record["build_ms"] = json!(elapsed.as_millis());
        record["built"] = json!(output.status.success());
        if !output.status.success() {
            record["build_status"] = json!(output.status.code());
            // GNU and uutils timeout can report different codes. A fast
            // compiler failure with the same code must remain distinguishable.
            record["build_timeout_seconds"] = json!(opt.build_timeout);
            record["build_limit_reached"] = json!(elapsed.as_secs() >= opt.build_timeout);
            record["error"] = text(output.stderr);
            return Ok(record);
        }
        let m: Value =
            serde_json::from_slice(&fs::read(dir.join(format!("{}.build.json", case.id)))?)?;
        ensure!(
            m["artifact"]["sha256"] == digest(&fs::read(&exe)?)
                && m["artifact"]["python_link_detected"] == false,
            "artifact failed digest or linkage check"
        );
        record["cache"] = m["cache"].clone();
        record["timings_us"] = m["timings_us"].clone();
        if !case.adapters.is_empty() {
            let applied = m["adapters"]
                .as_array()
                .context("missing source adapter records")?;
            for name in &case.adapters {
                ensure!(
                    applied
                        .iter()
                        .any(|a| a["name"] == *name && a["source_sha256"] != a["adapted_sha256"]),
                    "requested adapter {name} did not transform a source"
                );
            }
            record["adapters"] = m["adapters"].clone();
        }
        record["artifact"] = m["artifact"].clone();
        record["modules"] = m["sources"].clone();
        record["imports"] = m["imports"].clone();
        record["native_imports"] = m["native_imports"].clone();
        record["defer_dynamic_code"] = m["defer_dynamic_code"].clone();
        record["resources"] = m["resources"].clone();
        if !case.distributions.is_empty() || !case.entry_points.is_empty() {
            record["distributions"] = m["distributions"].clone();
            record["entry_points"] = m["entry_points"].clone();
        }
        record["warnings"] = m["warnings"].clone();
        record["integer_guards"] = m["integer_guards"].clone();
    }
    let mut outputs = vec![];
    let mut valid = true;
    let default = Run::default();
    let runs = if case.runs.is_empty() {
        std::slice::from_ref(&default)
    } else {
        &case.runs
    };
    for input in runs {
        let started = Instant::now();
        let value = execute(opt, &source, &exe, &roots, input)?;
        valid &=
            value["status"] == input.status && !matches!(input.status, 124 | 125 | 126 | 127 | 137);
        outputs.push(value);
        if opt.compiler.is_some() {
            record["run_ms"] = json!(
                record["run_ms"].as_u64().unwrap_or_default()
                    + started.elapsed().as_millis() as u64
            );
        }
    }
    record["runs"] = Value::Array(outputs);
    let pass = valid && (opt.oracle.is_some() || record["runs"] == expected["runs"]);
    record["pass"] = json!(pass);
    if !pass && opt.compiler.is_some() {
        record["expected"] = expected["runs"].clone();
        if let Some(limit) = &case.restriction
            && runs.len() == 1
            && expected["pass"] == true
        {
            let run = &record["runs"][0];
            if run["status"] == 78
                && let Some(text) = run["stderr"].as_str()
                && let Ok(data) = serde_json::from_str::<Value>(text)
                && data["kind"] == "Unsupported"
                && data["code"] == limit.code
                && data["target"] == limit.target
                && data["site"]["line"].as_u64().is_some_and(|n| n > 0)
            {
                record["restricted"] = json!(true);
                record["diagnostic"] = data;
            }
        }
    }
    Ok(record)
}
fn main() -> Result<()> {
    let mut opt = Options::parse();
    ensure!(
        opt.jobs > 0 && opt.timeout > 0 && opt.build_timeout > 0,
        "jobs and timeout must be positive"
    );
    let bytes = fs::read(&opt.suite)?;
    let mut suite: Suite = serde_json::from_slice(&bytes)?;
    let base = opt
        .suite
        .canonicalize()?
        .parent()
        .unwrap()
        .join(&suite.base)
        .canonicalize()?;
    let mut ids = BTreeSet::new();
    for c in &suite.cases {
        ensure!(
            !c.id.is_empty()
                && c.id
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || x == b'_' || x == b'-')
                && ids.insert(c.id.clone()),
            "invalid or duplicate case id"
        );
    }
    if !opt.only.is_empty() {
        ensure!(
            opt.only.iter().all(|id| ids.contains(id)),
            "unknown case id"
        );
        suite.cases.retain(|c| opt.only.contains(&c.id));
    }
    ensure!(!suite.cases.is_empty(), "empty suite");
    // Expand before hashing to bind the reference to the contents as well
    // as the filenames of shared test data.
    for case in &mut suite.cases {
        for name in &case.text_fixtures {
            safe_rel(name)?;
            let path = base.join(name).canonicalize()?;
            ensure!(path.starts_with(&base), "fixture outside the suite");
            let data = fs::read_to_string(path)?;
            if case.runs.is_empty() {
                case.runs.push(Run::default())
            }
            for run in &mut case.runs {
                ensure!(
                    run.files.insert(name.clone(), data.clone()).is_none(),
                    "duplicate fixture: {}",
                    name.display()
                );
            }
        }
    }
    let reference = match &opt.reference {
        Some(file) => {
            let data: Value = serde_json::from_slice(&fs::read(file)?)?;
            ensure!(
                data["suite_sha256"] == digest(&bytes) && data["oracle"] == true,
                "wrong reference file for this suite"
            );
            data
        }
        _ => Value::Null,
    };
    let mut report = json!({"format":1,"suite_sha256":digest(&bytes),"oracle":opt.oracle.is_some(),"selected":opt.only});
    if let Some(ref mut python) = opt.oracle {
        *python = python.canonicalize()?;
        let version = Command::new(&python).arg("-V").output()?;
        let v = String::from_utf8(version.stdout)?;
        ensure!(
            v.trim() == "Python 3.15.3",
            "expected CPython 3.15.3, found {v}"
        );
        report["version"] = json!(v.trim());
        report["oracle_sha256"] = json!(digest(&fs::read(python)?));
    } else {
        report["target"] = json!(opt.target);
        report["mode"] = json!(opt.mode);
        report["execution"] = json!(if opt.loader.is_some() {
            "explicit-loader"
        } else {
            "direct"
        });
        report["reference_sha256"] = json!(digest(&fs::read(opt.reference.as_ref().unwrap())?));
    }
    let temp = tempfile::tempdir()?;
    let dir = opt.keep.as_deref().unwrap_or(temp.path());
    fs::create_dir_all(dir)?;
    let dir = dir.canonicalize()?;
    let next = AtomicUsize::new(0);
    let all = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..opt.jobs.min(suite.cases.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = suite.cases.get(i) else {
                        break;
                    };
                    let result = check(&opt, &base, case, &dir, &reference)
                        .unwrap_or_else(|e| json!({"pass":false,"error":format!("{e:#}")}));
                    let status = if result["pass"] == true {
                        "pass"
                    } else if result["restricted"] == true {
                        "RESTRICTED"
                    } else {
                        "FAIL"
                    };
                    if result["build_limit_reached"] == true {
                        eprintln!(
                            "{} {status} (build reached {}s limit, {}ms elapsed, exit {})",
                            case.id, opt.build_timeout, result["build_ms"], result["build_status"]
                        );
                    } else {
                        eprintln!("{} {status}", case.id);
                    }
                    all.lock().unwrap().insert(case.id.clone(), result);
                }
            });
        }
    });
    let results = all.into_inner().unwrap();
    let n = results.len();
    let passed = results.values().filter(|v| v["pass"] == true).count();
    let built = results.values().filter(|v| v["built"] == true).count();
    let restricted = results.values().filter(|v| v["restricted"] == true).count();
    report["passed"] = json!(passed);
    report["total"] = json!(n);
    report["restricted"] = json!(restricted);
    if opt.compiler.is_some() {
        report["built"] = json!(built);
    }
    report["results"] = json!(results);
    if let Some(p) = opt.output.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(&opt.output, serde_json::to_vec_pretty(&report)?)
        .context("write comparison results")?;
    println!("{passed}/{n} passed");
    if restricted > 0 {
        println!("{restricted}/{n} restricted (excluded from passes)")
    }
    let unresolved = n
        - passed
        - if opt.accept_declared_limits {
            restricted
        } else {
            0
        };
    if unresolved != 0 {
        bail!("{unresolved} failed cases")
    }
    Ok(())
}
