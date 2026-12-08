//! TraceCut's plotter output: where a job goes (a `.plt` file, a port
//! path, a printer, or a cutter on the network on its raw port) and the
//! sending,
//! on a thread of its own so a slow serial port never holds a frame.
//! The status line says how it went. Sending to a port or the network
//! needs a desktop: in a browser and on Android only the file is offered.
//! See docs/behavior/tracecut.md, Plotter Output.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// Whether this build can send to a port or over the network.
pub const CAN_SEND: bool = !(crate::files::WEB || crate::files::ANDROID);

/// The raw port network cutters and print servers listen on.
pub const RAW_PORT: u16 = 9100;

/// Where a plotter job goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Destination {
    /// A `.plt` file, saved where the user says.
    #[default]
    File,
    /// A port path: a serial or USB-serial device (`/dev/ttyUSB0`,
    /// `COM3`), already set to the cutter's speed.
    Port,
    /// A cutter on the network, `host` or `host:port` (9100 at first),
    /// sent as raw bytes over TCP.
    Network,
    /// A printer the system has (a cutter installed with its driver):
    /// the job goes through the print queue as raw data.
    Printer,
}

impl Destination {
    /// The destinations of laser programs.
    pub const ALL: [Destination; 3] = [Destination::File, Destination::Port, Destination::Network];

    /// The destinations of plotter jobs: the laser's and a printer.
    pub const PLOTTER: [Destination; 4] = [
        Destination::File,
        Destination::Port,
        Destination::Printer,
        Destination::Network,
    ];

    /// The i18n key of its name; `<key>_desc` describes it.
    pub fn key(self) -> &'static str {
        match self {
            Destination::File => "tracecut.dest_file",
            Destination::Port => "tracecut.dest_port",
            Destination::Network => "tracecut.dest_network",
            Destination::Printer => "tracecut.dest_printer",
        }
    }

    /// The destination this build can use: a file where sending is not
    /// possible.
    pub fn usable(self) -> Destination {
        if CAN_SEND {
            self
        } else {
            Destination::File
        }
    }
}

/// The speeds offered for a port, in bits a second.
pub const BAUD_RATES: [u32; 8] = [1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200];

/// The parity bit of a serial port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Parity {
    #[default]
    None,
    Even,
    Odd,
}

impl Parity {
    pub const ALL: [Parity; 3] = [Parity::None, Parity::Even, Parity::Odd];

    /// The i18n key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Parity::None => "tracecut.parity_none",
            Parity::Even => "tracecut.parity_even",
            Parity::Odd => "tracecut.parity_odd",
        }
    }
}

/// How a cutter on a serial port makes the computer wait while its
/// memory is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FlowControl {
    None,
    /// XON and XOFF characters in the data.
    XonXoff,
    /// The RTS and CTS lines, as most cutters use.
    #[default]
    RtsCts,
    /// The DTR and DSR lines: Windows only.
    DtrDsr,
}

impl FlowControl {
    /// The i18n key of its name.
    pub fn key(self) -> &'static str {
        match self {
            FlowControl::None => "tracecut.flow_none",
            FlowControl::XonXoff => "tracecut.flow_xon",
            FlowControl::RtsCts => "tracecut.flow_rts",
            FlowControl::DtrDsr => "tracecut.flow_dtr",
        }
    }

    /// The kinds this system can set: DTR/DSR only on Windows.
    pub fn offered() -> &'static [FlowControl] {
        if cfg!(windows) {
            &[
                FlowControl::None,
                FlowControl::XonXoff,
                FlowControl::RtsCts,
                FlowControl::DtrDsr,
            ]
        } else {
            &[FlowControl::None, FlowControl::XonXoff, FlowControl::RtsCts]
        }
    }
}

/// The line settings set on a port before a plotter job goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SerialSettings {
    /// Set the port's line before each job; off, the port is used as
    /// the system left it.
    pub configure: bool,
    /// One of [`BAUD_RATES`].
    pub baud: u32,
    pub parity: Parity,
    /// 7 or 8.
    pub data_bits: u8,
    /// 1 or 2.
    pub stop_bits: u8,
    pub flow: FlowControl,
}

impl Default for SerialSettings {
    fn default() -> Self {
        SerialSettings {
            configure: false,
            baud: 9600,
            parity: Parity::None,
            data_bits: 8,
            stop_bits: 1,
            flow: FlowControl::RtsCts,
        }
    }
}

impl SerialSettings {
    /// The settings with a value out of range replaced: 9600 for a
    /// speed not offered, 8 data bits unless 7, one stop bit unless 2,
    /// and no flow control for DTR/DSR where the system cannot set it.
    pub fn checked(self) -> SerialSettings {
        SerialSettings {
            baud: if BAUD_RATES.contains(&self.baud) {
                self.baud
            } else {
                9600
            },
            data_bits: if self.data_bits == 7 { 7 } else { 8 },
            stop_bits: if self.stop_bits == 2 { 2 } else { 1 },
            flow: if FlowControl::offered().contains(&self.flow) {
                self.flow
            } else {
                FlowControl::None
            },
            ..self
        }
    }
}

