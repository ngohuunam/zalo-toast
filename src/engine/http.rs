//! Minimal HTTP/1.1 client written for this engine, mirroring the Go
//! build's transport contract exactly where it matters:
//!
//! - no proxy is ever consulted (the environment proxy must not see the
//!   token), no redirects are followed, no cookies exist;
//! - connect timeout 15 s, response-header timeout 20 s, callers bound
//!   whole non-streaming exchanges with their own deadline;
//! - body reads poll on a 250 ms socket timeout so a blocked read
//!   notices session closure promptly; closing a session also shuts
//!   every live socket down, interrupting any read in flight.
//!
//! TLS is rustls with the webpki root store. Only HTTP/1.1 is spoken.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{failure, Error};

pub const POLL: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HEADER_TIMEOUT: Duration = Duration::from_secs(20);

/// Flow control outcomes shared by the header/body readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowErr {
    /// The session was closed while blocked.
    Cancelled,
    /// A transport failure (refused, reset, TLS, DNS, ...).
    Network,
    /// The peer ended the stream.
    Eof,
    /// The caller's deadline passed.
    Deadline,
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Stream {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(out),
            Stream::Tls(s) => s.read(out),
        }
    }
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(data),
            Stream::Tls(s) => s.write(data),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

/// Registry of live sockets so `Client::close` can interrupt every
/// in-flight exchange (the Go client achieved this with contexts).
struct Registry {
    closed: AtomicBool,
    sockets: Mutex<Vec<(u64, TcpStream)>>,
    next_key: AtomicU64,
}

