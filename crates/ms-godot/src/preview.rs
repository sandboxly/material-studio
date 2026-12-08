//! Runs a hidden Godot process per renderer and receives its frames over loopback TCP.
//!
//! A renderer is fixed when Godot starts, so switching renderer means a new process. This is
//! real Godot rendering, not an approximation of it. `--headless` cannot be used because it
//! only has a dummy renderer; the process has a real window that it keeps hidden.
use crate::material::{material_spec, Map, ScalarValue};
use crate::GodotError;
use ms_graph::Channel;
use serde::Deserialize;
use serde_json::{json, Map as JsonMap, Value};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const PROJECT_FILE: &str = include_str!("../assets/project.godot");
const SCRIPT_FILE: &str = include_str!("../assets/preview.gd");
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_FRAME_SIDE: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Renderer {
    ForwardPlus,
    Mobile,
    Compatibility,
}

impl Renderer {
    pub const ALL: [Renderer; 3] = [Renderer::ForwardPlus, Renderer::Mobile, Renderer::Compatibility];

    /// Value for `--rendering-method`.
    pub fn method(self) -> &'static str {
        match self {
            Renderer::ForwardPlus => "forward_plus",
            Renderer::Mobile => "mobile",
            Renderer::Compatibility => "gl_compatibility",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Renderer::ForwardPlus => "Forward+",
            Renderer::Mobile => "Mobile",
            Renderer::Compatibility => "Compatibility",
        }
    }
    fn driver(self) -> Option<&'static str> {
        match self {
            Renderer::Compatibility => Some("opengl3"),
            // Godot picks the platform default (Metal, Vulkan or Direct3D 12).
            _ => None,
        }
    }
}

/// What Godot reports it is actually running. Godot may fall back to another renderer if the
/// requested one is unavailable, so the UI must show this, not what was requested.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PreviewInfo {
    pub method: String,
    pub driver: String,
    pub adapter: String,
    pub version: String,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub seq: u32,
    /// Generation of the last material applied before this frame was drawn.
    pub generation: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
pub enum PreviewEvent {
    Frame(Frame),
    /// A line from Godot's output.
    Log(String),
    /// The connection ended: Godot quit or crashed.
    Exited(String),
}

pub struct Preview {
    child: Child,
    writer: TcpStream,
    info: PreviewInfo,
    events: Receiver<PreviewEvent>,
    texture_dir: PathBuf,
    generation: u32,
    /// Generation of the last `set_material`, whose texture files Godot may still need.
    material_generation: u32,
}

fn random_token() -> String {
    let word = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", word(), word())
}

/// Per-user cache folder. Persisting it keeps Godot's shader cache between runs.
fn cache_dir() -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches"))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("material-studio")
}

fn write_if_changed(path: &Path, contents: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).map(|c| c == contents).unwrap_or(false) {
        return Ok(());
    }
    std::fs::write(path, contents)
}

fn err(e: impl std::fmt::Display) -> GodotError {
    GodotError::Preview(e.to_string())
}

impl Preview {
    /// Starts Godot and blocks until it has connected and identified itself.
    pub fn start(godot: &Path, renderer: Renderer) -> Result<Preview, GodotError> {
        let project = cache_dir().join("preview-project");
        std::fs::create_dir_all(&project)?;
        write_if_changed(&project.join("project.godot"), PROJECT_FILE)?;
        write_if_changed(&project.join("preview.gd"), SCRIPT_FILE)?;

        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let token = random_token();

        let mut cmd = Command::new(godot);
        cmd.arg("--path").arg(&project);
        cmd.args(["--script", "preview.gd", "--rendering-method", renderer.method()]);
        if let Some(d) = renderer.driver() {
            cmd.args(["--rendering-driver", d]);
        }
        cmd.args(["--resolution", "64x64", "--", &port.to_string()]);
        // Passed via the environment: command lines are visible to other local users.
        cmd.env("MS_PREVIEW_TOKEN", &token);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| err(format!("could not start Godot: {e}")))?;

        let (tx, events) = channel();
        forward_logs(child.stdout.take(), tx.clone());
        forward_logs(child.stderr.take(), tx.clone());

        let connected = wait_for_connection(&listener, &mut child, &token);
        let (stream, info) = match connected {
            Ok(v) => v,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        stream.set_nodelay(true)?;
        let writer = stream.try_clone()?;
        std::thread::Builder::new()
            .name("preview-frames".into())
            .spawn(move || read_frames(stream, tx))?;

        let texture_dir = std::env::temp_dir().join(format!("material-studio-{}-{}", std::process::id(), port));
        std::fs::create_dir_all(&texture_dir)?;
        Ok(Preview { child, writer, info, events, texture_dir, generation: 0, material_generation: 0 })
    }

