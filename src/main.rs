//! Reads Embird Studio designs (`.eof`) of the file versions 2, 3 and 26 (today's). Written from sample files and Embird's public manual only.

mod file;
mod intent;
mod satin;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

const INFO: &str = r#"{
  "contract": 1,
  "id": "eof",
  "name": "Embird Studio (file versions 2, 3 and 26)",
  "extensions": [".eof"],
  "reads": {"design": ["satin", "fill", "run", "manual"]},
  "writes": {}
}"#;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match (words.first(), words.last()) {
        (Some(&"info"), _) => Ok(INFO.to_string()),
        (Some(&"read"), Some(name)) if words.len() > 1 => std::fs::read(name)
            .map_err(|e| format!("{name}: {e}"))
            .and_then(|data| file::parse(&data))
            .map(|design| serde_json::to_string(&intent::document(&design)).expect("a document is always JSON")),
        (Some(&"write"), _) => Err("Embird files can only be read".into()),
        _ => Err("use: info | read FILE".into()),
    };
    match done {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