/// Set the line settings `s` on the open port `f`: speed, data bits,
/// parity, stop bits and flow control, the rest raw (no echo, no line
/// editing, no changes to the bytes).
#[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
pub fn configure_port(f: &std::fs::File, s: &SerialSettings) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd as _;
    let s = s.checked();
    let fd = f.as_raw_fd();
    let speed = match s.baud {
        1200 => libc::B1200,
        2400 => libc::B2400,
        4800 => libc::B4800,
        19200 => libc::B19200,
        38400 => libc::B38400,
        57600 => libc::B57600,
        115200 => libc::B115200,
        _ => libc::B9600,
    };
    // SAFETY: an all-zero termios is a valid value of this plain C
    // struct; tcgetattr fills it in before it is used.
    let mut t: libc::termios = unsafe { std::mem::zeroed() };
    // SAFETY: `f` owns this live file descriptor for the call and `t`
    // is a termios it may write.
    if unsafe { libc::tcgetattr(fd, &mut t) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `t` is a termios read from the port.
    unsafe { libc::cfmakeraw(&mut t) };
    set_line(&mut t, &s);
    // SAFETY: `t` is a valid termios and `speed` one of the system's
    // speed constants.
    if unsafe { libc::cfsetispeed(&mut t, speed) } != 0
        || unsafe { libc::cfsetospeed(&mut t, speed) } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `f` owns this live file descriptor and `t` is a valid
    // termios.
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &t) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The data bits, parity, stop bits and flow control of `s` set in the
/// termios `t`; the rest of `t` is left as it is.
#[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
fn set_line(t: &mut libc::termios, s: &SerialSettings) {
    t.c_cflag &= !(libc::CSIZE | libc::PARENB | libc::PARODD | libc::CSTOPB | libc::CRTSCTS);
    t.c_cflag |= libc::CLOCAL | libc::CREAD;
    t.c_cflag |= if s.data_bits == 7 { libc::CS7 } else { libc::CS8 };
    match s.parity {
        Parity::None => {}
        Parity::Even => t.c_cflag |= libc::PARENB,
        Parity::Odd => t.c_cflag |= libc::PARENB | libc::PARODD,
    }
    if s.stop_bits == 2 {
        t.c_cflag |= libc::CSTOPB;
    }
    t.c_iflag &= !(libc::IXON | libc::IXOFF | libc::IXANY);
    match s.flow {
        FlowControl::XonXoff => t.c_iflag |= libc::IXON | libc::IXOFF,
        FlowControl::RtsCts => t.c_cflag |= libc::CRTSCTS,
        FlowControl::None | FlowControl::DtrDsr => {}
    }
}

