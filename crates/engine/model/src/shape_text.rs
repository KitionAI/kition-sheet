//! A drawing shape's text (`crate::stored::TextBody`): its runs kept in one form
//! (adjacent runs that say the same are one, no empty run), and new plain text put into a
//! body so that the characters it keeps keep their looks.

use crate::stored::{Paragraph, Run, RunKind, RunProps, TextBody};

/// The paragraphs' runs in one form: adjacent text runs with the same properties are one run, and
/// a run without characters is left out. A body read from a file, or edited, is put in this
/// form, which is also the form its characters and marks take in a KDM text field.
pub fn normalize(body: &mut TextBody) {
    for p in &mut body.paragraphs {
        let mut runs: Vec<Run> = Vec::with_capacity(p.runs.len());
        for r in std::mem::take(&mut p.runs) {
            if r.content().is_empty() {
                continue;
            }
            match runs.last_mut() {
                Some(last) if last.kind == RunKind::Text && r.kind == RunKind::Text && last.props == r.props => last.text.push_str(&r.text),
                _ => runs.push(r),
            }
        }
        p.runs = runs;
    }
}

/// One character of a body's text: the character, the paragraph it is in, and the run it comes
/// from (`None` for a paragraph's end, `\n`).
#[derive(Clone, Copy)]
struct Char {
    c: char,
    para: usize,
    run: Option<usize>,
}

/// `body` holding `text` (paragraphs separated by `\n`, a line break `U+000B`) instead of its own
/// text: the characters the two texts share at their start and at their end keep their runs and
/// paragraphs, and the characters typed between them take the run of the character before them
/// (or after them, at the start) and its paragraph's properties. The frame is kept. Plain text
/// put into a body without paragraphs is [`TextBody::plain`]'s.
pub fn retext(body: &TextBody, text: &str) -> TextBody {
    if body.paragraphs.is_empty() && text.is_empty() {
        return body.clone();
    }
    // The old text's characters, with their paragraphs and runs.
    let mut runs: Vec<(&Run, usize)> = Vec::new();
    let mut chars: Vec<Char> = Vec::new();
    for (pi, p) in body.paragraphs.iter().enumerate() {
        if pi > 0 {
            chars.push(Char { c: '\n', para: pi - 1, run: None });
        }
        for r in &p.runs {
            runs.push((r, pi));
            let at = runs.len() - 1;
            chars.extend(r.content().chars().map(|c| Char { c, para: pi, run: Some(at) }));
        }
    }
    let old: Vec<char> = chars.iter().map(|c| c.c).collect();
    let new: Vec<char> = text.chars().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let last_para = body.paragraphs.len().saturating_sub(1);
    // Where typed characters take their look from: the character before the edit's, else the
    // first one it replaces or the one after it.
    let typed = chars[..start].iter().rev().chain(chars[start..].iter()).find(|c| c.run.is_some()).copied();
    let mut out: Vec<Char> = chars[..start].to_vec();
    for &c in &new[start..new.len() - end] {
        let (para, run) = typed.map_or((last_para, None), |t| (t.para, t.run));
        out.push(Char { c, para, run: if c == '\n' { None } else { run } });
    }
    out.extend_from_slice(&chars[old.len() - end..]);
    // The paragraph each line takes its properties from: its first character's, else the one
    // after the paragraph end that started it, else the last.
    let breaks: Vec<usize> = out.iter().filter(|c| c.c == '\n').map(|c| c.para).collect();
    let mut paragraphs = Vec::new();
    for (li, line) in out.split(|c| c.c == '\n').enumerate() {
        let pi = line
            .first()
            .map(|c| c.para)
            .or_else(|| li.checked_sub(1).and_then(|k| breaks.get(k)).map(|p| (p + 1).min(last_para)))
            .unwrap_or(last_para);
        let mut para = body.paragraphs.get(pi).map(Paragraph::without_runs).unwrap_or_default();
        let mut k = 0;
        while k < line.len() {
            let from = line[k].run;
            let n = line[k..].iter().take_while(|c| c.run == from).count();
            let piece: String = line[k..k + n].iter().map(|c| c.c).collect();
            let source = from.and_then(|i| runs.get(i)).map(|(r, _)| *r);
            let props = source.map(|r| r.props.clone()).unwrap_or_default();
            para.runs.extend(pieces(&piece, source, props));
            k += n;
        }
        paragraphs.push(para);
    }
    let mut out = TextBody { paragraphs, ..body.frame() };
    normalize(&mut out);
    out
}

/// The runs `piece` (characters taken from `source`, or typed with `props`) is: line breaks are
/// break runs; a field whose characters are all kept stays that field.
fn pieces(piece: &str, source: Option<&Run>, props: RunProps) -> Vec<Run> {
    if let Some(r) = source
        && r.kind != RunKind::Text
        && r.content() == piece
    {
        return vec![r.clone()];
    }
    let mut out = Vec::new();
    for (i, part) in piece.split('\u{b}').enumerate() {
        if i > 0 {
            out.push(Run { kind: RunKind::Break, props: props.clone(), ..Run::default() });
        }
        if !part.is_empty() {
            out.push(Run::with(part, props.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stored::{Align, ParaProps};

    fn bold() -> RunProps {
        RunProps { bold: Some(true), font_size: Some(14.0), ..RunProps::default() }
    }

    fn body() -> TextBody {
        TextBody {
            paragraphs: vec![
                Paragraph {
                    props: ParaProps { align: Some(Align::Center), ..ParaProps::default() },
                    runs: vec![Run::with("Title", bold()), Run::new(" and more")],
                    ..Paragraph::default()
                },
                Paragraph { end_props: RunProps { font_size: Some(8.0), ..RunProps::default() }, ..Paragraph::default() },
            ],
            vertical_align: Some(crate::stored::VerticalAlign::Center),
            ..TextBody::default()
        }
    }

    #[test]
    fn kept_characters_keep_their_runs_and_typed_ones_take_the_run_before() {
        let b = body();
        assert_eq!(retext(&b, &b.text()), b);
        let t = retext(&b, "Titles and more\n");
        assert_eq!(t.paragraphs[0].runs, vec![Run::with("Titles", bold()), Run::new(" and more")]);
        assert_eq!(
            (t.vertical_align, t.paragraphs[0].props.align, t.paragraphs[1].end_props.font_size),
            (b.vertical_align, Some(Align::Center), Some(8.0))
        );
        // At the start, typed characters take the first run's look.
        let t = retext(&b, "New");
        assert_eq!(t.paragraphs.len(), 1);
        assert_eq!(t.paragraphs[0].runs, vec![Run::with("New", bold())]);
        // A new paragraph keeps the one it was split from; a line break is a break run.
        let t = retext(&b, "Title\u{b} and more\nx\n");
        assert_eq!(t.paragraphs.len(), 3);
        assert_eq!(t.paragraphs[0].runs[1], Run { kind: RunKind::Break, props: bold(), ..Run::default() });
    }

    #[test]
    fn plain_text_into_no_body_is_plain() {
        assert_eq!(retext(&TextBody::default(), "a\n\nb"), TextBody::plain("a\n\nb"));
        assert_eq!(retext(&TextBody::default(), ""), TextBody::default());
    }

    #[test]
    fn normalizing_joins_runs_alike_and_drops_empty_ones() {
        let mut b = TextBody {
            paragraphs: vec![Paragraph { runs: vec![Run::new("a"), Run::new(""), Run::new("b")], ..Paragraph::default() }],
            ..TextBody::default()
        };
        normalize(&mut b);
        assert_eq!(b, TextBody::plain("ab"));
    }
}
