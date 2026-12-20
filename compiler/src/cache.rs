//! Content-addressed LLVM artifacts for an optional local, trusted cache.
//! The linker still runs on every build and receives the current runtime.
//! One atomically published entry contains both bitcode and the object, so a
//! reader cannot see a mixed pair from two simultaneous compiler invocations.
use crate::{
    project::sha,
    toolchain::{execute, tool},
};
use anyhow::{Context, Result, bail, ensure};
use object::{Object, ObjectKind};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

const MAGIC: &[u8; 8] = b"PYAOTC01";
const HEADER: usize = 8 + 64 + 8 + 64 + 64;

#[derive(Clone, Copy)]
pub struct Backend<'a> {
    pub target: &'a str,
    pub release: bool,
    pub pipeline: &'a str,
}

pub struct Compiled {
    pub objects: Vec<PathBuf>,
    pub evidence: Vec<String>,
    pub report: Value,
}

fn tool_digest(name: &str) -> Result<String> {
    let path = tool(name);
    let path = if path.components().count() > 1 {
        path
    } else {
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join(&path))
            .find(|p| p.is_file())
            .with_context(|| format!("[E502] missing {name}"))?
    };
    Ok(sha(&fs::read(path)?))
}
fn valid_object(obj: &[u8], target: &str) -> bool {
    let Ok(file) = object::File::parse(obj) else {
        return false;
    };
    file.kind() == ObjectKind::Relocatable
        && file.format() == object::BinaryFormat::Elf
        && file.is_little_endian()
        && match file.architecture() {
            object::Architecture::Aarch64 => target.starts_with("aarch64-"),
            object::Architecture::X86_64 => target.starts_with("x86_64-"),
            _ => false,
        }
}
fn unpack<'a>(bytes: &'a [u8], key: &str, target: &str) -> Option<(&'a [u8], &'a [u8])> {
    if bytes.len() < HEADER || &bytes[..8] != MAGIC || &bytes[8..72] != key.as_bytes() {
        return None;
    }
    let n = u64::from_le_bytes(bytes[72..80].try_into().ok()?) as usize;
    let (bc, obj) = bytes[HEADER..].split_at_checked(n)?;
    if !bc.starts_with(b"BC\xc0\xde")
        || sha(bc).as_bytes() != &bytes[80..144]
        || sha(obj).as_bytes() != &bytes[144..208]
        || !valid_object(obj, target)
    {
        return None;
    }
    Some((bc, obj))
}
fn publish(path: &Path, key: &str, bc: &[u8], obj: &[u8]) -> Result<()> {
    let parent = path.parent().context("cache parent missing")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(MAGIC)?;
    temp.write_all(key.as_bytes())?;
    temp.write_all(&(bc.len() as u64).to_le_bytes())?;
    temp.write_all(sha(bc).as_bytes())?;
    temp.write_all(sha(obj).as_bytes())?;
    temp.write_all(bc)?;
    temp.write_all(obj)?;
    temp.persist(path)?;
    Ok(())
}
impl Backend<'_> {
    pub fn generate(&self, ll: &Path, bc: &Path, obj: &Path) -> Result<()> {
        execute(
            Command::new(tool("opt"))
                .arg(self.pipeline)
                .arg(ll)
                .arg("-o")
                .arg(bc),
        )?;
        execute(
            Command::new(tool("llc"))
                .args([
                    "-filetype=obj",
                    "-relocation-model=pic",
                    if self.release { "-O=2" } else { "-O=0" },
                ])
                .arg(bc)
                .arg("-o")
                .arg(obj),
        )?;
        Ok(())
    }
    fn unit(
        &self,
        index: usize,
        unit: &(String, String),
        dir: &Path,
        cache: Option<&Path>,
        salt: &str,
    ) -> Result<(usize, Value)> {
        let start = Instant::now();
        let stem = dir.join(format!("unit-{index:04}"));
        let ll = stem.with_extension("ll");
        let bc = stem.with_extension("bc");
        let obj = stem.with_extension("o");
        let (name, ir) = unit;
        let ir_digest = sha(ir.as_bytes());
        fs::write(&ll, ir)?;
        let Some(cache) = cache else {
            self.generate(&ll, &bc, &obj)?;
            let bytes = fs::read(&obj)?;
            ensure!(valid_object(&bytes, self.target), "invalid native object");
            return Ok((
                index,
                json!({"batch":name,"ir_sha256":ir_digest,"object_sha256":sha(&bytes),
                "object":obj.file_name().unwrap().to_string_lossy(),"elapsed_us":start.elapsed().as_micros()}),
            ));
        };
        let key = sha(format!("{salt}:{ir_digest}").as_bytes());
        let path = cache
            .join("pyaot-v1")
            .join(&key[..2])
            .join(format!("{key}.entry"));
        // Several builds can discover the same cold library concurrently.
        // Lock the stable sidecar, then check the entry again after acquiring
        // it. A cache hit already published by rename never needs that lock.
        let _writer = if !path.try_exists()? {
            fs::create_dir_all(path.parent().unwrap())?;
            let lock = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(path.with_extension("lock"))?;
            lock.lock()?;
            Some(lock)
        } else {
            None
        };
        let mut state = "miss";
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                ensure!(
                    meta.file_type().is_file(),
                    "cache entry is not a regular file: {}",
                    path.display()
                );
                let mut bytes = vec![];
                if meta.len() <= 512 * 1024 * 1024 {
                    fs::File::open(&path)?
                        .take(512 * 1024 * 1024)
                        .read_to_end(&mut bytes)?;
                }
                if let Some((bitcode, object)) = unpack(&bytes, &key, self.target) {
                    fs::write(&bc, bitcode)?;
                    fs::write(&obj, object)?;
                    state = "hit";
                } else {
                    state = "recovered";
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if state != "hit" {
            self.generate(&ll, &bc, &obj)?;
            let bytes = fs::read(&obj)?;
            ensure!(valid_object(&bytes, self.target), "invalid native object");
            publish(&path, &key, &fs::read(&bc)?, &bytes)?;
        }
        Ok((
            index,
            json!({"module":name,"key":key,"cache":state,"ir_sha256":ir_digest,"object_sha256":sha(&fs::read(&obj)?),
            "object":obj.file_name().unwrap().to_string_lossy(),"elapsed_us":start.elapsed().as_micros()}),
        ))
    }
    pub fn build(
        &self,
        dir: &Path,
        cache: Option<&Path>,
        jobs: usize,
        units: &[(String, String)],
        versions: &[String],
    ) -> Result<Compiled> {
        ensure!((1..=64).contains(&jobs), "--jobs must be in 1..=64");
        let identity = if cache.is_some() {
            json!({"format":1,"target":self.target,"abi":pyaot_abi::VERSION,
            "passes":self.pipeline,"release":self.release,"pic":true,"llvm_versions":&versions[..2],
            "opt_sha256":tool_digest("opt")?,"llc_sha256":tool_digest("llc")?})
        } else {
            Value::Null
        };
        let salt = sha(&serde_json::to_vec(&identity)?);
        let next = AtomicUsize::new(0);
        let workers = jobs.min(units.len());
        let mut rows = std::thread::scope(|scope| -> Result<Vec<(usize, Value)>> {
            let mut tasks = vec![];
            for _ in 0..workers {
                tasks.push(scope.spawn(|| -> Result<Vec<(usize, Value)>> {
                    let mut completed = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(unit) = units.get(i) else { break };
                        completed.push(
                            self.unit(i, unit, dir, cache, &salt)
                                .with_context(|| format!("compiling module {}", unit.0))?,
                        );
                    }
                    Ok(completed)
                }));
            }
            let mut out = Vec::new();
            for t in tasks {
                match t.join() {
                    Ok(result) => out.extend(result?),
                    Err(_) => bail!("native backend worker failed"),
                }
            }
            Ok(out)
        })?;
        rows.sort_by_key(|(i, _)| *i);
        let mut objects = Vec::new();
        let mut evidence = vec![];
        let mut hits = 0;
        let mut recovered = 0;
        let mut details = vec![];
        for (i, record) in rows {
            if record["cache"] == "hit" {
                hits += 1
            }
            if record["cache"] == "recovered" {
                recovered += 1
            }
            objects.push(dir.join(format!("unit-{i:04}.o")));
            evidence.extend(["ll", "bc", "o"].map(|ext| format!("unit-{i:04}.{ext}")));
            details.push(record);
        }
        let report = if cache.is_some() {
            json!({"workers":workers,"hits":hits,"misses":units.len()-hits,
                    "recovered":recovered,"backend":identity,"units":details})
        } else {
            json!({"workers":workers,"units":details})
        };
        Ok(Compiled {
            objects,
            evidence,
            report,
        })
    }
}