/// Set the line settings `s` on the open port `f`: speed, data bits,
/// parity, stop bits and flow control.
#[cfg(windows)]
pub fn configure_port(f: &std::fs::File, s: &SerialSettings) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Devices::Communication::{
        GetCommState, SetCommState, DCB, EVENPARITY, NOPARITY, ODDPARITY, ONESTOPBIT,
        TWOSTOPBITS,
    };
    let s = s.checked();
    let handle = f.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: an all-zero DCB is a valid value of this plain C struct;
    // GetCommState fills it in before it is used.
    let mut dcb: DCB = unsafe { std::mem::zeroed() };
    dcb.DCBlength = std::mem::size_of::<DCB>() as u32;
    // SAFETY: `f` owns this live handle for the call and `dcb` is a DCB
    // it may write.
    if unsafe { GetCommState(handle, &mut dcb) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    dcb.BaudRate = s.baud;
    dcb.ByteSize = s.data_bits;
    dcb.Parity = match s.parity {
        Parity::None => NOPARITY,
        Parity::Even => EVENPARITY,
        Parity::Odd => ODDPARITY,
    };
    dcb.StopBits = if s.stop_bits == 2 { TWOSTOPBITS } else { ONESTOPBIT };
    dcb._bitfield = comm_flags(s.parity, s.flow);
    // SAFETY: `f` owns this live handle and `dcb` is the port's state
    // with the new settings.
    if unsafe { SetCommState(handle, &dcb) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The flag bits of a Windows DCB for `parity` and `flow`: binary mode,
/// the parity check, the CTS or DSR wait, XON/XOFF both ways, and the
/// DTR and RTS lines on or run by the handshake.
#[cfg(any(windows, test))]
fn comm_flags(parity: Parity, flow: FlowControl) -> u32 {
    const BINARY: u32 = 1;
    const PARITY: u32 = 1 << 1;
    const OUTX_CTS: u32 = 1 << 2;
    const OUTX_DSR: u32 = 1 << 3;
    const DTR_ON: u32 = 1 << 4;
    const DTR_HANDSHAKE: u32 = 2 << 4;
    const OUT_X: u32 = 1 << 8;
    const IN_X: u32 = 1 << 9;
    const RTS_ON: u32 = 1 << 12;
    const RTS_HANDSHAKE: u32 = 2 << 12;
    let mut bits = BINARY;
    if parity != Parity::None {
        bits |= PARITY;
    }
    bits |= match flow {
        FlowControl::None => DTR_ON | RTS_ON,
        FlowControl::XonXoff => DTR_ON | RTS_ON | OUT_X | IN_X,
        FlowControl::RtsCts => DTR_ON | OUTX_CTS | RTS_HANDSHAKE,
        FlowControl::DtrDsr => OUTX_DSR | DTR_HANDSHAKE | RTS_ON,
    };
    bits
}

/// Where a port's line cannot be set: say so.
#[cfg(not(any(unix, windows, target_arch = "wasm32", target_os = "android")))]
pub fn configure_port(_f: &std::fs::File, _s: &SerialSettings) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// Write `bytes` to the port at `path`, first setting its line to
/// `serial` when that asks for it.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn write_port(path: &str, bytes: &[u8], serial: Option<&SerialSettings>) -> std::io::Result<()> {
    use std::io::Write as _;
    match serial.filter(|s| s.configure) {
        None => crate::files::write_device(path, bytes),
        Some(s) => {
            let mut f = crate::files::open_device(path)?;
            configure_port(&f, s)?;
            f.write_all(bytes)?;
            f.flush()
        }
    }
}

/// Send `bytes` to the printer `name` as raw data, so the cutter gets
/// the job as it is: through the print spooler on Windows.
#[cfg(windows)]
pub fn write_printer(name: &str, bytes: &[u8]) -> std::io::Result<()> {
    use windows_sys::Win32::Graphics::Printing::{
        ClosePrinter, EndDocPrinter, EndPagePrinter, OpenPrinterW, StartDocPrinterW,
        StartPagePrinter, WritePrinter, DOC_INFO_1W,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let printer = wide(name);
    let mut doc = wide("TraceCut");
    let mut raw = wide("RAW");
    // SAFETY: a zeroed handle is the null handle OpenPrinterW replaces.
    let mut handle = unsafe { std::mem::zeroed() };
    // SAFETY: `printer` is a NUL-terminated UTF-16 name and `handle` a
    // handle it may write; no defaults are passed.
    if unsafe { OpenPrinterW(printer.as_ptr(), &mut handle, std::ptr::null()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let info = DOC_INFO_1W {
        pDocName: doc.as_mut_ptr(),
        pOutputFile: std::ptr::null_mut(),
        pDatatype: raw.as_mut_ptr(),
    };
    // SAFETY: `handle` is the open printer and `info` lives for the call,
    // its strings NUL-terminated.
    let result = if unsafe { StartDocPrinterW(handle, 1, std::ptr::addr_of!(info).cast()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        // SAFETY: a document is open on `handle`.
        unsafe { StartPagePrinter(handle) };
        let mut sent = 0;
        let mut written = Ok(());
        while sent < bytes.len() {
            let chunk = &bytes[sent..bytes.len().min(sent + 65536)];
            let mut n = 0u32;
            // SAFETY: `chunk` is readable for its length and `n` a count
            // the call may write.
            let ok = unsafe { WritePrinter(handle, chunk.as_ptr().cast(), chunk.len() as u32, &mut n) };
            if ok == 0 || n == 0 {
                written = Err(std::io::Error::last_os_error());
                break;
            }
            sent += n as usize;
        }
        // SAFETY: the page and the document opened above end here.
        unsafe {
            EndPagePrinter(handle);
            EndDocPrinter(handle);
        }
        written
    };
    // SAFETY: `handle` was opened above and is closed once.
    unsafe { ClosePrinter(handle) };
    result
}

/// Send `bytes` to the printer `name` as raw data, so the cutter gets
/// the job as it is: with `lp -o raw` on Linux and macOS.
#[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
pub fn write_printer(name: &str, bytes: &[u8]) -> std::io::Result<()> {
    write_raw(lp_command(name), bytes)
}

/// The `lp` command that queues raw data for the printer `name`.
#[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
fn lp_command(name: &str) -> std::process::Command {
    let mut c = std::process::Command::new("lp");
    c.args(["-d", name, "-o", "raw", "-t", "TraceCut"]);
    c
}

/// Run `command` with `bytes` on its standard input; its error output
/// is the error when it fails.
#[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
fn write_raw(mut command: std::process::Command, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bytes)?;
    }
    let out = child.wait_with_output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

/// Where there are no printers to send to: say so.
#[cfg(not(any(unix, windows, target_arch = "wasm32", target_os = "android")))]
pub fn write_printer(_name: &str, _bytes: &[u8]) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// The names of the system's printers, looked up once on a thread of its
/// own (it can take seconds); None until they are known, and `ctx` is
/// asked to draw again then.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn printer_names(ctx: Option<&egui::Context>) -> Option<Vec<String>> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static NAMES: Mutex<Option<Vec<String>>> = Mutex::new(None);
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !ASKED.swap(true, Ordering::SeqCst) {
        let ctx = ctx.cloned();
        std::thread::spawn(move || {
            let names = crate::printers::system_printers()
                .into_iter()
                .map(|p| p.name)
                .collect();
            if let Ok(mut n) = NAMES.lock() {
                *n = Some(names);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }
    NAMES.lock().ok().and_then(|n| n.clone())
}

/// No printers in a browser or on Android.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn printer_names(_ctx: Option<&egui::Context>) -> Option<Vec<String>> {
    Some(Vec::new())
}

/// The default port path of this system.
pub fn default_port() -> String {
    if cfg!(windows) {
        "COM1".into()
    } else if cfg!(target_os = "macos") {
        "/dev/cu.usbserial".into()
    } else {
        "/dev/ttyUSB0".into()
    }
}

/// `host` or `host:port` split into its host and port (9100 when none
/// is given). An IPv6 address goes in brackets with a port
/// (`[fe80::1]:9100`). `None` when there is no host or the port is not
/// a number.
pub fn host_port(text: &str) -> Option<(String, u16)> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(rest) = t.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if after.is_empty() => RAW_PORT,
            None => return None,
        };
        return (!host.is_empty()).then(|| (host.to_string(), port));
    }
    match t.rsplit_once(':') {
        // More than one colon and no brackets: a bare IPv6 address.
        Some((h, _)) if h.contains(':') => Some((t.to_string(), RAW_PORT)),
        Some((h, p)) => {
            let port = p.parse().ok()?;
            (!h.is_empty()).then(|| (h.to_string(), port))
        }
        None => Some((t.to_string(), RAW_PORT)),
    }
}

/// Send `bytes` to a cutter at `host[:port]` as raw TCP.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn send_network(target: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::net::ToSocketAddrs as _;
    let (host, port) = host_port(target)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no host given"))?;
    // How long a connection may take to open.
    let timeout = std::time::Duration::from_secs(5);
    let mut last = None;
    for addr in (host.as_str(), port).to_socket_addrs()? {
        match std::net::TcpStream::connect_timeout(&addr, timeout) {
            Ok(mut s) => {
                s.set_write_timeout(Some(std::time::Duration::from_secs(60)))?;
                s.write_all(bytes)?;
                s.flush()?;
                let _ = s.shutdown(std::net::Shutdown::Write);
                return Ok(());
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "the host has no address")
    }))
}

