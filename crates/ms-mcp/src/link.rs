//! The connection between the MCP bridge process and the running app.
//!
//! The app listens on a random localhost port and writes the port and a random token to a file
//! only this user can read. Any local process can reach the port, so the first line must carry
//! the token. After that, both sides exchange one JSON object per line:
//!   bridge to app: `{"id": 1, "tool": "get_document", "args": {}}`
//!   app to bridge: `{"id": 1, "result": <MCP CallToolResult>}`
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Runs a tool and returns an MCP `CallToolResult`. Called on a connection's thread.
pub type Handler = Arc<dyn Fn(&str, Value) -> Value + Send + Sync>;

const MAX_LINE: u64 = 64 << 20;
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Longest a tool may take. Exports of large textures are the slowest.
const CALL_TIMEOUT: Duration = Duration::from_secs(600);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(90);

/// Where the running app says how to reach it.
pub fn endpoint_path() -> Option<PathBuf> {
    ms_backend::settings::config_dir().map(|d| d.join("mcp-endpoint.json"))
}

fn random_token() -> String {
    let word = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}{:016x}", word(), word(), word())
}

/// Reads one line, or `None` at the end of the stream.
fn read_line(r: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(MAX_LINE).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() != Some(&b'\n') && n as u64 == MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    String::from_utf8(buf).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn write_line(w: &mut impl Write, v: &Value) -> io::Result<()> {
    let mut line = serde_json::to_vec(v).expect("JSON values serialize");
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()
}

/// Writes through a temp file readable only by this user, so the token is never exposed.
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(&tmp)?.write_all(contents.as_bytes())?;
    std::fs::rename(&tmp, path)
}

/// The app's side. Dropping it closes every connection and removes the endpoint file, unless
/// a newer instance replaced it.
pub struct Listener {
    pub port: u16,
    endpoint: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    /// Open connections by number, so dropping the listener can close them.
    conns: Arc<Mutex<HashMap<u64, TcpStream>>>,
}

impl Listener {
    pub fn start(handler: Handler) -> io::Result<Listener> {
        Self::start_at(endpoint_path(), handler)
    }