    pub fn info(&self) -> &PreviewInfo {
        &self.info
    }

    pub fn events(&self) -> &Receiver<PreviewEvent> {
        &self.events
    }

    /// Temporary folder for this preview's textures, removed when the preview is dropped.
    pub fn texture_dir(&self) -> &Path {
        &self.texture_dir
    }

    fn send(&mut self, v: Value) -> Result<(), GodotError> {
        let mut line = serde_json::to_vec(&v).map_err(err)?;
        line.push(b'\n');
        self.writer.write_all(&line).map_err(err)
    }

    /// Sends the material, returning a generation number. Frames carrying this generation or
    /// a later one show it. Previous texture files are removed.
    pub fn set_material(&mut self, maps: &[Map], has_opacity: bool) -> Result<u32, GodotError> {
        self.generation += 1;
        let generation = self.generation;
        let channels: Vec<Channel> = maps.iter().map(|m| m.channel).collect();
        let spec = material_spec(&channels, has_opacity);
        let mut values = JsonMap::new();
        for (k, v) in &spec.values {
            values.insert((*k).to_string(), scalar_json(v));
        }
        let mut textures = JsonMap::new();
        let mut keep = Vec::new();
        for (prop, channel) in &spec.textures {
            let m = maps.iter().find(|m| m.channel == *channel).expect("spec derives from maps");
            // Raw pixels: much cheaper than PNG for an update on every parameter change.
            let path = self.texture_dir.join(format!("{}_{generation}.rgba", channel.id()));
            std::fs::write(&path, &m.image.rgba)?;
            textures.insert(
                (*prop).to_string(),
                json!({"path": path.to_string_lossy(), "w": m.image.width, "h": m.image.height}),
            );
            keep.push(path);
        }
        self.send(json!({"cmd": "material", "generation": generation, "values": values, "textures": textures}))?;
        // Godot reads files in command order, so an older material may still be queued;
        // keep the previous one and delete anything before it.
        let previous = std::mem::replace(&mut self.material_generation, generation);
        if let Ok(dir) = std::fs::read_dir(&self.texture_dir) {
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let g: Option<u32> = name.strip_suffix(".rgba").and_then(|s| s.rsplit('_').next()).and_then(|s| s.parse().ok());
                if g.is_some_and(|g| g < previous) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(generation)
    }

    /// Sets material properties directly with no textures. Lets tests compare a plain color
    /// value with the same color coming from a texture.
    pub fn set_material_values(&mut self, values: Value) -> Result<u32, GodotError> {
        self.generation += 1;
        let generation = self.generation;
        self.send(json!({"cmd": "material", "generation": generation, "values": values, "textures": {}}))?;
        Ok(generation)
    }

    /// Returns a generation that frames carry once everything sent before this call is on
    /// screen. Unlike `set_material`, uploads nothing.
    pub fn sync(&mut self) -> Result<u32, GodotError> {
        self.generation += 1;
        let generation = self.generation;
        self.send(json!({"cmd": "sync", "generation": generation}))?;
        Ok(generation)
    }

    pub fn set_mesh(&mut self, name: &str) -> Result<(), GodotError> {
        self.send(json!({"cmd": "mesh", "name": name}))
    }
    pub fn set_environment(&mut self, name: &str) -> Result<(), GodotError> {
        self.send(json!({"cmd": "env", "name": name}))
    }
    pub fn set_camera(&mut self, yaw: f32, pitch: f32, distance: f32) -> Result<(), GodotError> {
        self.send(json!({"cmd": "camera", "yaw": yaw, "pitch": pitch, "distance": distance}))
    }
    pub fn set_uv_scale(&mut self, scale: f32) -> Result<(), GodotError> {
        self.send(json!({"cmd": "uv", "scale": scale}))
    }
    pub fn resize(&mut self, w: u32, h: u32) -> Result<(), GodotError> {
        self.send(json!({"cmd": "resize", "w": w.clamp(16, 4096), "h": h.clamp(16, 4096)}))
    }

    /// Whether the Godot process is still alive.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.send(json!({"cmd": "quit"}));
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.texture_dir);
    }
}

