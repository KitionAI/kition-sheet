//! The fonts installed where the host runs reach a workbook (engine contract E9b): a host that
//! lends them (`KitManager::with_fonts`) sees Chinese text checked and exported in the face its
//! cell names, by its Chinese name and out of a collection, as `微软雅黑` is installed. The PDF said
//! `???? Q1`. Text whose font nobody has, or that names a Latin one, is in the face the kit
//! brings.
//!
//! Cases: `regressions/issue-host-fonts`, `regressions/issue-shipped-font`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kition_kit::fonts::{FontFamilyEntry, FontUse};
use kition_kit_host::fonts::{FontFace, FontSource};
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const HACK: &[u8] = include_bytes!("../../../assets/fonts/Hack-Regular.ttf");

/// Fonts installed on the host: the family, its Chinese name, the file and the face's index.
struct Installed(Vec<(&'static str, &'static str, PathBuf, u32)>);

impl FontSource for Installed {
    fn families(&self) -> Vec<FontFamilyEntry> {
        self.0.iter().map(|(family, chinese, ..)| FontFamilyEntry { font_family: (*family).into(), local_names: vec![(*chinese).into()] }).collect()
    }

    fn faces(&self, wanted: &FontUse) -> Vec<FontFace> {
        let named = |name: &str| wanted.font_family.eq_ignore_ascii_case(name);
        let found = self.0.iter().filter(|(family, chinese, ..)| named(family) || named(chinese));
        found
            .map(|(family, _, path, index)| FontFace { path: path.clone(), font_family: (*family).into(), weight: 400, italic: false, index: *index })
            .collect()
    }
}

fn u32_at(font: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(font[at..at + 4].try_into().unwrap())
}

/// Where the record of table `tag` is in the font's directory.
fn record(font: &[u8], tag: &[u8; 4]) -> usize {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..count).map(|i| 12 + 16 * i).find(|r| &font[*r..*r + 4] == tag).unwrap()
}

/// `font` as another family, named in English and in Chinese, with the licence bits `fs_type`.
fn renamed(font: &[u8], family: &str, chinese: &str, postscript: &str, fs_type: u16) -> Vec<u8> {
    let records = [(0x0409u16, 1u16, family), (0x0409, 2, "Regular"), (0x0409, 6, postscript), (0x0804, 1, chinese)];
    let (mut table, mut strings) = (Vec::new(), Vec::new());
    for v in [0, records.len() as u16, (6 + 12 * records.len()) as u16] {
        table.extend_from_slice(&v.to_be_bytes());
    }
    for (language, id, text) in records {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, language, id, utf16.len() as u16, strings.len() as u16] {
            table.extend_from_slice(&v.to_be_bytes());
        }
        strings.extend_from_slice(&utf16);
    }
    table.extend_from_slice(&strings);
    let mut font = font.to_vec();
    font.resize(font.len().next_multiple_of(4), 0);
    let (at, name) = (font.len() as u32, record(&font, b"name"));
    font.extend_from_slice(&table);
    font[name + 8..name + 12].copy_from_slice(&at.to_be_bytes());
    font[name + 12..name + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
    let licence = u32_at(&font, record(&font, b"OS/2") + 8) as usize + 8;
    font[licence..licence + 2].copy_from_slice(&fs_type.to_be_bytes());
    font
}

/// A collection of `fonts`.
fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
    let mut file = b"ttcf\x00\x01\x00\x00".to_vec();
    file.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
    let mut at = 12 + 4 * fonts.len();
    for font in fonts {
        file.extend_from_slice(&(at as u32).to_be_bytes());
        at += font.len().next_multiple_of(4);
    }
    for font in fonts {
        let base = file.len() as u32;
        let mut font = font.clone();
        for i in 0..usize::from(u16::from_be_bytes([font[4], font[5]])) {
            let offset = 12 + 16 * i + 8;
            let to = u32_at(&font, offset) + base;
            font[offset..offset + 4].copy_from_slice(&to.to_be_bytes());
        }
        font.resize(font.len().next_multiple_of(4), 0);
        file.extend_from_slice(&font);
    }
    file
}

