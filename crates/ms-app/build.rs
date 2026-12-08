use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    let module = QmlModule::new("MaterialStudio")
        .qml_file(QmlFile::from("qml/Theme.qml").singleton(true))
        .qml_files([
            "qml/Main.qml",
            "qml/NodeCanvas.qml",
            "qml/AddNodePopup.qml",
            "qml/Library.qml",
            "qml/ParamPanel.qml",
            "qml/GradientEditor.qml",
            "qml/PreviewPanel.qml",
            "qml/ExportDialog.qml",
            "qml/Segmented.qml",
            "qml/TextButton.qml",
            "qml/DarkCombo.qml",
            "qml/UiTest.qml",
        ]);
    CxxQtBuilder::new_qml_module(module)
        .qt_module("Quick")
        .include_dir("cpp")
        .cpp_file("cpp/ms_image_store.cpp")
        .files(["src/bridge.rs"])
        .build();
}
