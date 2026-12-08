//! Drives the real application through `material-studio --mcp`, as Claude Code does.
//! Needs a display and a GPU (the preview is Langsommar's renderer, in the app). On headless Linux, run under `xvfb-run`.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn app_binary() -> PathBuf {
    let status = Command::new(env!("CARGO")).args(["build", "-p", "ms-app"]).status().unwrap();
    assert!(status.success(), "building the app failed");
    let exe = std::env::current_exe().unwrap();
    let profile_dir = exe.parent().and_then(|deps| deps.parent()).unwrap();
    profile_dir.join(format!("material-studio{}", std::env::consts::EXE_SUFFIX))
}

struct Client {
    bridge: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params});
        writeln!(self.stdin, "{msg}").unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(v["id"], self.next);
        v
    }

    /// Text of a successful call, or panics with the error.
    fn ok(&mut self, tool: &str, args: Value) -> Vec<Value> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}))["result"].clone();
        assert_ne!(r["isError"], true, "{tool} failed: {r}");
        r["content"].as_array().unwrap().clone()
    }

    fn err(&mut self, tool: &str, args: Value) -> String {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}))["result"].clone();
        assert_eq!(r["isError"], true, "{tool} should fail: {r}");
        r["content"][0]["text"].as_str().unwrap().to_string()
    }

    fn json(&mut self, tool: &str, args: Value) -> Value {
        serde_json::from_str(self.ok(tool, args)[0]["text"].as_str().unwrap()).unwrap()
    }
}

/// Width and height from a base64 PNG's header.
fn png_size(content: &Value) -> (u32, u32) {
    assert_eq!(content["type"], "image");
    assert_eq!(content["mimeType"], "image/png");
    let b64 = content["data"].as_str().unwrap();
    let decode = |c: u8| "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".bytes().position(|x| x == c).unwrap() as u32;
    let bytes: Vec<u8> = b64.as_bytes()[..32]
        .chunks(4)
        .flat_map(|c| {
            let n = c.iter().fold(0, |n, &x| n << 6 | decode(x));
            [(n >> 16) as u8, (n >> 8) as u8, n as u8]
        })
        .collect();
    assert_eq!(&bytes[1..4], b"PNG");
    let be = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (be(16), be(20))
}