fn kits(workspace: &Path, installed: Installed) -> KitManager {
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let program = PathBuf::from(env!("CARGO_BIN_EXE_kition-sheet"));
    KitManager::new(Some(workspace.to_owned()), vec![(definition, Some(program))]).with_fonts(Arc::new(installed))
}

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    match tools::call_as(kits, tool, &input, CallOptions::default(), "author").await.unwrap() {
        Ok(answer) => answer.output,
        Err(error) => panic!("{tool}: {}", error.message),
    }
}

/// A new workbook with `中文标题 Q1` in A1, in `family`, checked and exported:
/// what the check answered, and the PDF.
async fn titled(kits: &KitManager, workspace: &Path, name: &str, family: &str) -> (String, String) {
    let (book, pdf) = (format!("{name}.xlsx"), format!("{name}.pdf"));
    call(kits, "sheet_create", json!({ "path": book })).await;
    let steps = json!([
        { "command": "range.setValues", "params": { "range": "A1", "values": [["中文标题 Q1"]] } },
        { "command": "format.set", "params": { "range": "A1", "style": { "font": { "fontFamily": family } } } },
    ]);
    let ran = call(kits, "sheet_run", json!({ "path": book, "steps": steps })).await;
    assert_eq!(ran["saved"], true, "{ran}");
    let check = call(kits, "sheet_check", json!({ "path": book })).await.to_string();
    call(kits, "kit_export", json!({ "path": book, "to": pdf })).await;
    (check, String::from_utf8_lossy(&std::fs::read(workspace.join(pdf)).unwrap()).into_owned())
}

/// Whether the PDF's `ToUnicode` maps name every character of the title.
fn reads_back(pdf: &str) -> bool {
    "中文标题".chars().all(|c| pdf.contains(&format!("> <{:04X}>", u32::from(c))))
}

#[tokio::test(flavor = "multi_thread")]
async fn chinese_text_is_checked_and_exported_in_the_fonts_the_host_lends() {
    let fonts = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    let han = std::fs::read(fonts.join("fonts/ma-shan-zheng/MaShanZheng-Regular.ttf")).expect("needs the kition-resources checkout");
    let folder = tempfile::tempdir().unwrap();
    let hei = folder.path().join("hei.ttc");
    let latin = renamed(HACK, "Kition Test Song", "测试宋体", "KitionTestSong", 8);
    std::fs::write(&hei, collection(&[latin, renamed(&han, "Kition Test Hei", "测试黑体", "KitionTestHei", 8)])).unwrap();
    let workspace = tempfile::tempdir().unwrap();

    let host = kits(workspace.path(), Installed(vec![("Kition Test Hei", "测试黑体", hei, 1)]));
    let (check, pdf) = titled(&host, workspace.path(), "Hei", "测试黑体").await;
    assert!(!check.contains("sheet.font-substituted") && !check.contains("sheet.missing-glyph"), "{check}");
    assert!(pdf.contains("+KitionTestHei "), "the PDF carries the font the cell names");
    assert!(reads_back(&pdf), "its text can be read back");
    assert!(!pdf.contains("????"));
    // A workbook after it, in a Latin font, is in the program's own face, not in that one.
    let (check, pdf) = titled(&host, workspace.path(), "Arial", "Arial").await;
    assert!(!check.contains("sheet.missing-glyph"), "{check}");
    assert!(pdf.contains("+DroidSansFallback ") && !pdf.contains("+KitionTestHei "));
    // A font nobody has is still reported.
    let (check, _) = titled(&host, workspace.path(), "Missing", "Kition Test Missing").await;
    assert!(check.contains("sheet.font-substituted"), "{check}");
    host.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn chinese_text_in_a_latin_font_is_exported_as_text_by_a_host_without_fonts() {
    let workspace = tempfile::tempdir().unwrap();
    let host = kits(workspace.path(), Installed(Vec::new()));
    for family in ["Calibri", "Arial"] {
        let (check, pdf) = titled(&host, workspace.path(), family, family).await;
        assert!(!check.contains("sheet.missing-glyph"), "{family}: {check}");
        assert!(!check.contains("sheet.font-substituted"), "the program's own face is not a font the host added: {check}");
        assert!(pdf.contains("+DroidSansFallback ") && reads_back(&pdf) && !pdf.contains("??"), "{family}");
    }
    host.shutdown().await;
}