fn scalar_json(v: &ScalarValue) -> Value {
    match v {
        ScalarValue::Float(f) => json!(f),
        ScalarValue::Int(i) => json!(i),
        ScalarValue::Bool(b) => json!(b),
        ScalarValue::Color(c) => json!(c),
    }
}

fn forward_logs<R: Read + Send + 'static>(stream: Option<R>, tx: Sender<PreviewEvent>) {
    let Some(stream) = stream else { return };
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if tx.send(PreviewEvent::Log(line)).is_err() {
                return;
            }
        }
    });
}

fn wait_for_connection(
    listener: &TcpListener,
    child: &mut Child,
    token: &str,
) -> Result<(TcpStream, PreviewInfo), GodotError> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        if Instant::now() > deadline {
            return Err(err("Godot did not connect within 60 seconds"));
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(err(format!("Godot exited during startup ({status})")));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false)?;
                stream.set_read_timeout(Some(Duration::from_secs(30)))?;
                // Any local process can reach this port: ignore those without the token.
                match read_hello(&mut stream, token) {
                    Ok(info) => {
                        stream.set_read_timeout(None)?;
                        return Ok((stream, info));
                    }
                    Err(_) => continue,
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn read_u32(r: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_hello(stream: &mut TcpStream, token: &str) -> Result<PreviewInfo, GodotError> {
    let mut tag = [0; 4];
    stream.read_exact(&mut tag)?;
    if &tag != b"MSHI" {
        return Err(err("bad greeting"));
    }
    let len = read_u32(stream)?;
    if len > 64 * 1024 {
        return Err(err("oversized greeting"));
    }
    let mut body = vec![0; len as usize];
    stream.read_exact(&mut body)?;
    let v: Value = serde_json::from_slice(&body).map_err(err)?;
    if v.get("token").and_then(Value::as_str) != Some(token) {
        return Err(err("wrong token"));
    }
    serde_json::from_value(v).map_err(err)
}

fn read_frames(mut stream: TcpStream, tx: Sender<PreviewEvent>) {
    let reason = loop {
        match read_frame(&mut stream) {
            Ok(frame) => {
                if tx.send(PreviewEvent::Frame(frame)).is_err() {
                    return;
                }
            }
            Err(e) => break e.to_string(),
        }
    };
    let _ = tx.send(PreviewEvent::Exited(reason));
}

fn read_frame(s: &mut impl Read) -> std::io::Result<Frame> {
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    let mut tag = [0; 4];
    s.read_exact(&mut tag)?;
    if &tag != b"MSFR" {
        return Err(bad("bad frame tag"));
    }
    let (width, height, bpp, seq, generation) =
        (read_u32(s)?, read_u32(s)?, read_u32(s)?, read_u32(s)?, read_u32(s)?);
    if width == 0 || height == 0 || width > MAX_FRAME_SIDE || height > MAX_FRAME_SIDE || !(bpp == 3 || bpp == 4) {
        return Err(bad("bad frame header"));
    }
    let mut px = vec![0; (width * height * bpp) as usize];
    s.read_exact(&mut px)?;
    let rgba = if bpp == 4 {
        px
    } else {
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for p in px.chunks_exact(3) {
            out.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
        out
    };
    Ok(Frame { width, height, seq, generation, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(w: u32, h: u32, bpp: u32) -> Vec<u8> {
        let mut v = b"MSFR".to_vec();
        for x in [w, h, bpp, 7, 9] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v
    }

    #[test]
    fn rgb_frames_expand_to_rgba() {
        let mut d = header(2, 1, 3);
        d.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let f = read_frame(&mut d.as_slice()).unwrap();
        assert_eq!((f.seq, f.generation), (7, 9));
        assert_eq!(f.rgba, vec![1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn rgba_frames_pass_through() {
        let mut d = header(1, 1, 4);
        d.extend_from_slice(&[1, 2, 3, 4]);
        assert_eq!(read_frame(&mut d.as_slice()).unwrap().rgba, vec![1, 2, 3, 4]);
    }

    #[test]
    fn rejects_bad_headers_without_huge_allocation() {
        for (w, h, bpp) in [(0, 1, 3), (1, 0, 3), (100000, 100000, 4), (4, 4, 2)] {
            assert!(read_frame(&mut header(w, h, bpp).as_slice()).is_err());
        }
        assert!(read_frame(&mut b"NOPE".as_slice()).is_err());
    }

    #[test]
    fn truncated_frame_is_an_error() {
        let d = header(2, 2, 4);
        assert!(read_frame(&mut d.as_slice()).is_err());
    }
}
