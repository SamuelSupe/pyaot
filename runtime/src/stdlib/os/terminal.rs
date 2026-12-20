//! Terminal operations use the same owned descriptor table as open and pipe.
//! Only fixed-layout termios and winsize records cross the ioctl boundary.
use super::*;
use std::{io, os::fd::AsRawFd};

pub(super) fn init(attrs: &V) {
    export(attrs, "os", "_terminal openpty ttyname device_encoding");
    let constants = V::dict();
    macro_rules! flags{
        ($($name:ident),* $(,)?)=>{$(constants.put(stringify!($name),V::int(libc::$name as i64));)*}
    }
    flags!(
        B0,
        B50,
        B75,
        B110,
        B134,
        B150,
        B200,
        B300,
        B600,
        B1200,
        B1800,
        B2400,
        B4800,
        B9600,
        B19200,
        B38400,
        B57600,
        B115200,
        B230400,
        B460800,
        B500000,
        B576000,
        B921600,
        B1000000,
        B1152000,
        B1500000,
        B2000000,
        B2500000,
        B3000000,
        B3500000,
        B4000000,
        IGNBRK,
        BRKINT,
        IGNPAR,
        PARMRK,
        INPCK,
        ISTRIP,
        INLCR,
        IGNCR,
        ICRNL,
        IXON,
        IXANY,
        IXOFF,
        IUCLC,
        IMAXBEL,
        IUTF8,
        OPOST,
        OLCUC,
        ONLCR,
        OCRNL,
        ONOCR,
        ONLRET,
        OFILL,
        OFDEL,
        CSIZE,
        CS5,
        CS6,
        CS7,
        CS8,
        CSTOPB,
        CREAD,
        PARENB,
        PARODD,
        HUPCL,
        CLOCAL,
        CRTSCTS,
        ISIG,
        ICANON,
        ECHO,
        ECHOE,
        ECHOK,
        ECHONL,
        NOFLSH,
        TOSTOP,
        ECHOCTL,
        ECHOPRT,
        ECHOKE,
        FLUSHO,
        PENDIN,
        IEXTEN,
        NCCS,
        VINTR,
        VQUIT,
        VERASE,
        VKILL,
        VEOF,
        VTIME,
        VMIN,
        VSTART,
        VSTOP,
        VSUSP,
        VEOL,
        VREPRINT,
        VDISCARD,
        VWERASE,
        VLNEXT,
        VEOL2,
        TCSANOW,
        TCSADRAIN,
        TCSAFLUSH,
        TCIFLUSH,
        TCOFLUSH,
        TCIOFLUSH,
        TCOOFF,
        TCOON,
        TCIOFF,
        TCION,
        TIOCGWINSZ,
        TIOCSWINSZ,
        FIONREAD,
        FIONBIO,
        TIOCOUTQ,
        TCGETS,
        TCSETS,
        TCSETSW,
        TCSETSF,
        TCFLSH,
        TCXONC,
        TIOCGPGRP,
        TIOCSPGRP,
        TIOCEXCL,
        TIOCNXCL,
        TIOCSCTTY,
        TIOCNOTTY,
        BS0,
        BS1,
        BSDLY,
        CBAUD,
        CBAUDEX,
        CIBAUD,
        CR0,
        CR1,
        CR2,
        CR3,
        CRDLY,
        EXTPROC,
        FF0,
        FF1,
        FFDLY,
        FIOASYNC,
        FIOCLEX,
        FIONCLEX,
        IBSHIFT,
        NL0,
        NL1,
        NLDLY,
        TAB0,
        TAB1,
        TAB2,
        TAB3,
        TABDLY,
        TCGETA,
        TCSBRK,
        TCSBRKP,
        TCSETA,
        TCSETAF,
        TCSETAW,
        TIOCCONS,
        TIOCGETD,
        TIOCGICOUNT,
        TIOCGLCKTRMIOS,
        TIOCGSERIAL,
        TIOCGSOFTCAR,
        TIOCINQ,
        TIOCLINUX,
        TIOCMBIC,
        TIOCMBIS,
        TIOCMGET,
        TIOCMIWAIT,
        TIOCMSET,
        TIOCM_CAR,
        TIOCM_CD,
        TIOCM_CTS,
        TIOCM_DSR,
        TIOCM_DTR,
        TIOCM_LE,
        TIOCM_RI,
        TIOCM_RNG,
        TIOCM_RTS,
        TIOCM_SR,
        TIOCM_ST,
        TIOCPKT,
        TIOCSERCONFIG,
        TIOCSERGETLSR,
        TIOCSERGETMULTI,
        TIOCSERGSTRUCT,
        TIOCSERGWILD,
        TIOCSERSETMULTI,
        TIOCSERSWILD,
        TIOCSETD,
        TIOCSLCKTRMIOS,
        TIOCSSERIAL,
        TIOCSSOFTCAR,
        TIOCSTI,
        VSWTC,
        VT0,
        VT1,
        VTDLY,
        XCASE,
        XTABS
    );
    attrs.put("_terminal_constants", constants);
}

