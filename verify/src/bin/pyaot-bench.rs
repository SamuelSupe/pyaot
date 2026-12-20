//! Linux benchmark driver. CPython only runs here, in the comparison tool.
//! Each observation is a new process. Timed kernels print their own interval
//! after a one-unit warmup. The harness checks the remaining stdout verbatim.
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    compiler: PathBuf,
    #[arg(long)]
    oracle: PathBuf,
    #[arg(long)]
    output: PathBuf,
    /// Explicitly use the per-module object cache. Default builds use automatic batching.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=64))]
    jobs: Option<u16>,
    #[arg(long, default_value_t = 30)]
    launches: usize,
    #[arg(long, default_value_t = 9)]
    rounds: usize,
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// Ask the kernel to discard pages of the private executables between launches.
    #[arg(long)]
    advise_cold: bool,
}
const MODES: [&str; 3] = ["cpython", "generic", "optimized"];
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn version(path: &Path) -> Result<String> {
    let output = Command::new(path).arg("--version").output()?;
    ensure!(
        output.status.success(),
        "version failed: {}",
        path.display()
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}

struct Case<'a> {
    name: &'a str,
    units: u64,
    root: Option<&'a str>,
}
struct Run<'a> {
    dir: &'a Path,
    source: PathBuf,
    root: Option<PathBuf>,
    args: Vec<String>,
    stdin: String,
}
// Linux reports the largest individual peak of the process or its waited-for
// descendants. In a parallel build this is not the sum of worker RSS values.
fn reap(child: std::process::Child) -> Result<(i32, libc::rusage)> {
    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    loop {
        // SAFETY: wait on our own process; status and usage are writable.
        let pid = unsafe { libc::wait4(child.id() as i32, &mut status, 0, usage.as_mut_ptr()) };
        if pid > 0 {
            break;
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::Interrupted {
            return Err(e.into());
        }
    }
    // SAFETY: a positive wait4 result initializes the complete rusage struct.
    let usage = unsafe { usage.assume_init() };
    Ok((status, usage))
}
impl Run<'_> {
    fn build(&self, opt: &Args, mode: &str, extra: &[&str]) -> Result<(PathBuf, Value)> {
        let output = self.dir.join(mode);
        let mut cmd = Command::new(&opt.compiler);
        cmd.arg("build")
            .arg(&self.source)
            .arg("-o")
            .arg(&output)
            .args(extra);
        if let Some(root) = &self.root {
            cmd.arg("--root").arg(root);
        }
        if mode == "optimized" {
            cmd.arg("--release");
        }
        if let Some(cache) = &opt.cache_dir {
            cmd.arg("--cache-dir").arg(cache);
        }
        if let Some(jobs) = opt.jobs {
            cmd.arg("--jobs").arg(jobs.to_string());
        }
        let mut stderr = tempfile::tempfile()?;
        cmd.stderr(stderr.try_clone()?).stdout(Stdio::null());
        let now = Instant::now();
        let (status, usage) = reap(cmd.spawn()?)?;
        let elapsed = now.elapsed().as_micros();
        if !libc::WIFEXITED(status) || libc::WEXITSTATUS(status) != 0 {
            stderr.rewind()?;
            let mut message = String::new();
            stderr.read_to_string(&mut message)?;
            bail!("build failed with wait status {status}: {message}");
        }
        let report: Value =
            serde_json::from_slice(&fs::read(self.dir.join(format!("{mode}.build.json")))?)?;
        Ok((
            output,
            json!({"build_us":elapsed,"peak_process_rss_kib":usage.ru_maxrss,
            "cache":report["cache"],"batches":report["batches"],"tools":report["tools"],"phases_us":report["timings_us"],"artifact":report["artifact"],
            "integer_guards":report["integer_guards"],"optimizations":report["optimizations"],"sources":report["sources"]}),
        ))
    }
    fn sample(
        &self,
        path: &Path,
        oracle: bool,
        cold: bool,
        profile: bool,
    ) -> Result<(String, Value)> {
        let mut cmd = Command::new(path);
        let mut input = tempfile::tempfile()?;
        input.write_all(self.stdin.as_bytes())?;
        input.rewind()?;
        let mut stderr = tempfile::tempfile()?;
        cmd.current_dir(self.dir)
            .env_clear()
            .envs([
                ("TZ", "UTC"),
                ("LC_ALL", "C.UTF-8"),
                ("PATH", "/usr/bin:/bin"),
                ("PYTHONUTF8", "1"),
                ("PYTHONHASHSEED", "0"),
            ])
            .stdin(Stdio::from(input))
            .stdout(Stdio::piped())
            .stderr(stderr.try_clone()?);
        if oracle {
            // Unit tests use the same clean startup (-S, no site hooks, no pyc).
            cmd.args(["-B", "-S", "-W", "ignore"]).arg(&self.source);
            if let Some(root) = &self.root {
                cmd.env("PYTHONPATH", root);
            }
        }
        if profile {
            cmd.env("PYAOT_STATS", "1");
        }
        cmd.args(&self.args);
        if cold {
            let f = fs::File::open(path)?;
            // SAFETY: fd is held open. This is a per-file advisory hint, not a global cache flush.
            let result =
                unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
            ensure!(result == 0, "fadvise failed: {result}");
        }
        let mut buf = Vec::new();
        let mut first = [0u8; 1];
        let now = Instant::now();
        let mut child = cmd.spawn()?;
        let mut stdout = child.stdout.take().unwrap();
        let n = stdout.read(&mut first)?;
        let first_ns = (n > 0).then(|| now.elapsed().as_nanos());
        buf.extend_from_slice(&first[..n]);
        stdout.read_to_end(&mut buf)?;
        let (status, usage) = reap(child)?;
        let wall = now.elapsed().as_nanos();
        stderr.rewind()?;
        let mut errors = String::new();
        stderr.read_to_string(&mut errors)?;
        ensure!(
            libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
            "{path:?} failed: {errors}"
        );
        let runtime = if profile {
            serde_json::from_str::<Value>(
                errors
                    .trim()
                    .strip_prefix("pyaot-stats ")
                    .context("missing runtime sample")?,
            )?
        } else {
            ensure!(errors.is_empty(), "unexpected stderr: {errors}");
            Value::Null
        };
        let result = String::from_utf8(buf)?;
        let (answer, inner) = if let Some((v, x)) = result.rsplit_once("\nelapsed_ns ") {
            (v.to_string(), Some(x.trim().parse::<u64>()?))
        } else {
            (result, None)
        };
        let micros = |t: libc::timeval| t.tv_sec * 1_000_000 + t.tv_usec;
        Ok((
            answer,
            json!({"process_ns":wall,"first_byte_ns":first_ns,"kernel_ns":inner,"peak_rss_kib":usage.ru_maxrss,
            "io_reads":usage.ru_inblock,"minor_faults":usage.ru_minflt,"major_faults":usage.ru_majflt,
            "cpu_us":micros(usage.ru_utime)+micros(usage.ru_stime),"runtime":runtime}),
        ))
    }
}
fn summary(samples: &[Value]) -> Value {
    let mut result = json!({});
    for name in [
        "process_ns",
        "first_byte_ns",
        "kernel_ns",
        "peak_rss_kib",
        "cpu_us",
    ] {
        let mut values = samples
            .iter()
            .filter_map(|x| x[name].as_u64())
            .collect::<Vec<_>>();
        if values.is_empty() {
            continue;
        }
        values.sort_unstable();
        let n = values.len();
        let median = if n % 2 == 0 {
            (values[n / 2] + values[n / 2 - 1]) / 2
        } else {
            values[n / 2]
        };
        result[name] = json!({"median":median,"p95":values[(n*95).div_ceil(100)-1],"min":values[0],"max":values[n-1]});
    }
    result
}