/// Messages of finished sends, for the status line.
static FINISHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Send `bytes` to `dest` (`target` the port path or the host) on a
/// thread of its own, a port first set to `serial` when that asks for
/// it; the status line tells the result on a later frame (see [`poll`]).
/// `ctx` is asked to draw again when it is done.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn start(
    dest: Destination,
    target: String,
    bytes: Vec<u8>,
    serial: Option<SerialSettings>,
    ctx: Option<egui::Context>,
) {
    std::thread::spawn(move || {
        let msg = send(dest, &target, &bytes, serial.as_ref());
        if let Ok(mut f) = FINISHED.lock() {
            f.push(msg);
        }
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    });
}

/// Send `bytes` to `dest` now, a port first set to `serial` when that
/// asks for it, and say how it went.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn send(
    dest: Destination,
    target: &str,
    bytes: &[u8],
    serial: Option<&SerialSettings>,
) -> String {
    let result = match dest {
        Destination::Port => write_port(target, bytes, serial),
        Destination::Network => send_network(target, bytes),
        Destination::Printer => write_printer(target, bytes),
        Destination::File => Ok(()),
    };
    match result {
        Ok(()) => crate::i18n::trf(
            "tracecut.sent",
            &[("n", &bytes.len().to_string()), ("to", target)],
        ),
        Err(e) => crate::i18n::trf(
            "tracecut.send_failed",
            &[("to", target), ("e", &e.to_string())],
        ),
    }
}

