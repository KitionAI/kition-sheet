//! Writes Kition Sheet's own .xlsx output for the comment scenario matrix, one file per scenario,
//! named after it, for a conformance checker to read:
//!
//! `cargo run -p kition-sheet-engine --example comment-samples -- <out-dir> [--inputs <dir>]`
//!
//! Each scenario drives the engine through its commands as a person or an agent would, saves the
//! workbook and opens the file again to compare its comments with the session's. With `--inputs`,
//! every `.xlsx` in that folder is opened, given one new reply and one new note, and saved as
//! `roundtrip-<name>.xlsx`. The test `comment_samples` runs some of the scenarios in-process.

mod scenarios;
mod spec;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use scenarios::{SCENARIOS, check, play};

const USAGE: &str = "usage: comment-samples <out-dir> [--inputs <dir>]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut out = None;
    let mut inputs = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--inputs" => inputs = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ if out.is_none() => out = Some(PathBuf::from(arg)),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(out) = out else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!("{}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    let mut failed = 0;
    for scenario in SCENARIOS {
        failed += usize::from(!write(&out, scenario.name, || play(scenario)));
    }
    if let Some(dir) = inputs {
        match xlsx_files(&dir) {
            Ok(files) => {
                for file in files {
                    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("input").to_owned();
                    let name = format!("roundtrip-{stem}");
                    failed += usize::from(!write(&out, &name, || {
                        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                        let file_name = file.file_name().and_then(|s| s.to_str()).unwrap_or("input.xlsx").to_owned();
                        let mut s = scenarios::start();
                        scenarios::round_trip(&mut s, &file_name, &bytes)?;
                        let saved = scenarios::save(&mut s)?;
                        Ok((s, saved))
                    }));
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", dir.display());
                failed += 1;
            }
        }
    }
    if failed > 0 {
        eprintln!("{failed} sample(s) failed");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Plays one sample, checks it reopens with the same comments and writes `<name>.xlsx`.
fn write(out: &Path, name: &str, sample: impl FnOnce() -> Result<(kition_sheet_engine::Session, Vec<u8>), String>) -> bool {
    let result = sample().and_then(|(s, bytes)| {
        check(&s, &bytes).map_err(|e| format!("{name}: {e}"))?;
        let path = out.join(format!("{name}.xlsx"));
        std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let wb = s.doc().map_err(|e| e.to_string())?.file_workbook();
        let all = wb.sheets.iter().flat_map(|sheet| sheet.comments.values());
        let (threads, notes) = all.fold((0, 0), |(t, n), c| if c.threaded { (t + 1, n) } else { (t, n + 1) });
        Ok(format!("{} ({} bytes, {threads} threads, {notes} notes)", path.display(), bytes.len()))
    });
    match result {
        Ok(line) => {
            println!("{line}");
            true
        }
        Err(e) => {
            eprintln!("FAILED {e}");
            false
        }
    }
}

/// The `.xlsx` files of `dir`, by name.
fn xlsx_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("xlsx")))
        .collect();
    files.sort();
    Ok(files)
}
