use super::*;

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}
fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// Parses the xref table back and checks each in-use entry points at `N 0 obj`.
fn check_xref(pdf: &[u8]) -> usize {
    let sx = rfind(pdf, b"startxref\n").unwrap();
    let rest = std::str::from_utf8(&pdf[sx + 10..]).unwrap();
    let off: usize = rest.lines().next().unwrap().trim().parse().unwrap();
    assert!(pdf[off..].starts_with(b"xref\n"), "startxref points at xref");
    let table = std::str::from_utf8(&pdf[off..sx]).unwrap();
    let mut lines = table.lines();
    assert_eq!(lines.next(), Some("xref"));
    let hdr: Vec<usize> = lines.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
    assert_eq!(hdr[0], 0);
    let count = hdr[1];
    let mut checked = 0;
    for i in 0..count {
        let e = lines.next().unwrap();
        assert_eq!(e.len(), 19, "entry `{e}` (20 bytes with newline)");
        let o: usize = e[..10].parse().unwrap();
        if e.trim_end().ends_with('n') {
            let want = format!("{i} 0 obj");
            assert!(pdf[o..].starts_with(want.as_bytes()), "object {i} at {o}");
            checked += 1;
        }
    }
    assert!(table.contains("trailer"));
    assert!(table.contains(&format!("/Size {count}")));
    checked
}