/// How long a controller may take to answer one line before the send
/// gives up (a full planner holds the `ok` until a move finishes).
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub const LINE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Send a G-code program a line at a time over `to`, waiting after each
/// for the controller's `ok` read from `answers` (GRBL and Marlin buffer
/// only a few lines). Comments and blank lines are left out. An `error`,
/// `ALARM` or `!!` answer, a closed connection or no answer (a read that
/// times out) stops the send: `M5` goes out so the beam is off, and the
/// error names the line. Returns the lines sent.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn stream_lines(
    to: &mut dyn std::io::Write,
    answers: &mut dyn std::io::BufRead,
    gcode: &str,
) -> std::io::Result<usize> {
    let mut sent = 0;
    let mut answer = String::new();
    for (n, raw) in gcode.lines().enumerate() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        to.write_all(line.as_bytes())?;
        to.write_all(b"\n")?;
        to.flush()?;
        let fail = |what: &str| std::io::Error::other(format!("line {}: {what}", n + 1));
        loop {
            answer.clear();
            match answers.read_line(&mut answer) {
                Ok(0) => return Err(fail("the connection closed")),
                Ok(_) => {
                    let a = answer.trim().to_ascii_lowercase();
                    if a.starts_with("ok") {
                        break;
                    }
                    if a.starts_with("error") || a.starts_with("alarm") || a.starts_with("!!") {
                        let _ = to.write_all(b"M5\n");
                        let _ = to.flush();
                        return Err(fail(&a));
                    }
                    // Status reports, echoes and messages: keep waiting.
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    let _ = to.write_all(b"M5\n");
                    let _ = to.flush();
                    return Err(fail("no answer"));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        sent += 1;
    }
    Ok(sent)
}

/// Send a G-code program to a port or the network a line at a time
/// (see [`stream_lines`]) on a thread of its own; the status line tells
/// the result on a later frame.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn start_gcode(dest: Destination, target: String, gcode: String, ctx: Option<egui::Context>) {
    std::thread::spawn(move || {
        let msg = send_gcode(dest, &target, &gcode);
        if let Ok(mut f) = FINISHED.lock() {
            f.push(msg);
        }
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    });
}

/// Send a G-code program line by line now and say how it went.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn send_gcode(dest: Destination, target: &str, gcode: &str) -> String {
    let result = match dest {
        // A port has no read timeout: the send waits for each answer.
        Destination::Port => crate::files::open_device(target).and_then(|f| {
            let mut answers = std::io::BufReader::new(f.try_clone()?);
            let mut f = f;
            stream_lines(&mut f, &mut answers, gcode)
        }),
        Destination::Network => connect(target).and_then(|s| {
            s.set_read_timeout(Some(LINE_TIMEOUT))?;
            let mut answers = std::io::BufReader::new(s.try_clone()?);
            let mut s = s;
            let sent = stream_lines(&mut s, &mut answers, gcode);
            let _ = s.shutdown(std::net::Shutdown::Both);
            sent
        }),
        // Laser programs are not printed.
        Destination::Printer => Err(std::io::ErrorKind::Unsupported.into()),
        Destination::File => Ok(0),
    };
    match result {
        Ok(n) => crate::i18n::trf(
            "tracecut.laser_sent",
            &[("n", &n.to_string()), ("to", target)],
        ),
        Err(e) => crate::i18n::trf(
            "tracecut.send_failed",
            &[("to", target), ("e", &e.to_string())],
        ),
    }
}

/// Open a connection to `host[:port]`.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn connect(target: &str) -> std::io::Result<std::net::TcpStream> {
    use std::net::ToSocketAddrs as _;
    let (host, port) = host_port(target)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no host given"))?;
    let timeout = std::time::Duration::from_secs(5);
    let mut last = None;
    for addr in (host.as_str(), port).to_socket_addrs()? {
        match std::net::TcpStream::connect_timeout(&addr, timeout) {
            Ok(s) => {
                s.set_write_timeout(Some(std::time::Duration::from_secs(60)))?;
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "the host has no address")
    }))
}

/// Where sending is not possible: say so.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn start_gcode(_dest: Destination, _target: String, _gcode: String, _ctx: Option<egui::Context>) {
    if let Ok(mut f) = FINISHED.lock() {
        f.push(crate::i18n::tr("tracecut.send_unavailable"));
    }
}

/// Where sending is not possible: say so.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub fn start(
    _dest: Destination,
    _target: String,
    _bytes: Vec<u8>,
    _serial: Option<SerialSettings>,
    _ctx: Option<egui::Context>,
) {
    if let Ok(mut f) = FINISHED.lock() {
        f.push(crate::i18n::tr("tracecut.send_unavailable"));
    }
}