#[test]
fn mcp_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("project.godot"), "config_version=5\n").unwrap();
    let mut bridge = Command::new(app_binary())
        .arg("--mcp")
        .env("MS_SETTINGS_DIR", &settings) // Never the person's real settings or running app.
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut c = Client {
        stdin: bridge.stdin.take().unwrap(),
        stdout: BufReader::new(bridge.stdout.take().unwrap()),
        bridge,
        next: 0,
    };

    let init = c.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    writeln!(c.stdin, "{}", json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).unwrap();
    assert!(c.request("tools/list", json!({}))["result"]["tools"].as_array().unwrap().len() >= 15);

    // The first call starts the app.
    let doc = c.json("get_document", json!({}));
    assert_eq!(doc["unsaved_changes"], false);
    let pid = serde_json::from_str::<Value>(&std::fs::read_to_string(settings.join("mcp-endpoint.json")).unwrap()).unwrap()["pid"]
        .as_u64()
        .unwrap();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let added = c.json("edit_graph", json!({"ops": [
            {"op": "add", "kind": "uniform_color", "ref": "red", "params": {"color": "#e01010"}},
            {"op": "add", "kind": "output", "ref": "out", "params": {"channel": "albedo"}},
            {"op": "connect", "from": "red", "to": "out"},
            {"op": "add", "kind": "output", "ref": "sss", "params": {"channel": "subsurface"}},
            {"op": "connect", "from": "red", "to": "sss"},
            {"op": "resolution", "size": 256},
            {"op": "auto_layout"},
        ]}));
        let red = added["added"]["red"].as_u64().unwrap();
        let doc = c.json("get_document", json!({}));
        assert_eq!(doc["unsaved_changes"], true);
        assert_eq!(doc["graph"]["resolution"], 256);

        // Unsaved changes are never discarded without permission.
        assert!(c.err("new_document", json!({})).contains("unsaved changes"));
        assert!(c.err("open_document", json!({"path": "missing.msgraph"})).contains("unsaved changes"));

        // Images come back as PNGs of the requested size.
        let img = c.ok("get_image", json!({"node": red, "size": 32}));
        assert_eq!(png_size(&img[1]), (32, 32));
        let img = c.ok("get_image", json!({"channel": "albedo", "size": 32, "tiled": true}));
        assert_eq!(png_size(&img[1]), (64, 64));
        assert!(c.err("get_image", json!({"channel": "metallic"})).contains("metallic"));
        let img = c.ok("get_image", json!({"channel": "subsurface", "size": 32}));
        assert_eq!(png_size(&img[1]), (32, 32));
        let p = c.json("set_preview", json!({"environment": "backlit"}));
        assert_eq!(p["environment"], "backlit", "{p}");

        let p = c.json("set_preview", json!({"mesh": "cube", "environment": "neutral", "distance": 100}));
        assert_eq!((p["mesh"].as_str(), p["camera"]["distance"].as_f64()), (Some("cube"), Some(12.0)));
        let shot = c.ok("capture_preview", json!({"max_size": 128}));
        let (w, h) = png_size(&shot[1]);
        assert!(w <= 128 && h <= 128 && w.max(h) >= 64, "{w}x{h}");
        assert!(shot[0]["text"].as_str().unwrap_or_default().contains("Langsommar"), "{:?}", shot[0]);

        c.ok("set_ui", json!({"select_node": red, "panel": "2d"}));
        let win = c.ok("screenshot_app", json!({"max_size": 400}));
        assert!(png_size(&win[1]).0 <= 400);

        // Relative paths are relative to the client's working directory.
        c.ok("save_document", json!({"path": "made"}));
        assert!(dir.path().join("made.msgraph").is_file());
        assert_eq!(c.json("get_document", json!({"include_graph": false}))["unsaved_changes"], false);

        let ex = c.json("export_to_godot", json!({"name": "red", "project": "project", "subfolder": "mats"}));
        assert_eq!(ex["material"], "res://mats/red.tres");
        assert!(project.join("mats/red_albedo.png").is_file());
        assert!(project.join("mats/red_subsurface.png").is_file());
        assert!(c.err("export_to_godot", json!({"name": "red"})).contains("overwrite"));

        // The game's map set, anywhere, by the game's names; height and emission never written.
        let ex = c.json("export_for_langsommar", json!({"name": "red", "folder": "game_set"}));
        // The new document's own outputs (normal, roughness, ao) and the two added here.
        let names: Vec<String> = ex["textures"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().rsplit('/').next().unwrap().to_string()).collect();
        assert_eq!(names, ["red_albedo.png", "red_normal.png", "red_roughness.png", "red_ao.png", "red_subsurface.png"], "{ex}");
        assert!(dir.path().join("game_set/red_albedo.png").is_file());
        assert!(dir.path().join("game_set/red_subsurface.png").is_file());
        assert!(!dir.path().join("game_set/red.tres").exists());
        assert!(c.err("export_for_langsommar", json!({"name": "red"})).contains("overwrite"));

        // Each edit_graph call is one undo step.
        c.ok("undo", json!({}));
        let doc = c.json("get_document", json!({}));
        assert_eq!(doc["graph"]["resolution"], 1024);
        assert!(doc["graph"]["nodes"].as_array().unwrap().iter().all(|n| n["id"] != red));
        c.ok("new_document", json!({"discard_changes": true}));
    }));
    let _ = Command::new(if cfg!(windows) { "taskkill" } else { "kill" })
        .args(if cfg!(windows) { vec!["/F".to_string(), "/PID".into(), pid.to_string()] } else { vec![pid.to_string()] })
        .status();
    drop(c.stdin);
    let _ = c.bridge.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
