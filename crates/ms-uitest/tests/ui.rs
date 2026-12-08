//! Runs the real application and drives it with real input events (see qml/UiTest.qml).
//! Needs a display and a GPU (the preview is Langsommar's renderer, in the app). On headless Linux, run under `xvfb-run`.
//! Lives in its own crate because ms-app's build script adds Qt link flags to every target in
//! that package, which a test binary without the bridge code cannot satisfy.
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Builds the application and returns its path, next to this test's own build output.
fn app_binary() -> PathBuf {
    let status = Command::new(env!("CARGO")).args(["build", "-p", "ms-app"]).status().unwrap();
    assert!(status.success(), "building the app failed");
    let exe = std::env::current_exe().unwrap();
    let profile_dir = exe.parent().and_then(|deps| deps.parent()).unwrap();
    profile_dir.join(format!("material-studio{}", std::env::consts::EXE_SUFFIX))
}

/// `file:///C:/x` on Windows and `file:///x` elsewhere.
fn file_url(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    format!("file:///{}", s.trim_start_matches('/'))
}

#[test]
fn ui_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("project.godot"), "config_version=5\n").unwrap();
    std::fs::write(dir.path().join("corrupt.msgraph"), "{ this is not a graph").unwrap();
    // Keep screenshots when asked, for reviewing the UI by eye.
    let shots: PathBuf = std::env::var("MS_UITEST_KEEP").map(Into::into).unwrap_or_else(|_| dir.path().to_path_buf());
    std::fs::write(shots.join("corrupt.msgraph"), "{ this is not a graph").unwrap();
    let log = dir.path().join("ui.log");
    let out = std::fs::File::create(&log).unwrap();
    let mut child = Command::new(app_binary())
        .env("MS_UITEST", "1")
        .env("MS_UITEST_DIR", &shots)
        .env("MS_UITEST_DIR_URL", file_url(std::path::Path::new(&shots)))
        .env("MS_UITEST_PROJECT_URL", file_url(&project))
        .env("MS_SETTINGS_DIR", dir.path().join("settings")) // Never the person's real settings.
        .stdout(Stdio::from(out.try_clone().unwrap()))
        .stderr(Stdio::from(out))
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(240);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("UI test timed out:\n{}", std::fs::read_to_string(&log).unwrap());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = std::fs::read_to_string(&log).unwrap();
    println!("{text}");
    assert!(status.success() && text.contains("UITEST PASS"), "UI test failed ({status}):\n{text}");
    assert!(project.join("mats/ui_test.tres").is_file());
    assert!(project.join("mats/ui_test_albedo.png").is_file());
}