fn check(rc: i32) -> Py<()> {
    if rc < 0 {
        Err(os_error(io::Error::last_os_error()))
    } else {
        Ok(())
    }
}

fn attributes(fd: i32) -> Py<libc::termios> {
    // SAFETY: tcgetattr initializes the output record on success.
    let mut state = std::mem::MaybeUninit::uninit();
    unsafe {
        check(libc::tcgetattr(fd, state.as_mut_ptr()))?;
        Ok(state.assume_init())
    }
}

fn set_attributes(fd: i32, when: i32, data: &V) -> Py<()> {
    let Some(Obj::Tuple(values)) = data.obj() else {
        return Err(ty("expected terminal attributes"));
    };
    let [input, output, control, local, ispeed, ospeed, cc] = values.as_slice() else {
        return Err(ty("expected 7 terminal attributes"));
    };
    let mut state = attributes(fd)?;
    state.c_iflag = input.as_i64()? as libc::tcflag_t;
    state.c_oflag = output.as_i64()? as libc::tcflag_t;
    state.c_cflag = control.as_i64()? as libc::tcflag_t;
    state.c_lflag = local.as_i64()? as libc::tcflag_t;
    let codes = methods::binary::bytes_data(cc)?;
    if codes.len() != state.c_cc.len() {
        return Err(ty("invalid control characters"));
    }
    state.c_cc.copy_from_slice(&codes);
    // SAFETY: all three calls use a fully initialized termios record.
    unsafe {
        check(libc::cfsetispeed(
            &mut state,
            ispeed.as_i64()? as libc::speed_t,
        ))?;
        check(libc::cfsetospeed(
            &mut state,
            ospeed.as_i64()? as libc::speed_t,
        ))?;
        check(libc::tcsetattr(fd, when, &state))
    }
}

impl Vm {
    pub(super) fn terminal(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        if name == "openpty" {
            arity(name, args, 0, 0)?;
            let (master, slave) = fork::open_pair().map_err(os_error)?;
            return Ok(V::tuple(vec![
                V::int(self.remember_file(master).into()),
                V::int(self.remember_file(slave).into()),
            ]));
        }
        let count = if name == "_terminal" { 4 } else { 1 };
        arity(name, args, count, count)?;
        let fd = self.fd_from(&args[0])?;
        if name == "device_encoding" {
            return if unsafe { libc::isatty(fd) } == 1 {
                Ok(V::str("utf-8"))
            } else {
                ok()
            };
        }
        let handle = self.file_handle(fd)?;
        let guard = handle.borrow();
        let raw = guard
            .as_ref()
            .ok_or_else(|| os_error(io::Error::from_raw_os_error(libc::EBADF)))?
            .as_raw_fd();
        if name == "ttyname" {
            let mut buf = vec![0u8; 1024];
            // SAFETY: ttyname_r writes at most buf.len() bytes including NUL.
            let rc = unsafe { libc::ttyname_r(raw, buf.as_mut_ptr().cast(), buf.len()) };
            if rc != 0 {
                return Err(os_error(io::Error::from_raw_os_error(rc)));
            }
            return Ok(V::str(codec::os_decode(
                buf.split(|b| *b == 0).next().unwrap_or_default(),
            )));
        }
        let command = args[1].as_str()?;
        let action = i32::try_from(args[2].as_i64()?)
            .map_err(|_| overflow("terminal argument too large"))?;
        // SAFETY: guard holds the file across each syscall. The only ioctl
        // commands used take a pointer to a libc::winsize of the host ABI.
        unsafe {
            match command {
                "getattr" => {
                    let t = attributes(raw)?;
                    let mut fields = [
                        t.c_iflag,
                        t.c_oflag,
                        t.c_cflag,
                        t.c_lflag,
                        libc::cfgetispeed(&t),
                        libc::cfgetospeed(&t),
                    ]
                    .map(|v| V::int(v.into()))
                    .to_vec();
                    fields.push(V::bytes(t.c_cc.to_vec()));
                    return Ok(V::list(fields));
                }
                "setattr" => set_attributes(raw, action, &args[3])?,
                "drain" => check(libc::tcdrain(raw))?,
                "sendbreak" => check(libc::tcsendbreak(raw, action))?,
                "flush" => check(libc::tcflush(raw, action))?,
                "flow" => check(libc::tcflow(raw, action))?,
                "getsize" | "setsize" => {
                    let mut size = std::mem::zeroed::<libc::winsize>();
                    check(libc::ioctl(raw, libc::TIOCGWINSZ, &mut size))?;
                    if command == "getsize" {
                        return Ok(V::tuple(vec![
                            V::int(size.ws_row.into()),
                            V::int(size.ws_col.into()),
                        ]));
                    }
                    size.ws_row =
                        u16::try_from(action).map_err(|_| overflow("window size out of range"))?;
                    size.ws_col = u16::try_from(args[3].as_i64()?)
                        .map_err(|_| overflow("window size out of range"))?;
                    check(libc::ioctl(raw, libc::TIOCSWINSZ, &size))?
                }
                _ => return Err(value_error("unknown terminal operation")),
            }
        }
        ok()
    }
}