#[test]
fn minimal_document() {
    let pdf = PdfDoc::new().finish();
    assert!(pdf.starts_with(b"%PDF-1.7"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    assert!(check_xref(&pdf) >= 5);
}

#[test]
fn drawing_and_text() {
    let mut d = PdfDoc::new();
    d.info.title = "Report (Q1)".into();
    let p = d.add_page(612.0, 792.0);
    p.fill_rect(10.0, 10.0, 100.0, 20.0, [255, 255, 0]);
    p.rect_stroke(10.0, 10.0, 100.0, 20.0, 0.5, [0, 0, 0]);
    p.stroke_line(0.0, 0.0, 612.0, 792.0, 1.0, [255, 0, 0]);
    p.stroke_line_dashed(0.0, 5.0, 100.0, 5.0, 1.0, [0, 0, 0], &[3.0, 2.0]);
    p.polygon(&[[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]], Some([0, 0, 255]), Some(([0, 0, 0], 1.0)));
    p.circle(300.0, 300.0, 20.0, Some([0, 128, 0]), None);
    p.save();
    p.clip_rect(0.0, 0.0, 50.0, 50.0);
    p.text(72.0, 72.0, 12.0, Font::Helvetica, [0, 0, 0], "Hello (world) \\ café €5");
    p.restore();
    p.text_rotated(100.0, 100.0, 9.0, Font::TimesBold, [0, 0, 0], "Up", -std::f32::consts::FRAC_PI_2);
    let p2 = d.add_page(842.0, 595.0);
    p2.text(10.0, 20.0, 10.0, Font::CourierBold, [0, 0, 0], "Second");
    assert_eq!(d.page_count(), 2);
    let pdf = d.finish();
    check_xref(&pdf);
    assert!(find(&pdf, b"(Hello \\(world\\) \\\\ caf\\351 \\2005) Tj").is_some());
    assert!(find(&pdf, b"(Second) Tj").is_some());
    assert!(find(&pdf, b"/BaseFont /Helvetica /Encoding /WinAnsiEncoding").is_some());
    assert!(find(&pdf, b"/BaseFont /Courier-Bold").is_some());
    assert!(find(&pdf, b"/BaseFont /Times-Bold").is_some());
    assert!(find(&pdf, b"/Count 2").is_some());
    assert!(find(&pdf, b"/MediaBox [0 0 842 595]").is_some());
    assert!(find(&pdf, b"/Title (Report \\(Q1\\))").is_some());
    // Top-left origin: a line from (0,0) starts at the top of the page.
    assert!(find(&pdf, b"0 792 m 612 0 l S").is_some());
}

#[test]
fn images_with_alpha() {
    let mut d = PdfDoc::new();
    let p = d.add_page(200.0, 200.0);
    let mut px = Vec::new();
    for i in 0..16u8 {
        px.extend_from_slice(&[i * 10, 0, 0, if i < 8 { 255 } else { 128 }]);
    }
    p.image_rgba(10.0, 10.0, 40.0, 40.0, &px, 4, 4);
    p.image_rgba(10.0, 10.0, 40.0, 40.0, &[255; 16], 2, 2); // opaque: no mask
    p.image_rgba(0.0, 0.0, 1.0, 1.0, &[1, 2, 3], 4, 4); // too short: ignored
    let pdf = d.finish();
    check_xref(&pdf);
    assert!(find(&pdf, b"/SMask").is_some());
    assert!(find(&pdf, b"/Im1 Do").is_some());
    assert!(find(&pdf, b"/Im2 Do").is_some());
    assert!(find(&pdf, b"/Im3").is_none());
}

#[test]
fn run_length_roundtrip() {
    fn decode(d: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < d.len() {
            let l = d[i];
            i += 1;
            if l == 128 {
                break;
            } else if l < 128 {
                out.extend_from_slice(&d[i..i + l as usize + 1]);
                i += l as usize + 1;
            } else {
                out.extend(std::iter::repeat_n(d[i], 257 - l as usize));
                i += 1;
            }
        }
        out
    }
    let cases: Vec<Vec<u8>> = vec![
        vec![],
        vec![1],
        vec![1, 1],
        vec![1, 2, 3, 3, 3, 3, 4, 5, 5],
        (0..1000).map(|i| (i / 7) as u8).collect(),
        (0..1000).map(|i| (i * 31 % 251) as u8).collect(),
        vec![9; 300],
    ];
    for c in cases {
        assert_eq!(decode(&run_length(&c)), c);
    }
}

#[test]
fn widths() {
    assert!((text_width(Font::Helvetica, 10.0, "Hello") - 22.78).abs() < 0.01);
    assert!(text_width(Font::HelveticaBold, 10.0, "Hello") > text_width(Font::Helvetica, 10.0, "Hello"));
    assert_eq!(text_width(Font::Courier, 10.0, "abc"), 18.0);
    assert!(text_width(Font::TimesRoman, 12.0, "é") > 0.0);
    assert_eq!(text_width(Font::Helvetica, 10.0, ""), 0.0);
    assert_eq!(Font::family_for("Calibri"), Family::Sans);
    assert_eq!(Font::family_for("Times New Roman"), Family::Serif);
    assert_eq!(Font::family_for("Consolas"), Family::Mono);
    assert_eq!(Font::styled(Family::Serif, true, true), Font::TimesBoldItalic);
}

#[test]
fn hostile_inputs_never_panic() {
    let mut d = PdfDoc::new();
    let p = d.add_page(f32::NAN, -5.0);
    p.text(f32::INFINITY, f32::NAN, 1e30, Font::Helvetica, [0, 0, 0], "x");
    p.fill_rect(0.0, 0.0, -1.0, 5.0, [0, 0, 0]);
    p.polygon(&[], None, None);
    p.circle(0.0, 0.0, -3.0, Some([0, 0, 0]), None);
    p.restore();
    p.restore();
    p.save();
    p.image_rgba(0.0, 0.0, 10.0, 10.0, &[], u32::MAX, u32::MAX);
    let pdf = d.finish();
    check_xref(&pdf);
}

/// Chinese text needs a font the host adds: without one it shows `?`; with one, the PDF embeds
/// a subset of it (a CID font with a ToUnicode map), and the subset is itself a valid font.
#[test]
fn chinese_text_embeds_a_subset_of_an_added_font() {
    let font =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources/fonts/droid-sans-fallback/DroidSansFallbackFull.ttf");
    let Ok(bytes) = std::fs::read(font) else { return };
    assert!(!add_font(b"not a font"));
    assert!(add_font(&bytes));
    assert!(can_draw('汉'));
    // A whole em, like the font's own advance.
    assert!((text_width(Font::Helvetica, 10.0, "汉字") - 20.0).abs() < 0.5, "{}", text_width(Font::Helvetica, 10.0, "汉字"));
    let mut d = PdfDoc::new();
    let p = d.add_page(612.0, 792.0);
    p.text(72.0, 72.0, 12.0, Font::Helvetica, [0, 0, 0], "Total 汉字 合计");
    p.text(72.0, 92.0, 12.0, Font::HelveticaBold, [0, 0, 0], "汉");
    let pdf = d.finish();
    assert!(check_xref(&pdf) >= 10);
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/Subtype /CIDFontType2") && text.contains("/Encoding /Identity-H") && text.contains("/ToUnicode"));
    assert!(text.contains("<6C49>"), "the ToUnicode map names 汉 (U+6C49)");
    assert!(text.contains("/F1 12 Tf") && text.contains("(Total ) Tj"));
    // The embedded file is a font of its own: the glyphs it shows and .notdef.
    let start = find(&pdf, b"/Length1 ").unwrap();
    let digits: String = pdf[start + 9..].iter().take_while(|b| b.is_ascii_digit()).map(|b| char::from(*b)).collect();
    let len: usize = digits.parse().unwrap();
    let body = find(&pdf[start..], b"stream\n").unwrap() + start + 7;
    let sub = TrueType::parse(pdf[body..body + len].to_vec()).expect("the subset parses");
    assert!(sub.advance(1) > 0);
}

/// A radical of Chinese characters, which text copied out of a PDF often holds for the ideograph, is
/// drawn with the ideograph by a font without it, and is the ideograph in the PDF's text.
#[test]
fn a_radical_is_drawn_with_the_ideograph_it_looks_like() {
    let (radicals, ideographs) = ("\u{2f45}\u{2f2f}\u{2ed3}", "\u{65b9}\u{5de5}\u{957f}");
    let has = |c: char| ideographs.contains(c);
    assert_eq!(radicals.chars().map(|c| truetype::drawn_as(c, has)).collect::<String>(), ideographs);
    assert_eq!(truetype::drawn_as('\u{2f45}', |_| false), '\u{2f45}', "a font with neither");
    assert_eq!(truetype::drawn_as('\u{2f45}', |_| true), '\u{2f45}', "a font with a glyph of its own");

    let font =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources/fonts/droid-sans-fallback/DroidSansFallbackFull.ttf");
    let Ok(bytes) = std::fs::read(font) else { return };
    assert!(add_font(&bytes) && can_draw('\u{2f45}'));
    let page = |text: &str| {
        let mut d = PdfDoc::new();
        d.add_page(612.0, 792.0).text(72.0, 72.0, 12.0, Font::Helvetica, [0, 0, 0], text);
        d.finish()
    };
    assert_eq!(text_width(Font::Helvetica, 10.0, radicals), text_width(Font::Helvetica, 10.0, ideographs));
    assert!(page(radicals) == page(ideographs), "the same glyphs, and the same text to find and copy");
}

/// Signs and emoji are drawn in the faces compiled in, and a character no font has as an empty box; each is
/// itself in the PDF's text.
#[test]
fn signs_are_drawn_and_what_no_font_has_is_a_box() {
    let mut d = PdfDoc::new();
    let nobody = ['\u{10fffd}', '\u{378}'];
    d.add_page(612.0, 792.0).text(72.0, 72.0, 12.0, Font::Helvetica, [0, 0, 0], "Go \u{27a4} \u{1f680}\u{fe0f} \u{2705} \u{10fffd}\u{378}");
    let pdf = d.finish();
    assert!(check_xref(&pdf) >= 10);
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("(Go ) Tj") && !text.contains("?) Tj"), "no question mark for a sign");
    for shown in ["<27A4>", "<D83DDE80>", "<2705>", "<DBFFDFFD>", "<0378>"] {
        assert!(text.contains(shown), "the ToUnicode maps name {shown}");
    }
    assert!(!text.contains("<FE0F>"));
    assert!(can_draw('\u{27a4}') && can_draw('\u{1f680}') && can_draw('\u{fe0f}') && nobody.iter().all(|c| !can_draw(*c)));
    assert!(text_width(Font::Helvetica, 10.0, "\u{378}") > 2.0 && text_width(Font::Helvetica, 10.0, "\u{fe0f}") == 0.0);
}

/// Arabic is drawn from the right with its letters joined, and is the letters typed in the PDF's text.
#[test]
fn arabic_is_joined_and_reads_as_its_letters() {
    let font =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources/fonts/noto-sans-arabic/NotoSansArabic-Variable.ttf");
    let Ok(bytes) = std::fs::read(font) else { return };
    assert!(add_font(&bytes) && can_draw('\u{633}') && can_draw('\u{feb3}'));
    let mut d = PdfDoc::new();
    d.add_page(612.0, 792.0).text(72.0, 72.0, 12.0, Font::Helvetica, [0, 0, 0], "\u{633}\u{644}\u{627}\u{645}");
    let pdf = d.finish();
    let text = String::from_utf8_lossy(&pdf);
    // From the left: meem, lam with alef, seen.
    let maps: Vec<usize> = ["<0001> <0645>", "<0002> <06440627>", "<0003> <0633>"].iter().map(|map| text.find(map).unwrap_or(usize::MAX)).collect();
    assert!(maps.is_sorted() && maps.last() != Some(&usize::MAX), "{maps:?}");
}

/// Thai tone marks stand on the vowel above their letter; the Hindi vowel sign left of its letter is after it in the
/// PDF's text.
#[test]
fn thai_marks_stand_on_vowels_and_hindi_reads_as_typed() {
    let file = |path: &str| std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources/fonts").join(path));
    let (Ok(thai), Ok(hindi)) = (file("noto-sans-thai/NotoSansThai-Variable.ttf"), file("noto-sans-devanagari/NotoSansDevanagari-Variable.ttf"))
    else {
        return;
    };
    assert!(add_font(&thai) && add_font(&hindi));
    let page = |text: &str| {
        let mut d = PdfDoc::new();
        d.add_page(612.0, 792.0).text(72.0, 72.0, 10.0, Font::Helvetica, [0, 0, 0], text);
        let pdf = d.finish();
        check_xref(&pdf);
        String::from_utf8_lossy(&pdf).into_owned()
    };
    let raised = |text: &str| page(text).lines().filter_map(|line| line.strip_suffix(" Ts")?.parse::<f32>().ok()).collect::<Vec<_>>();
    // Over a vowel, and over the ring of the vowel AM; not on the letter alone. The next text is back on its line.
    for (text, from, to) in [("\u{e17}\u{e35}\u{e48}", 1.5, 2.2), ("\u{e19}\u{e49}\u{e33}", 1.5, 2.2)] {
        let raised = raised(text);
        assert!(raised.len() == 2 && raised[0] > from && raised[0] < to && raised[1] == 0.0, "{text}: {raised:?}");
    }
    assert!(raised("\u{e1b}\u{e48}\u{e32} \u{e44}\u{e17}\u{e22}").is_empty());

    let text = page("\u{939}\u{93f}\u{928}");
    assert!(text.contains("<000100020003> Tj"));
    let maps: Vec<usize> = ["<0001> <0939>", "<0002> <093F>", "<0003> <0928>"].iter().map(|map| text.find(map).unwrap_or(usize::MAX)).collect();
    assert!(maps.is_sorted() && maps.last() != Some(&usize::MAX), "{maps:?}");
}

/// The fonts of one script and of signs draw what they are for: not their Latin, and no emoji.
#[test]
fn fonts_of_signs_are_tried_for_signs() {
    let of = |name: &str| TriedFor::of(name);
    assert_eq!(["Noto Sans Symbols 2", "NotoSansSymbolsRegular", "Noto Sans Math"].map(of), [TriedFor::Signs; 3]);
    assert_eq!((of("noto sans thai"), of("NotoSansDevanagariRegular")), (TriedFor::Thai, TriedFor::Devanagari));
    assert_eq!(["Noto Sans Arabic", "Carlito", "NotoSansSC"].map(of), [TriedFor::All; 3]);
    let taken = |kind: TriedFor, text: &str| text.chars().filter(|c| kind.takes(*c)).collect::<String>();
    let text = "A1\u{e9}\u{e17}\u{939}\u{2714}\u{2726}\u{1f680}\u{2b50}\u{1d465}\u{4e00}";
    assert_eq!(taken(TriedFor::Signs, text), "\u{2714}\u{2726}\u{1d465}\u{4e00}");
    assert_eq!((taken(TriedFor::Thai, text), taken(TriedFor::Devanagari, text)), ("\u{e17}".into(), "\u{939}".into()));
    assert_eq!(taken(TriedFor::All, text), text);
}

/// A malformed font is refused, never trusted (cut short, wrong tables).
#[test]
fn malformed_fonts_are_refused() {
    assert!(TrueType::parse(vec![]).is_none());
    assert!(TrueType::parse(vec![0, 1, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0]).is_none());
    let mut header = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    header.extend_from_slice(b"head");
    header.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 200, 0, 0, 0, 54]);
    assert!(TrueType::parse(header).is_none());
}
