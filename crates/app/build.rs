use cxx_qt_build::{CxxQtBuilder, QmlModule};
use qt_build_utils::{QmlFile, QmlUri};

fn main() {
    println!("cargo:rerun-if-changed=qml");
    let mut files: Vec<_> = std::fs::read_dir("qml")
        .expect("qml directory")
        .map(|e| e.expect("qml entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "qml"))
        .collect();
    files.sort();
    let files = files.into_iter().map(|p| {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        QmlFile::from(p).singleton(matches!(name.as_str(), "Theme.qml" | "Hub.qml"))
    });
    CxxQtBuilder::new_qml_module(QmlModule::new("AgentHub").version(1, 0).qml_files(files).depends([QmlUri::from("QtQuick")]))
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .qt_module("Widgets")
        .files(["src/bridge.rs"])
        .cpp_files(["src/native.cpp"])
        .build();
}
