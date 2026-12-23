//! The Embird plugin, run as a plugin. What it reads is tested in `src/tests.rs`.
use restitcher_core::plugin::Plugin;
use std::path::Path;

#[test]
fn is_a_read_only_plugin_that_explains_itself() {
    let plugin = Plugin::load(Path::new(env!("CARGO_BIN_EXE_restitcher-plugin-eof"))).unwrap();
    assert_eq!((plugin.info.id.as_str(), plugin.info.writes.is_empty()), ("eof", true));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a new one.eof");
    std::fs::write(&file, " Embird Outline Format v6.0").unwrap();
    let e = plugin.read(&file).unwrap_err().to_string();
    assert!(e.contains("version 6.0") && e.contains("save it again"), "{e}");
}