    pub fn start_at(endpoint: Option<PathBuf>, handler: Handler) -> io::Result<Listener> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = random_token();
        if let Some(p) = &endpoint {
            let info = json!({"port": port, "token": token, "pid": std::process::id()});
            write_private(p, &info.to_string())?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let conns: Arc<Mutex<HashMap<u64, TcpStream>>> = Arc::default();
        let (stop2, conns2) = (stop.clone(), conns.clone());
        std::thread::Builder::new().name("ms-mcp-accept".into()).spawn(move || {
            for (n, stream) in listener.incoming().flatten().enumerate() {
                if stop2.load(Ordering::SeqCst) {
                    return;
                }
                let n = n as u64;
                if let Ok(s) = stream.try_clone() {
                    conns2.lock().unwrap().insert(n, s);
                }
                let (handler, token, conns) = (handler.clone(), token.clone(), conns2.clone());
                let _ = std::thread::Builder::new().name("ms-mcp-conn".into()).spawn(move || {
                    serve_connection(&stream, &token, &handler);
                    // The copy kept for closing would otherwise hold the socket open.
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    conns.lock().unwrap().remove(&n);
                });
            }
        })?;
        Ok(Listener { port, endpoint, stop, conns })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)); // Wakes the accept loop.
        for (_, c) in self.conns.lock().unwrap().drain() {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
        let Some(p) = &self.endpoint else { return };
        let ours = std::fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .is_some_and(|v| v["pid"] == std::process::id() && v["port"] == self.port);
        if ours {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn serve_connection(stream: &TcpStream, token: &str, handler: &Handler) {
    let _ = stream.set_nodelay(true);
    let (Ok(mut writer), Ok(read_half)) = (stream.try_clone(), stream.try_clone()) else { return };
    let mut reader = BufReader::new(read_half);
    let _ = reader.get_ref().set_read_timeout(Some(HELLO_TIMEOUT));
    let hello = read_line(&mut reader).ok().flatten().and_then(|l| serde_json::from_str::<Value>(&l).ok());
    if hello.as_ref().and_then(|h| h["token"].as_str()) != Some(token) {
        let _ = write_line(&mut writer, &json!({"ok": false, "error": "wrong token"}));
        return;
    }
    let _ = reader.get_ref().set_read_timeout(None);
    let hi = json!({"ok": true, "app": "material-studio", "version": env!("CARGO_PKG_VERSION"), "pid": std::process::id()});
    if write_line(&mut writer, &hi).is_err() {
        return;
    }
    while let Ok(Some(line)) = read_line(&mut reader) {
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(req) => {
                let tool = req["tool"].as_str().unwrap_or_default().to_string();
                let result = handler(&tool, req.get("args").cloned().unwrap_or(json!({})));
                json!({"id": req["id"], "result": result})
            }
            Err(e) => json!({"id": null, "result": crate::tools::to_mcp(Err(format!("bad request: {e}")))}),
        };
        if write_line(&mut writer, &reply).is_err() {
            return;
        }
    }
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

/// The bridge's side. Connects lazily, reconnects after the app restarts, and starts the app
/// when it is not running.
pub struct AppLink {
    endpoint: Option<PathBuf>,
    /// The app to start when none is running; `None` never starts one.
    launch: Option<PathBuf>,
    conn: Option<Conn>,
    child: Option<Child>,
    next_id: u64,
}

fn link_err(msg: impl std::fmt::Display) -> io::Error {
    io::Error::other(msg.to_string())
}

impl AppLink {
    pub fn new(endpoint: Option<PathBuf>, launch: Option<PathBuf>) -> AppLink {
        AppLink { endpoint, launch, conn: None, child: None, next_id: 1 }
    }

    fn connect(&self) -> io::Result<Conn> {
        let path = self.endpoint.as_ref().ok_or_else(|| link_err("no settings folder"))?;
        let info: Value = serde_json::from_str(&std::fs::read_to_string(path)?).map_err(link_err)?;
        let port = info["port"].as_u64().and_then(|p| u16::try_from(p).ok()).ok_or_else(|| link_err("bad endpoint file"))?;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        let _ = stream.set_nodelay(true);
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        write_line(&mut writer, &json!({"token": info["token"]}))?;
        reader.get_ref().set_read_timeout(Some(HELLO_TIMEOUT))?;
        let hi: Value = read_line(&mut reader)?
            .and_then(|l| serde_json::from_str(&l).ok())
            .ok_or_else(|| link_err("no answer"))?;
        if hi["ok"] != true {
            return Err(link_err(format!("refused: {}", hi["error"])));
        }
        reader.get_ref().set_read_timeout(Some(CALL_TIMEOUT))?;
        Ok(Conn { reader, writer })
    }

    fn ensure(&mut self) -> Result<(), String> {
        if self.conn.is_some() {
            return Ok(());
        }
        // Reap an app we started that has since quit.
        if let Some(c) = &mut self.child {
            if c.try_wait().ok().flatten().is_some() {
                self.child = None;
            }
        }
        let first = match self.connect() {
            Ok(c) => {
                self.conn = Some(c);
                return Ok(());
            }
            Err(e) => e,
        };
        let Some(exe) = self.launch.clone() else {
            return Err(format!("Material Studio is not running ({first}). Start it, then try again."));
        };
        if self.child.is_none() {
            self.child = Some(launch(&exe).map_err(|e| format!("Could not start Material Studio from {}: {e}", exe.display()))?);
        }
        let deadline = Instant::now() + LAUNCH_TIMEOUT;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            if let Ok(c) = self.connect() {
                self.conn = Some(c);
                return Ok(());
            }
            if let Some(status) = self.child.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                self.child = None;
                return Err(format!("Material Studio quit while starting ({status})."));
            }
            if Instant::now() > deadline {
                return Err("Material Studio was started but did not become ready in time.".into());
            }
        }
    }

    fn exchange(&mut self, req: &Value) -> io::Result<Value> {
        let c = self.conn.as_mut().expect("connected");
        write_line(&mut c.writer, req)?;
        loop {
            let line = read_line(&mut c.reader)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "the app closed the connection"))?;
            let v: Value = serde_json::from_str(&line).map_err(link_err)?;
            if v["id"] == req["id"] {
                return Ok(v["result"].clone());
            }
        }
    }

    /// Runs a tool in the app and returns its MCP `CallToolResult`.
    pub fn call(&mut self, tool: &str, args: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({"id": id, "tool": tool, "args": args});
        for attempt in 0..2 {
            if let Err(e) = self.ensure() {
                return crate::tools::to_mcp(Err(e));
            }
            match self.exchange(&req) {
                Ok(result) => return result,
                Err(e) => {
                    self.conn = None;
                    let timed_out = matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut);
                    // A closed connection means the app quit, maybe to be started again, and
                    // never ran the request, so trying once more is safe. A timeout is not.
                    if timed_out || attempt == 1 {
                        return crate::tools::to_mcp(Err(format!("Lost the connection to Material Studio: {e}")));
                    }
                }
            }
        }
        unreachable!()
    }
}

/// Starts the app in its own process group, so it outlives the agent session that started it.
fn launch(exe: &Path) -> io::Result<Child> {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x8;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
}