fn benchmark(opt: &Args, spec: &Case<'_>) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut source = fs::read(format!("tests/bench/{}.py", spec.name))?;
    let mut args = vec![];
    if spec.units != 0 {
        source.extend_from_slice(b"\n");
        source.extend(fs::read("tests/bench/timer.inc")?);
        args.push(spec.units.to_string());
    } else if spec.name == "first" {
        args.push("9223372036854775807".into());
    }
    let src = dir.join("input.py");
    fs::write(&src, &source)?;
    let run = Run {
        dir,
        source: src,
        args,
        root: spec.root.map(fs::canonicalize).transpose()?,
        stdin: String::new(),
    };
    let mut extra = vec![];
    if spec.name == "checksums" {
        let payload = (0..(1 << 20)).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        fs::write(dir.join("payload.bin"), &payload)?;
        fs::write(
            dir.join("payload.json"),
            serde_json::to_vec(&json!({"payload.bin":digest(&payload)}))?,
        )?;
    }
    if spec.name == "plugins" {
        extra.extend([
            "--include",
            "engines.upper",
            "--include",
            "engines.retry",
            "--resource",
            "defaults.json",
        ]);
        fs::copy("examples/backends/defaults.json", dir.join("defaults.json"))?;
    }
    let mut report = json!({"units":spec.units,"source_sha256":digest(&source)});
    let mut programs = vec![opt.oracle.canonicalize()?];
    for mode in &MODES[1..] {
        let (program, details) = run.build(opt, mode, &extra)?;
        report["build"][*mode] = details;
        programs.push(program);
    }
    let mut expected = String::new();
    for (i, p) in programs.iter().enumerate() {
        let (answer, profile) = run.sample(p, i == 0, false, i != 0)?;
        if i == 0 {
            expected = answer;
            report["answer"] = json!(&expected);
        } else {
            ensure!(
                answer == expected,
                "{} validation mismatch {:?} vs {:?}",
                MODES[i],
                answer,
                expected
            );
            ensure!(
                profile["runtime"]["remaining"] == 0,
                "{} retained objects: {profile}",
                MODES[i]
            );
            report["profile"][MODES[i]] = profile["runtime"].clone();
        }
    }
    let n = if spec.units > 0 {
        opt.rounds
    } else {
        opt.launches
    };
    let conditions = if spec.units > 0 {
        vec!["steady"]
    } else if opt.advise_cold {
        vec!["advised", "warm"]
    } else {
        vec!["warm"]
    };
    for condition in conditions {
        let mut samples: [Vec<Value>; 3] = Default::default();
        for round in 0..n {
            for position in 0..3 {
                let i = (round + position) % 3;
                let (actual, mut sample) =
                    run.sample(&programs[i], i == 0, condition == "advised", false)?;
                ensure!(
                    actual == expected,
                    "incorrect output on {} round {round}",
                    MODES[i]
                );
                if spec.units > 0 {
                    ensure!(sample["kernel_ns"].is_number(), "missing duration");
                }
                sample["order"] = json!(position);
                samples[i].push(sample);
            }
        }
        let key = if spec.units > 0 {
            "kernel_ns"
        } else if spec.name == "first" {
            "first_byte_ns"
        } else {
            "process_ns"
        };
        let mut medians = vec![];
        for (i, items) in samples.iter().enumerate() {
            let stats = summary(items);
            medians.push(stats[key]["median"].as_u64().unwrap_or_default() as f64 / 1e6);
            report[condition][MODES[i]] = json!({"samples":items,"summary":stats});
        }
        println!(
            "{:>12} {condition:>7} median ms   {:9.3}   {:9.3}   {:9.3}",
            spec.name, medians[0], medians[1], medians[2]
        );
    }
    Ok(report)
}