impl Registry {
    fn register(&self, sock: &TcpStream) -> u64 {
        let key = self.next_key.fetch_add(1, Ordering::SeqCst);
        if let Ok(clone) = sock.try_clone() {
            self.sockets.lock().unwrap().push((key, clone));
        }
        key
    }
    fn unregister(&self, key: u64) {
        self.sockets.lock().unwrap().retain(|(k, _)| *k != key);
    }
    fn close_all(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let socks: Vec<TcpStream> = self
            .sockets
            .lock()
            .unwrap()
            .drain(..)
            .map(|(_, s)| s)
            .collect();
        for s in socks {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

/// One live connection: the stream plus a small read buffer above it.
struct Conn {
    stream: Stream,
    buf: Vec<u8>,
    pos: usize,
    end: usize,
    registry: Arc<Registry>,
    key: u64,
    github: bool,
    read_failure: Option<(&'static str, std::io::ErrorKind)>,
}

/// Only fixed stage labels and ErrorKind are displayed: never raw errors,
/// URLs, signed query strings, request headers, or response bodies.
fn transport_error(github: bool, stage: &str, kind: std::io::ErrorKind) -> Error {
    if github {
        let mut error = failure(
            "UPDATE_TRANSPORT",
            &format!("Cannot reach GitHub: {stage} ({kind:?})."),
        );
        error.transient = true;
        error
    } else {
        super::network_error()
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.registry.unregister(self.key);
    }
}

impl Conn {
    fn flow_error(&self, stage: &'static str, flow: FlowErr) -> Error {
        let (read_stage, kind) = self.read_failure.unwrap_or((
            stage,
            match flow {
                FlowErr::Deadline => std::io::ErrorKind::TimedOut,
                FlowErr::Eof => std::io::ErrorKind::UnexpectedEof,
                FlowErr::Cancelled => std::io::ErrorKind::Interrupted,
                FlowErr::Network => std::io::ErrorKind::InvalidData,
            },
        ));
        transport_error(
            self.github,
            if read_stage == "TLS/read" {
                read_stage
            } else {
                stage
            },
            kind,
        )
    }

    /// Read once from the socket into the buffer. An idle poll slice
    /// (socket timeout with no data) returns Ok with an empty buffer;
    /// callers simply retry until their deadline or a cancellation.
    fn fill(&mut self, deadline: Instant) -> Result<(), FlowErr> {
        if self.pos < self.end {
            return Ok(());
        }
        if self.registry.is_closed() {
            return Err(FlowErr::Cancelled);
        }
        if self.buf.len() < 16 << 10 {
            self.buf.resize(16 << 10, 0);
        }
        match self.stream.read(&mut self.buf) {
            Ok(0) => Err(FlowErr::Eof),
            Ok(n) => {
                self.pos = 0;
                self.end = n;
                Ok(())
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if self.registry.is_closed() {
                    Err(FlowErr::Cancelled)
                } else if Instant::now() >= deadline {
                    Err(FlowErr::Deadline)
                } else {
                    self.pos = 0;
                    self.end = 0;
                    Ok(())
                }
            }
            Err(e) => {
                let tls_error = e
                    .get_ref()
                    .is_some_and(|source| source.is::<rustls::Error>());
                self.read_failure = Some((if tls_error { "TLS/read" } else { "read" }, e.kind()));
                if self.registry.is_closed() {
                    Err(FlowErr::Cancelled)
                } else {
                    Err(FlowErr::Network)
                }
            }
        }
    }

    fn read_byte(&mut self, deadline: Instant) -> Result<u8, FlowErr> {
        loop {
            if self.pos < self.end {
                let b = self.buf[self.pos];
                self.pos += 1;
                return Ok(b);
            }
            self.fill(deadline)?;
        }
    }

    /// Read one CRLF/LF-terminated line (terminator stripped). Used for
    /// the status line, headers and chunk sizes.
    fn read_line(&mut self, deadline: Instant, limit: usize) -> Result<Vec<u8>, FlowErr> {
        let mut line = Vec::new();
        loop {
            let b = self.read_byte(deadline)?;
            if b == b'\n' {
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(line);
            }
            line.push(b);
            if line.len() > limit {
                return Err(FlowErr::Network);
            }
        }
    }

    fn read_into(&mut self, deadline: Instant, out: &mut [u8]) -> Result<usize, FlowErr> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.pos < self.end {
                let n = (self.end - self.pos).min(out.len());
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            self.fill(deadline)?;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    Length(u64),
    Chunked,
    TillEof,
    Empty,
}

/// A response body as a byte source. `pump` returns the next chunk of
/// decoded body bytes; `FlowErr::Eof` means the body is complete.
pub struct BodySource {
    conn: Conn,
    framing: Framing,
    chunk_left: u64,
    chunk_state: u8, // 0 = size line, 1 = data, 2 = trailer lines
    done: bool,
}

impl BodySource {
    pub fn pump(&mut self, deadline: Instant, out: &mut [u8]) -> Result<usize, FlowErr> {
        if self.done || out.is_empty() {
            return Err(FlowErr::Eof);
        }
        match self.framing {
            Framing::Empty => {
                self.done = true;
                Err(FlowErr::Eof)
            }
            Framing::Length(0) => {
                self.done = true;
                Err(FlowErr::Eof)
            }
            Framing::Length(left) => {
                let want = left.min(out.len() as u64) as usize;
                match self.conn.read_into(deadline, &mut out[..want]) {
                    Ok(n) => {
                        self.framing = Framing::Length(left - n as u64);
                        Ok(n)
                    }
                    Err(FlowErr::Eof) => {
                        self.done = true;
                        self.conn.read_failure =
                            Some(("read/body", std::io::ErrorKind::UnexpectedEof));
                        Err(FlowErr::Network) // truncated body
                    }
                    Err(e) => Err(e),
                }
            }
            Framing::TillEof => match self.conn.read_into(deadline, out) {
                Ok(n) => Ok(n),
                Err(FlowErr::Eof) => {
                    self.done = true;
                    Err(FlowErr::Eof)
                }
                Err(e) => Err(e),
            },
            Framing::Chunked => self.pump_chunked(deadline, out),
        }
    }

    fn pump_chunked(&mut self, deadline: Instant, out: &mut [u8]) -> Result<usize, FlowErr> {
        loop {
            match self.chunk_state {
                0 => {
                    let line = self.conn.read_line(deadline, 8192)?;
                    let text = String::from_utf8_lossy(&line);
                    let size_str = text.split(';').next().unwrap_or("").trim();
                    let size = u64::from_str_radix(size_str, 16).map_err(|_| FlowErr::Network)?;
                    if size == 0 {
                        self.chunk_state = 2;
                    } else {
                        self.chunk_left = size;
                        self.chunk_state = 1;
                    }
                }
                1 => {
                    let want = self.chunk_left.min(out.len() as u64) as usize;
                    let n = self.conn.read_into(deadline, &mut out[..want])?;
                    self.chunk_left -= n as u64;
                    if self.chunk_left == 0 {
                        // Consume the chunk's trailing CRLF.
                        let mut crlf = [0u8; 2];
                        let mut got = 0;
                        while got < 2 {
                            match self.conn.read_into(deadline, &mut crlf[got..2]) {
                                Ok(m) => got += m,
                                Err(FlowErr::Eof) => return Err(FlowErr::Network),
                                Err(e) => return Err(e),
                            }
                        }
                        self.chunk_state = 0;
                    }
                    return Ok(n);
                }
                _ => {
                    // Trailer lines until an empty line ends the body.
                    let line = self.conn.read_line(deadline, 8192)?;
                    if line.is_empty() {
                        self.done = true;
                        return Err(FlowErr::Eof);
                    }
                }
            }
        }
    }
}

pub struct ResponseHead {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

impl ResponseHead {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub struct Exchange {
    pub head: ResponseHead,
    pub body: BodySource,
}

/// The shared client: owns the closed flag and the socket registry.
pub struct Client {
    registry: Arc<Registry>,
    roots: Arc<rustls::RootCertStore>,
    github: bool,
}

impl Client {
    pub fn new() -> Client {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Client {
            registry: Arc::new(Registry {
                closed: AtomicBool::new(false),
                sockets: Mutex::new(Vec::new()),
                next_key: AtomicU64::new(1),
            }),
            roots: Arc::new(roots),
            github: false,
        }
    }

    pub fn github() -> Client {
        Client {
            github: true,
            ..Client::new()
        }
    }

    pub fn close(&self) {
        self.registry.close_all();
    }

    /// Perform one request. The response head is returned together with
    /// a streaming body source; callers either drain it (JSON) or hand
    /// it to the SSE reader (events).
    pub fn execute(
        &self,
        base: &Base,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<Exchange, Error> {
        if self.registry.is_closed() {
            return Err(failure("CLOSED", "The connection has been closed."));
        }
        let deadline = Instant::now() + HEADER_TIMEOUT;
        let mut conn = self.connect(base)?;
        let mut req = Vec::with_capacity(512 + body.len());
        req.extend_from_slice(format!("{} {} HTTP/1.1\r\n", method, target).as_bytes());
        req.extend_from_slice(format!("Host: {}\r\n", base.authority).as_bytes());
        for (k, v) in headers {
            req.extend_from_slice(format!("{}: {}\r\n", k, v).as_bytes());
        }
        if !body.is_empty() {
            req.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
        }
        req.extend_from_slice(b"\r\n");
        req.extend_from_slice(body);
        self.write_all(&mut conn, &req, deadline)?;
        let (head, framing) = self.read_head(&mut conn, deadline)?;
        Ok(Exchange {
            head,
            body: BodySource {
                conn,
                framing,
                chunk_left: 0,
                chunk_state: 0,
                done: false,
            },
        })
    }

    fn write_all(&self, conn: &mut Conn, data: &[u8], deadline: Instant) -> Result<(), Error> {
        let mut written = 0;
        while written < data.len() {
            match conn.stream.write(&data[written..]) {
                Ok(0) => {
                    return Err(transport_error(
                        self.github,
                        "write",
                        std::io::ErrorKind::WriteZero,
                    ))
                }
                Ok(n) => written += n,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    if self.registry.is_closed() {
                        return Err(failure("CLOSED", "The connection has been closed."));
                    }
                    if Instant::now() >= deadline {
                        return Err(transport_error(self.github, "write", e.kind()));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => {
                    if self.registry.is_closed() {
                        return Err(failure("CLOSED", "The connection has been closed."));
                    }
                    let tls_error = e
                        .get_ref()
                        .is_some_and(|source| source.is::<rustls::Error>());
                    return Err(transport_error(
                        self.github,
                        if tls_error { "TLS/write" } else { "write" },
                        e.kind(),
                    ));
                }
            }
        }
        if let Err(e) = conn.stream.flush() {
            if self.github {
                return Err(transport_error(true, "flush", e.kind()));
            }
        }
        Ok(())
    }

    fn connect(&self, base: &Base) -> Result<Conn, Error> {
        let addrs = match (base.host.as_str(), base.port).to_socket_addrs() {
            Ok(a) => a,
            Err(e) => return Err(transport_error(self.github, "DNS", e.kind())),
        };
        let mut sock: Option<TcpStream> = None;
        let mut connect_kind = std::io::ErrorKind::AddrNotAvailable;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
                Ok(s) => {
                    sock = Some(s);
                    break;
                }
                Err(e) => connect_kind = e.kind(),
            }
        }
        let mut sock = match sock {
            Some(s) => s,
            None => return Err(transport_error(self.github, "TCP/connect", connect_kind)),
        };
        let _ = sock.set_nodelay(true);
        let _ = sock.set_read_timeout(Some(POLL));
        let _ = sock.set_write_timeout(Some(POLL));
        if !base.tls {
            let key = self.registry.register(&sock);
            return Ok(Conn {
                stream: Stream::Plain(sock),
                buf: Vec::new(),
                pos: 0,
                end: 0,
                registry: self.registry.clone(),
                key,
                github: self.github,
                read_failure: None,
            });
        }
        let mut config = rustls::ClientConfig::builder()
            .with_root_certificates(self.roots.clone())
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let server_name = match rustls::pki_types::ServerName::try_from(base.host.clone()) {
            Ok(n) => n,
            Err(_) => {
                return Err(transport_error(
                    self.github,
                    "TLS/server-name",
                    std::io::ErrorKind::InvalidInput,
                ))
            }
        };
        let mut tls_conn = match rustls::ClientConnection::new(Arc::new(config), server_name) {
            Ok(c) => c,
            Err(_) => {
                return Err(transport_error(
                    self.github,
                    "TLS/config",
                    std::io::ErrorKind::InvalidInput,
                ))
            }
        };
        if self.github {
            let deadline = Instant::now() + CONNECT_TIMEOUT;
            while tls_conn.is_handshaking() {
                match tls_conn.complete_io(&mut sock) {
                    Ok(_) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) && Instant::now() < deadline => {}
                    Err(e) => return Err(transport_error(true, "TLS/handshake", e.kind())),
                }
                if Instant::now() >= deadline && tls_conn.is_handshaking() {
                    return Err(transport_error(
                        true,
                        "TLS/handshake",
                        std::io::ErrorKind::TimedOut,
                    ));
                }
            }
        }
        let key = self.registry.register(&sock);
        Ok(Conn {
            stream: Stream::Tls(Box::new(rustls::StreamOwned::new(tls_conn, sock))),
            buf: Vec::new(),
            pos: 0,
            end: 0,
            registry: self.registry.clone(),
            key,
            github: self.github,
            read_failure: None,
        })
    }

    fn read_head(
        &self,
        conn: &mut Conn,
        deadline: Instant,
    ) -> Result<(ResponseHead, Framing), Error> {
        let status_line = match conn.read_line(deadline, 8192) {
            Ok(l) => l,
            Err(FlowErr::Cancelled) => {
                return Err(failure("CLOSED", "The connection has been closed."))
            }
            Err(e) => return Err(conn.flow_error("read/head", e)),
        };
        let text = String::from_utf8_lossy(&status_line).into_owned();
        let mut parts = text.splitn(3, ' ');
        let _version = parts.next();
        let status: u16 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(|| {
            transport_error(self.github, "read/status", std::io::ErrorKind::InvalidData)
        })?;
        let mut headers = Vec::new();
        loop {
            let line = match conn.read_line(deadline, 64 << 10) {
                Ok(l) => l,
                Err(FlowErr::Cancelled) => {
                    return Err(failure("CLOSED", "The connection has been closed."))
                }
                Err(e) => return Err(conn.flow_error("read/head", e)),
            };
            if line.is_empty() {
                break;
            }
            let line = String::from_utf8_lossy(&line).into_owned();
            if let Some((k, v)) = line.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        let head = ResponseHead { status, headers };
        let framing = if status == 204 || status == 304 || (100..200).contains(&status) {
            Framing::Empty
        } else if head
            .header("transfer-encoding")
            .map(|v| v.to_lowercase().contains("chunked"))
            .unwrap_or(false)
        {
            Framing::Chunked
        } else if let Some(len) = head.header("content-length") {
            match len.trim().parse::<u64>() {
                Ok(n) => Framing::Length(n),
                Err(_) if self.github && !(200..300).contains(&status) => Framing::Empty,
                Err(_) => {
                    return Err(transport_error(
                        self.github,
                        "read/framing",
                        std::io::ErrorKind::InvalidData,
                    ))
                }
            }
        } else {
            Framing::TillEof
        };
        Ok((head, framing))
    }
}

/// Drain a body fully, bounded to `limit` bytes (the caller checks the
/// returned length against its own cap). Used for JSON replies.
pub fn read_full(body: &mut BodySource, deadline: Instant, limit: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 << 10];
    loop {
        match body.pump(deadline, &mut chunk) {
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                if out.len() > limit {
                    return Ok(out);
                }
            }
            Err(FlowErr::Eof) => return Ok(out),
            Err(FlowErr::Cancelled) => {
                return Err(failure("CLOSED", "The connection has been closed."))
            }
            Err(e) => return Err(body.conn.flow_error("read/body", e)),
        }
    }
}

pub struct Base {
    pub tls: bool,
    pub authority: String, // host[:port] exactly as written in the URL
    pub host: String,      // bare host for DNS / TLS SNI
    pub port: u16,
    pub path_prefix: String, // normalized, ends with '/'
}
