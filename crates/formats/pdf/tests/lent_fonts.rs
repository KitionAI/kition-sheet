//! A PDF set in the fonts a host lends: a face of a collection found by its Chinese name and
//! embedded as a subset; one that may not be embedded, or has CFF outlines, drawn from its
//! outlines. Both are read back as text. A lent face draws only the text that names it: a character
//! another font lacks is drawn in a face the kit brings. An integration test, so what it lends reaches no other.
//!
//! Case: `regressions/issue-host-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;

use kition_sheet_pdf::{Font, PdfDoc, TextFont, add_package_font, can_draw, fonts_from_package, lend, lent, text_width};

/// Latin letters only.
const HACK: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");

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

fn font_file(path: &str) -> Vec<u8> {
    let fonts = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../kition-resources")));
    std::fs::read(fonts.join("fonts").join(path)).expect("needs the kition-resources checkout")
}

/// One page with each text in its font, 40 points apart.
fn page(texts: &[(TextFont, &str)]) -> String {
    let mut doc = PdfDoc::new();
    let page = doc.add_page(612.0, 792.0);
    for (i, (font, text)) in texts.iter().enumerate() {
        page.text(72.0, 72.0 + 40.0 * i as f32, 24.0, *font, [0, 0, 0], text);
    }
    let pdf = doc.finish();
    if let Some(folder) = std::env::var_os("KITION_PDF_OUT") {
        std::fs::write(PathBuf::from(folder).join(format!("lent-{}.pdf", texts.len())), &pdf).unwrap();
    }
    String::from_utf8_lossy(&pdf).into_owned()
}

/// Whether the PDF's `ToUnicode` maps name every character of `text`.
fn reads_back(pdf: &str, text: &str) -> bool {
    text.chars().all(|c| pdf.contains(&format!("> <{:04X}>", u32::from(c))))
}

#[test]
fn text_is_set_in_the_lent_face_its_font_names() {
    assert!(!can_draw('中'), "no font has it yet");
    assert_eq!(lend(b"not a font".to_vec(), &[]), 0);
    let han = font_file("ma-shan-zheng/MaShanZheng-Regular.ttf");
    let song = renamed(HACK, "Kition Test Song", "测试宋体", "KitionTestSong", 8);
    let hei = collection(&[song, renamed(&han, "Kition Test Hei", "测试黑体", "KitionTestHei", 8)]);
    assert_eq!(lend(hei.clone(), &[1]), 1, "the face asked for");
    assert_eq!(lend(hei.clone(), &[1]), 0, "a face is lent once");
    assert!(lent("测试宋体", false, false).is_none(), "the collection's other face was not asked for");
    assert_eq!(lend(hei, &[]), 1, "every face, but for the one lent before");
    assert_eq!(lend(renamed(&han, "Kition Test Kai", "测试楷体", "KitionTestKai", 2), &[]), 1);
    let cff = font_file("screen-sans-sc/ScreenSansSC-Regular.otf");
    assert!(cff.starts_with(b"OTTO"));
    assert_eq!(lend(renamed(&cff, "Kition Test Yuan", "测试圆体", "KitionTestYuan", 0), &[]), 1);

    // By its Chinese name, out of a collection, embedded.
    let hei = TextFont::named(Font::Helvetica, "测试黑体");
    assert_eq!(hei, TextFont::named(Font::Helvetica, " kition test HEI "));
    let pdf = page(&[(hei, "中文标题 Q1")]);
    assert!(pdf.contains("+KitionTestHei ") && pdf.contains("/FontFile2"), "embedded under its own name");
    assert!(reads_back(&pdf, "中文标题 Q1"), "its text is read back, its Latin letters too");
    assert!(!pdf.contains("/Helvetica"), "all of it is in the lent face");
    assert!((text_width(hei, 10.0, "中文") - 2.0 * text_width(hei, 10.0, "中")).abs() < 0.01);

    // A licence that forbids embedding, and CFF outlines: drawn, and read back all the same.
    let kai = TextFont::named(Font::Helvetica, "测试楷体");
    let yuan = TextFont::named(Font::HelveticaBoldOblique, "测试圆体");
    let pdf = page(&[(kai, "楷体中文"), (yuan, "圆体标题")]);
    assert!(!pdf.contains("/FontFile"), "no font file is in the PDF");
    assert_eq!(pdf.matches("/Subtype /Type3").count(), 2);
    assert!(reads_back(&pdf, "楷体中文圆体标题"));

    // A character the text's own face lacks is not drawn in a face lent for other text.
    let song = TextFont::named(Font::TimesBold, "Kition Test Song");
    let texts = [(song, "Total 合计"), (Font::Helvetica.into(), "Total 合计")];
    assert!(!can_draw('合'), "the lent faces that have it are for the text that names them");
    let pdf = page(&texts);
    assert!(!pdf.contains("+KitionTestHei ") && !pdf.contains("/Type3"));
    // It is an empty box, and the character when it is copied.
    assert!(!pdf.contains("(?) Tj") && reads_back(&pdf, "合"));
    // It comes from the face the kit brings; the rest stays in its own.
    fonts_from_package();
    let droid = "droid-sans-fallback/DroidSansFallbackFull.ttf";
    assert!(add_package_font("no-font/NoFont.ttf", font_file(droid)).is_none(), "the kit brings no such file");
    assert!(add_package_font(droid, font_file(droid)).is_some());
    assert!(can_draw('合'));
    let pdf = page(&texts);
    assert!(pdf.contains("+DroidSansFallback ") && !pdf.contains("+KitionTestHei ") && !pdf.contains("/Type3"));
    assert!(pdf.contains("+KitionTestSong ") && reads_back(&pdf, "合计"), "its own face draws its Latin letters");
    assert!(pdf.contains("(Total ) Tj"), "Helvetica draws its own letters");
    // Text that names a lent face keeps to it, whatever the kit brings.
    let pdf = page(&[(yuan, "Total 合计 斜体"), (hei, "Total 合计"), (kai, "合计")]);
    assert!(reads_back(&pdf, "合计斜体") && !pdf.contains("+DroidSansFallback "));

    // More glyphs than one Type 3 font holds.
    let many: String = (0x4E00u32..0x4E00 + 1000).filter_map(char::from_u32).filter(|c| text_width(kai, 1.0, &c.to_string()) > 0.0).collect();
    let pdf = page(&[(kai, &many), (kai, "一"), (kai, "一"), (kai, "一"), (kai, "一")]);
    assert!(pdf.contains("_1 ") && pdf.matches("/Subtype /Type3").count() >= 2);
}