/// Put the message of a finished send on the status line.
pub fn poll(app: &mut crate::app::App) {
    let Ok(mut f) = FINISHED.try_lock() else {
        return;
    };
    let last = f.pop();
    f.clear();
    if let Some(last) = last {
        app.status = last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller on the network that answers each line with `ok`, or
    /// with `error:2` at the line `fail_at` (counting from 1).
    fn controller(fail_at: Option<usize>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let to = format!("127.0.0.1:{}", listener.local_addr().expect("addr").port());
        let got = std::thread::spawn(move || {
            let (s, _) = listener.accept().expect("accept");
            let mut w = s.try_clone().expect("clone");
            let mut lines = Vec::new();
            for l in std::io::BufReader::new(s).lines() {
                let Ok(l) = l else { break };
                lines.push(l);
                let answer = if Some(lines.len()) == fail_at {
                    "error:2\n"
                } else {
                    "<Idle|MPos:0,0,0>\nok\n"
                };
                if w.write_all(answer.as_bytes()).is_err() {
                    break;
                }
            }
            lines
        });
        (to, got)
    }

    #[test]
    fn gcode_goes_a_line_at_a_time_without_comments() {
        let (to, got) = controller(None);
        let msg = send_gcode(
            Destination::Network,
            &to,
            "; job\nG21\n\nG1 X1 Y2 S10 F600 ; burn\nM5\n",
        );
        assert!(msg.contains('3'), "{msg}");
        assert_eq!(got.join().expect("join"), vec!["G21", "G1 X1 Y2 S10 F600", "M5"]);
    }

    #[test]
    fn an_error_answer_stops_the_send_and_turns_the_beam_off() {
        let (to, got) = controller(Some(2));
        let msg = send_gcode(Destination::Network, &to, "G21\nG1 X1\nG1 X2\n");
        assert!(msg.contains("line 2"), "{msg}");
        let lines = got.join().expect("join");
        assert_eq!(lines, vec!["G21", "G1 X1", "M5"]);
    }

    #[test]
    fn hosts_and_ports() {
        assert_eq!(host_port("cutter"), Some(("cutter".into(), 9100)));
        assert_eq!(
            host_port(" 192.168.1.20:9101 "),
            Some(("192.168.1.20".into(), 9101))
        );
        assert_eq!(host_port("[fe80::1]:9100"), Some(("fe80::1".into(), 9100)));
        assert_eq!(host_port("[fe80::1]"), Some(("fe80::1".into(), 9100)));
        assert_eq!(host_port("fe80::1"), Some(("fe80::1".into(), 9100)));
        assert_eq!(host_port(""), None);
        assert_eq!(host_port("cutter:port"), None);
        assert_eq!(host_port(":9100"), None);
        assert_eq!(host_port("[]:9100"), None);
    }

    #[test]
    fn a_job_reaches_a_listener_on_the_network() {
        use std::io::Read as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let port = listener.local_addr().expect("addr").port();
        let got = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().expect("accept");
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).expect("read");
            buf
        });
        send_network(&format!("127.0.0.1:{port}"), b"IN;PU0,0;").expect("send");
        assert_eq!(got.join().expect("join"), b"IN;PU0,0;");
    }

    #[test]
    fn the_plotter_offers_a_printer_and_the_laser_does_not() {
        assert!(Destination::PLOTTER.contains(&Destination::Printer));
        assert!(!Destination::ALL.contains(&Destination::Printer));
        for d in Destination::ALL {
            assert!(Destination::PLOTTER.contains(&d));
        }
        let s = crate::tracecut_cut::PlotterSettings {
            destination: Destination::Printer,
            printer: "  Cutter  ".to_string(),
            ..Default::default()
        };
        let expected = if CAN_SEND { "Cutter" } else { "" };
        assert_eq!(s.target(), expected);
    }

    #[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
    #[test]
    fn a_printer_job_is_queued_raw_with_lp() {
        let c = lp_command("Vinyl Cutter");
        assert_eq!(c.get_program(), "lp");
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-d", "Vinyl Cutter", "-o", "raw", "-t", "TraceCut"]);
    }

    #[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
    #[test]
    fn raw_data_reaches_the_queue_unchanged_and_a_refusal_is_the_error() {
        let dir = std::env::temp_dir().join(format!(
            "tracedraw-tracecut-printer-{}",
            crate::recovery::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let got = dir.join("queued");
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg("cat > \"$0\"").arg(&got);
        write_raw(c, b"IN;PU0,0;\nPD10,10;\n").expect("queued");
        assert_eq!(std::fs::read(&got).expect("read"), b"IN;PU0,0;\nPD10,10;\n");

        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg("cat > /dev/null; echo 'unknown printer' >&2; exit 1");
        let e = write_raw(c, b"IN;").expect_err("refused");
        assert_eq!(e.to_string(), "unknown printer");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_printer_windows_does_not_have_fails_before_sending() {
        assert!(write_printer("TraceDraw test: no such printer", b"IN;").is_err());
    }

    #[test]
    fn plotter_settings_saved_before_the_line_settings_load_with_them_off() {
        let s: crate::tracecut_cut::PlotterSettings =
            serde_json::from_str(r#"{"port":"COM3"}"#).expect("load");
        assert_eq!(s.port, "COM3");
        assert_eq!(s.serial, SerialSettings::default());
        assert!(!s.serial.configure);
    }

    #[test]
    fn line_settings_out_of_range_are_replaced() {
        let s = SerialSettings {
            baud: 12345,
            data_bits: 5,
            stop_bits: 3,
            ..SerialSettings::default()
        }
        .checked();
        assert_eq!((s.baud, s.data_bits, s.stop_bits), (9600, 8, 1));
        let s = SerialSettings {
            baud: 38400,
            data_bits: 7,
            stop_bits: 2,
            ..SerialSettings::default()
        }
        .checked();
        assert_eq!((s.baud, s.data_bits, s.stop_bits), (38400, 7, 2));
        let dtr = SerialSettings {
            flow: FlowControl::DtrDsr,
            ..SerialSettings::default()
        }
        .checked();
        let expected = if cfg!(windows) {
            FlowControl::DtrDsr
        } else {
            FlowControl::None
        };
        assert_eq!(dtr.flow, expected);
    }

    #[test]
    fn windows_line_flags_for_each_flow_control() {
        let bits = |f: u32, shift: u32| (f >> shift) & 3;
        // RTS/CTS: binary, waits for CTS, RTS run by the handshake, DTR on.
        let f = comm_flags(Parity::None, FlowControl::RtsCts);
        assert_eq!(f & 1, 1);
        assert_ne!(f & (1 << 2), 0);
        assert_eq!(bits(f, 12), 2);
        assert_eq!(bits(f, 4), 1);
        assert_eq!(f & (3 << 8), 0);
        assert_eq!(f & (1 << 1), 0);
        // XON/XOFF both ways, with the parity check.
        let f = comm_flags(Parity::Even, FlowControl::XonXoff);
        assert_ne!(f & (1 << 1), 0);
        assert_eq!(f & (3 << 8), 3 << 8);
        assert_eq!(f & (3 << 2), 0);
        // DTR/DSR: waits for DSR, DTR run by the handshake, RTS on.
        let f = comm_flags(Parity::None, FlowControl::DtrDsr);
        assert_ne!(f & (1 << 3), 0);
        assert_eq!(bits(f, 4), 2);
        assert_eq!(bits(f, 12), 1);
        // None: both lines simply on.
        assert_eq!(comm_flags(Parity::None, FlowControl::None), 1 | 1 << 4 | 1 << 12);
    }

    #[cfg(unix)]
    #[test]
    fn a_plain_file_refuses_line_settings_before_anything_is_written() {
        let dir = std::env::temp_dir().join(format!(
            "tracedraw-tracecut-line-{}",
            crate::recovery::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let dev = dir.join("tty");
        std::fs::write(&dev, b"").expect("device");
        let path = dev.to_string_lossy().to_string();
        let on = SerialSettings {
            configure: true,
            ..SerialSettings::default()
        };
        assert!(write_port(&path, b"IN;", Some(&on)).is_err());
        assert_eq!(std::fs::read(&dev).expect("read"), b"");
        // Off, the bytes go out to the port as it is.
        write_port(&path, b"IN;", Some(&SerialSettings::default())).expect("write");
        assert_eq!(std::fs::read(&dev).expect("read"), b"IN;");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pseudo-terminal: its master end and the path of its port end.
    #[cfg(target_os = "linux")]
    fn pty() -> (std::fs::File, String) {
        use std::os::unix::io::FromRawFd as _;
        // SAFETY: plain libc calls on a new descriptor this test owns;
        // `name` is a buffer of the length given.
        unsafe {
            let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(m >= 0, "posix_openpt");
            assert_eq!(libc::grantpt(m), 0);
            assert_eq!(libc::unlockpt(m), 0);
            let mut name = [0 as libc::c_char; 128];
            assert_eq!(libc::ptsname_r(m, name.as_mut_ptr(), name.len()), 0);
            let path = std::ffi::CStr::from_ptr(name.as_ptr())
                .to_string_lossy()
                .into_owned();
            (std::fs::File::from_raw_fd(m), path)
        }
    }

    /// The line settings a port has now.
    #[cfg(target_os = "linux")]
    fn line_of(port: &std::fs::File) -> libc::termios {
        use std::os::unix::io::AsRawFd as _;
        // SAFETY: a zeroed termios filled in by tcgetattr; `port` owns
        // its live descriptor.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::tcgetattr(port.as_raw_fd(), &mut t) }, 0);
        t
    }

    #[cfg(all(unix, not(any(target_arch = "wasm32", target_os = "android"))))]
    #[test]
    fn termios_flags_for_each_line_setting() {
        // SAFETY: an all-zero termios is a valid value of this C struct.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        t.c_iflag = libc::IXANY;
        set_line(
            &mut t,
            &SerialSettings {
                configure: true,
                baud: 38400,
                parity: Parity::Even,
                data_bits: 7,
                stop_bits: 2,
                flow: FlowControl::RtsCts,
            },
        );
        assert_eq!(t.c_cflag & libc::CSIZE, libc::CS7);
        assert_eq!(t.c_cflag & (libc::PARENB | libc::PARODD), libc::PARENB);
        assert_ne!(t.c_cflag & libc::CSTOPB, 0);
        assert_ne!(t.c_cflag & libc::CRTSCTS, 0);
        assert_eq!(t.c_cflag & (libc::CLOCAL | libc::CREAD), libc::CLOCAL | libc::CREAD);
        assert_eq!(t.c_iflag & (libc::IXON | libc::IXOFF | libc::IXANY), 0);

        set_line(
            &mut t,
            &SerialSettings {
                configure: true,
                baud: 9600,
                parity: Parity::Odd,
                data_bits: 8,
                stop_bits: 1,
                flow: FlowControl::XonXoff,
            },
        );
        assert_eq!(t.c_cflag & libc::CSIZE, libc::CS8);
        assert_eq!(t.c_cflag & (libc::PARENB | libc::PARODD), libc::PARENB | libc::PARODD);
        assert_eq!(t.c_cflag & libc::CSTOPB, 0);
        assert_eq!(t.c_cflag & libc::CRTSCTS, 0);
        assert_eq!(t.c_iflag & (libc::IXON | libc::IXOFF), libc::IXON | libc::IXOFF);

        set_line(&mut t, &SerialSettings::default());
        assert_eq!(t.c_cflag & libc::CSIZE, libc::CS8);
        assert_eq!(t.c_cflag & libc::PARENB, 0);
        assert_eq!(t.c_iflag & (libc::IXON | libc::IXOFF), 0);
    }

    /// A port set through the system: the pseudo-terminal keeps the speed,
    /// the stop bits and the flow control (it always reads 8 data bits and
    /// no parity, so those are checked by the test above).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_port_gets_its_speed_parity_and_flow_control() {
        let (_master, path) = pty();
        let port = crate::files::open_device(&path).expect("open");
        let s = SerialSettings {
            configure: true,
            baud: 38400,
            parity: Parity::Even,
            data_bits: 7,
            stop_bits: 2,
            flow: FlowControl::RtsCts,
        };
        configure_port(&port, &s).expect("configure");
        let t = line_of(&port);
        // SAFETY: `t` is a termios read from the port.
        assert_eq!(unsafe { libc::cfgetospeed(&t) }, libc::B38400);
        assert_ne!(t.c_cflag & libc::CSTOPB, 0);
        assert_ne!(t.c_cflag & libc::CRTSCTS, 0);
        assert_eq!(t.c_iflag & (libc::IXON | libc::IXOFF), 0);

        let s = SerialSettings {
            baud: 9600,
            parity: Parity::Odd,
            data_bits: 8,
            stop_bits: 1,
            flow: FlowControl::XonXoff,
            ..s
        };
        configure_port(&port, &s).expect("configure");
        let t = line_of(&port);
        // SAFETY: `t` is a termios read from the port.
        assert_eq!(unsafe { libc::cfgetospeed(&t) }, libc::B9600);
        assert_eq!(t.c_cflag & libc::CSTOPB, 0);
        assert_eq!(t.c_cflag & libc::CRTSCTS, 0);
        assert_eq!(t.c_iflag & (libc::IXON | libc::IXOFF), libc::IXON | libc::IXOFF);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_job_reaches_a_port_set_raw_unchanged() {
        use std::io::Read as _;
        let (mut master, path) = pty();
        let s = SerialSettings {
            configure: true,
            flow: FlowControl::None,
            ..SerialSettings::default()
        };
        write_port(&path, b"IN;PU0,0;\nPD10,10;\n", Some(&s)).expect("send");
        let mut got = Vec::new();
        let mut buf = [0u8; 64];
        while got.len() < 20 {
            match master.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        // Raw: no carriage returns added to the line ends.
        assert_eq!(got, b"IN;PU0,0;\nPD10,10;\n");
    }

    #[test]
    fn a_job_reaches_a_port_path_and_a_missing_one_fails() {
        let dir = std::env::temp_dir().join(format!(
            "tracedraw-tracecut-port-{}",
            crate::recovery::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let dev = dir.join("tty");
        // The device must exist: nothing is created.
        let missing = dev.to_string_lossy().to_string();
        assert!(crate::files::write_device(&missing, b"x").is_err());
        assert!(!dev.exists());
        std::fs::write(&dev, b"").expect("device");
        crate::files::write_device(&missing, b"IN;").expect("write");
        assert_eq!(std::fs::read(&dev).expect("read"), b"IN;");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_send_says_how_it_went() {
        // Nothing listens on port 1.
        let failed = send(Destination::Network, "127.0.0.1:1", b"IN;", None);
        assert!(failed.contains("127.0.0.1:1"), "{failed}");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let to = format!("127.0.0.1:{}", listener.local_addr().expect("addr").port());
        let got = std::thread::spawn(move || {
            use std::io::Read as _;
            let (mut s, _) = listener.accept().expect("accept");
            let mut buf = Vec::new();
            s.read_to_end(&mut buf).expect("read");
            buf
        });
        let ok = send(Destination::Network, &to, b"IN;", None);
        assert_eq!(got.join().expect("join"), b"IN;");
        assert_ne!(ok, failed);
        assert!(ok.contains('3'), "{ok}");
    }
}
