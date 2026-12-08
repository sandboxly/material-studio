mod bridge;
mod mcp;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    // `--mcp` runs the bridge an MCP client such as Claude Code starts. It never starts Qt.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--mcp") {
        std::process::exit(ms_mcp::bridge::main(&args[2..]));
    }
    // Basic is the only Quick Controls style designed to be fully re-themed. Runs before any
    // other thread exists, and a user's own choice wins.
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Basic");
    }
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut e) = engine.as_mut() {
        bridge::qobject::ms_install_image_provider(e.as_mut());
        e.load(&QUrl::from("qrc:/qt/qml/MaterialStudio/qml/Main.qml"));
    }
    let code = app.as_mut().map(|a| a.exec()).unwrap_or(1);
    // Destroying the engine destroys the controller, which waits for the workers to release
    // the GPU and clean up. process::exit would skip all of that if it ran first.
    drop(engine);
    drop(app);
    std::process::exit(code);
}
