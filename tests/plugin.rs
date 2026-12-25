//! The Embird plugin, run as a plugin. What it reads and writes is tested in `src/tests.rs`.
use embroidery_intent::{Document, Object, ObjectKind, Thread};
use restitcher_core::plugin::Plugin;
use std::path::Path;

fn plugin() -> Plugin {
    Plugin::load(Path::new(env!("CARGO_BIN_EXE_restitcher-plugin-eof"))).unwrap()
}

#[test]
fn a_version_it_cannot_read_is_explained() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a new one.eof");
    std::fs::write(&file, " Embird Outline Format v6.0").unwrap();
    let e = plugin().read(&file).unwrap_err().to_string();
    assert!(e.contains("version 6.0") && e.contains("save it again"), "{e}");
}

#[test]
fn what_it_writes_it_reads() {
    let plugin = plugin();
    assert_eq!((plugin.info.id.as_str(), plugin.info.writes.is_empty()), ("eof", false));
    let mut doc = Document::design("test");
    doc.palette = vec![Thread { id: "red".into(), hex: "#ff0000".into(), ..Default::default() }];
    let run = Object { id: "a".into(), kind: ObjectKind::Run, thread: Some("red".into()), path: Some("M 0,0 L 10,0".into()), ..Default::default() };
    doc.objects = Some(vec![run]);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a line.eof");
    plugin.write(&doc, &file).unwrap();
    let back = plugin.read(&file).unwrap();
    assert_eq!((back.palette[0].hex.as_str(), back.objects.unwrap().len()), ("#ff0000", 1));
}