fn main() -> Result<()> {
    let args = Args::parse();
    ensure!(
        args.rounds > 0 && args.launches > 0,
        "expected positive sample counts"
    );
    let mut report = json!({"format":2,"build_mode":if args.cache_dir.is_some() {"module-cache"}else{"default"},"jobs":args.jobs.unwrap_or(4),
        "build_memory":"Linux wait4 ru_maxrss, largest single process including waited-for workers, not concurrent total.","arch":std::env::consts::ARCH,"modes":MODES,
        "kernel":fs::read_to_string("/proc/sys/kernel/osrelease")?.trim(),
        "cpus":std::thread::available_parallelism()?.get(),
        "memory":fs::read_to_string("/proc/meminfo")?.lines().next(),
        "compiler":version(&args.compiler)?,"compiler_sha256":digest(&fs::read(&args.compiler)?),
        "oracle":version(&args.oracle)?,"oracle_sha256":digest(&fs::read(&args.oracle)?),
        "rounds":args.rounds,"launches":args.launches,"advised_cold":args.advise_cold,
        "method":"New process per sample. Clocks start before spawn. Steady excludes process startup, compares printed answer. Ordered rotation. fadvise is a hint on the main file only."});
    if let Some(parent) = args.output.parent() {
        fs::create_dir_all(parent)?;
    }
    let cases = [
        ("empty", 0, None),
        ("imports", 0, None),
        ("first", 0, None),
        ("numeric", 100_000, None),
        ("range", 100_000, None),
        ("strings", 10_000, None),
        ("hashing", 30_000, None),
        ("dispatch", 15_000, None),
        ("aggregate", 1000, Some("examples")),
        ("checksums", 8, Some("examples/validate")),
        ("plugins", 800, Some("examples/backends")),
    ];
    println!("                          CPython     generic   optimized");
    let mut count = 0;
    for (name, units, root) in cases {
        if !args.only.is_empty() && !args.only.iter().any(|s| s == name) {
            continue;
        }
        report["results"][name] =
            benchmark(&args, &Case { name, units, root }).with_context(|| name)?;
        fs::write(&args.output, serde_json::to_vec_pretty(&report)?)?;
        count += 1;
    }
    if count == 0 {
        bail!("no matching benchmarks");
    }
    Ok(())
}
