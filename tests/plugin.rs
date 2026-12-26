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

/// From here to Ink/Stitch and ZigZag, from each of them to here, and back: where is the design on the hoop?
#[test]
fn a_design_keeps_its_place_on_the_hoop() {
    let own = Plugin::load(Path::new(env!("CARGO_BIN_EXE_restitcher-plugin-eof"))).unwrap();
    let all = [
        own,
        Plugin::built_in(|words, input| restitcher_plugin_inkstitch::PLUGIN.answer(words, || Ok(input.into()))).unwrap(),
        Plugin::built_in(|words, input| restitcher_plugin_zigzag::PLUGIN.answer(words, || Ok(input.into()))).unwrap(),
    ];
    let folder = tempfile::tempdir().unwrap();
    let out = restitcher_core::kit::place(&all.iter().collect::<Vec<_>>(), folder.path()).unwrap();
    assert_eq!(out.failed, Vec::<String>::new());
    let announced = out.passed.iter().filter(|p| p.contains("announced")).count();
    assert_eq!((out.passed.len(), announced), (3 * 3 * 5, 0));
}
