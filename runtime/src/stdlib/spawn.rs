//! Multiprocessing workers re-enter this ELF with a fresh object heap. The
//! control socket doubles as the two process sentinels. All other handles
//! travel through SCM_RIGHTS, never through application-provided fd numbers.
use super::*;
use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{Command, Stdio},
};

const WORKER: &str = "--pyaot-multiprocessing-worker";

fn worker_command(vm: &Vm) -> io::Result<Command> {
    let exe = std::env::current_exe().or_else(|_| {
        vm.image
            .clone()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    })?;
    let mut command = Command::new(&exe);
    // A cross-architecture process launched with the glibc loader has the
    // loader in /proc/self/exe, and its own application path in argv[0].
    if exe
        .file_name()
        .is_some_and(|n| n.as_encoded_bytes().starts_with(b"ld-linux-"))
    {
        let app = vm
            .image
            .as_ref()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if let Some(lib) = exe.parent() {
            command.arg("--library-path").arg(lib);
        }
        command.arg(app);
    }
    command.arg(WORKER);
    Ok(command)
}

pub(super) fn launch(vm: &mut Vm, args: &[V], kw: &Kw) -> Py {
    arity("spawn_native", args, 0, 1)?;
    no_kw("spawn_native", kw)?;
    let broker = args.first().is_some_and(|v| v.identical(&V::TRUE));
    if !vm
        .program
        .modules
        .iter()
        .any(|m| m.name == "multiprocessing.spawn")
    {
        return Err(err("RuntimeError", "multiprocessing.spawn is not linked"));
    }
    vm.audit("multiprocessing.spawn", &[])?;
    let (parent, child) = UnixStream::pair().map_err(os_error)?;
    let mut command = worker_command(vm).map_err(os_error)?;
    command.stdin(Stdio::from(OwnedFd::from(child)));
    // SAFETY: after fork only the close_range syscall is made before exec.
    // CLOEXEC preserves the internal error-reporting pipe until exec succeeds.
    unsafe {
        command.pre_exec(|| {
            if libc::syscall(
                libc::SYS_close_range,
                3u32,
                u32::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            ) < 0
            {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::ENOSYS) {
                    return Err(e);
                }
            }
            Ok(())
        });
    }
    let child = command.spawn().map_err(os_error)?;
    let pid = child.id() as i32;
    vm.children.insert(pid);
    if broker {
        vm.lineage.broker = Some(pid);
    }
    let channel = vm.remember_file(File::from(OwnedFd::from(parent)));
    Ok(V::tuple(vec![V::int(pid.into()), V::int(channel.into())]))
}

// A command-line argument alone cannot activate the deserializer. Require a
// connected Unix socket created by the direct parent running the same image.
fn verify_parent() -> io::Result<i32> {
    fn reject(message: &str) -> io::Error {
        io::Error::new(io::ErrorKind::PermissionDenied, message)
    }
    use std::os::unix::fs::MetadataExt;
    let mut credentials = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: credentials and len are valid, the exact size is checked below.
    let rc = unsafe {
        libc::getsockopt(
            0,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            credentials.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if len as usize != std::mem::size_of::<libc::ucred>() {
        return Err(reject("worker socket has incomplete peer credentials"));
    }
    // SAFETY: the kernel populated a full ucred. getppid and geteuid have no preconditions.
    let peer = unsafe { credentials.assume_init() };
    if peer.pid <= 0 || peer.pid != unsafe { libc::getppid() } {
        return Err(reject(
            "worker channel does not belong to the parent process",
        ));
    }
    if peer.uid != unsafe { libc::geteuid() } {
        return Err(reject("worker parent uid mismatch"));
    }
    // On translated Linux targets statx(/proc/self/exe) can describe the
    // translator while opening that path resolves the guest executable.
    // Use fstat on both open image handles for a like-for-like comparison.
    let parent = File::open(format!("/proc/{}/exe", peer.pid))?.metadata()?;
    let current = File::open("/proc/self/exe")?.metadata()?;
    if parent.dev() != current.dev() || parent.ino() != current.ino() {
        return Err(reject("worker image differs from parent image"));
    }
    Ok(peer.pid)
}

impl Vm {
    pub(crate) fn run_entry(&mut self) -> Py {
        if self.argv.len() != 2
            || self.argv[1] != WORKER
            || !self
                .program
                .modules
                .iter()
                .any(|m| m.name == "multiprocessing.spawn")
        {
            return self.run_main();
        }
        // Never retry the normal program on a failed worker handshake: an
        // entry point creating another worker would recursively spawn itself.
        self.lineage.worker(verify_parent().map_err(os_error)?);
        self.argv.pop();
        let channel = io::stdin().as_fd().try_clone_to_owned().map_err(os_error)?;
        let null = File::open("/dev/null").map_err(os_error)?;
        // SAFETY: native startup owns stdin. The socket duplicate stays live
        // until the child exits. User code cannot accidentally read it.
        if unsafe { libc::dup2(null.as_raw_fd(), libc::STDIN_FILENO) } < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        let fd = self.remember_file(File::from(channel));
        let spawn = self.import("multiprocessing.spawn")?;
        self.call_method(&spawn, "spawn_main", &[V::int(fd.into())])
    }
}
