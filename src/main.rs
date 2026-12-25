//! Reads Embird Studio designs (`.eof`) of the file versions 2, 3 and 26 (today's), and writes version 2. Written from sample files and Embird's
//! public manual only.

mod file;
mod intent;
mod satin;
#[cfg(test)]
mod tests;
mod write;

use embroidery_intent::{Document, Warning};
use plugin_common::Plugin;
use std::path::Path;
use std::process::ExitCode;

const INFO: &str = concat!(r#"{
  "contract": 1,
  "version": ""#, env!("CARGO_PKG_VERSION"), r#"",
  "id": "eof",
  "name": "Embird Studio",
  "extensions": [".eof"],
  "reads": {"design": ["satin", "fill", "run", "manual"]},
  "writes": {"design": ["satin", "fill", "run", "manual"]}
}"#);

fn read(name: &Path) -> Result<Document, String> {
    let data = std::fs::read(name).map_err(|e| format!("{}: {e}", name.display()))?;
    Ok(intent::document(&file::parse(&data)?))
}

fn write(doc: &Document, name: &Path) -> Result<Vec<Warning>, String> {
    let (data, warnings) = write::write(doc)?;
    std::fs::write(name, data).map_err(|e| format!("{}: {e}", name.display()))?;
    Ok(warnings)
}

fn main() -> ExitCode {
    Plugin { info: INFO, read: Some(read), write: Some(write), recognizes: None }.run()
}
