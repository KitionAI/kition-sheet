//! A line of text as it stands on the page, from left to right: right-to-left words in that order, Arabic
//! letters in the forms that join them to their neighbours, and nothing for the characters that only
//! say how others are set. What draws text a character at a time draws this.

use std::borrow::Cow;

use unicode_bidi::{BidiClass, BidiInfo, bidi_class};

/// `text`, one line, as it is drawn.
pub fn in_order(text: &str) -> Cow<'_, str> {
    if text.is_ascii() || !text.chars().any(|c| is_right_to_left(c) || is_unseen(c)) {
        return Cow::Borrowed(text);
    }
    let joined = joined(text);
    if !joined.chars().any(is_right_to_left) {
        return Cow::Owned(joined.chars().filter(|c| !is_unseen(*c)).collect());
    }
    let info = BidiInfo::new(&joined, None);
    let mut shown = String::with_capacity(joined.len());
    for paragraph in &info.paragraphs {
        let (levels, runs) = info.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let right_to_left = levels.get(run.start).is_some_and(|level| level.is_rtl());
            let part = joined.get(run).unwrap_or_default().chars().filter(|c| !is_unseen(*c));
            if right_to_left { shown.extend(part.rev().map(mirrored)) } else { shown.extend(part) }
        }
    }
    Cow::Owned(shown)
}

/// The letters a joined form of [`in_order`] stands for, the first and, for the one form of two, the
/// second: what a text holds, and what is drawn in a font without the form.
pub(crate) fn letters_of(form: char) -> Option<(char, Option<char>)> {
    let code = u32::from(form);
    if !matches!(code, 0xFB50..=0xFEFC) {
        return None;
    }
    if let Some((alef, _)) = LAM_ALEF.iter().find(|(_, first)| (*first..first + 2).contains(&code)) {
        return Some((LAM, Some(*alef)));
    }
    FORMS.iter().find(|(_, first, count)| (*first..first + count).contains(&code)).map(|(letter, ..)| (*letter, None))
}

/// Characters that take no room and leave no ink: joiners, directions, variation selectors.
pub fn is_unseen(c: char) -> bool {
    matches!(u32::from(c), 0x61C | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0xE0100..=0xE01EF)
}

fn is_right_to_left(c: char) -> bool {
    matches!(u32::from(c), 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x1_0800..=0x1_0FFF | 0x1_E800..=0x1_EFFF)
}

const LAM: char = '\u{644}';
const TATWEEL: char = '\u{640}';
const JOINER: char = '\u{200D}';
const NON_JOINER: char = '\u{200C}';

/// Arabic letters (also of Persian, Urdu and others) with the first of their forms and how many there are:
/// alone, then after a letter that joins, then before one, then between two (Unicode's presentation forms).
#[rustfmt::skip]
const FORMS: &[(char, u32, u32)] = &[
    ('\u{621}', 0xfe80, 1), ('\u{622}', 0xfe81, 2), ('\u{623}', 0xfe83, 2), ('\u{624}', 0xfe85, 2), ('\u{625}', 0xfe87, 2), ('\u{626}', 0xfe89, 4),
    ('\u{627}', 0xfe8d, 2), ('\u{628}', 0xfe8f, 4), ('\u{629}', 0xfe93, 2), ('\u{62a}', 0xfe95, 4), ('\u{62b}', 0xfe99, 4), ('\u{62c}', 0xfe9d, 4),
    ('\u{62d}', 0xfea1, 4), ('\u{62e}', 0xfea5, 4), ('\u{62f}', 0xfea9, 2), ('\u{630}', 0xfeab, 2), ('\u{631}', 0xfead, 2), ('\u{632}', 0xfeaf, 2),
    ('\u{633}', 0xfeb1, 4), ('\u{634}', 0xfeb5, 4), ('\u{635}', 0xfeb9, 4), ('\u{636}', 0xfebd, 4), ('\u{637}', 0xfec1, 4), ('\u{638}', 0xfec5, 4),
    ('\u{639}', 0xfec9, 4), ('\u{63a}', 0xfecd, 4), ('\u{641}', 0xfed1, 4), ('\u{642}', 0xfed5, 4), ('\u{643}', 0xfed9, 4), ('\u{644}', 0xfedd, 4),
    ('\u{645}', 0xfee1, 4), ('\u{646}', 0xfee5, 4), ('\u{647}', 0xfee9, 4), ('\u{648}', 0xfeed, 2), ('\u{649}', 0xfeef, 2), ('\u{64a}', 0xfef1, 4),
    ('\u{671}', 0xfb50, 2), ('\u{677}', 0xfbdd, 1), ('\u{679}', 0xfb66, 4), ('\u{67a}', 0xfb5e, 4), ('\u{67b}', 0xfb52, 4), ('\u{67e}', 0xfb56, 4),
    ('\u{67f}', 0xfb62, 4), ('\u{680}', 0xfb5a, 4), ('\u{683}', 0xfb76, 4), ('\u{684}', 0xfb72, 4), ('\u{686}', 0xfb7a, 4), ('\u{687}', 0xfb7e, 4),
    ('\u{688}', 0xfb88, 2), ('\u{68c}', 0xfb84, 2), ('\u{68d}', 0xfb82, 2), ('\u{68e}', 0xfb86, 2), ('\u{691}', 0xfb8c, 2), ('\u{698}', 0xfb8a, 2),
    ('\u{6a4}', 0xfb6a, 4), ('\u{6a6}', 0xfb6e, 4), ('\u{6a9}', 0xfb8e, 4), ('\u{6ad}', 0xfbd3, 4), ('\u{6af}', 0xfb92, 4), ('\u{6b1}', 0xfb9a, 4),
    ('\u{6b3}', 0xfb96, 4), ('\u{6ba}', 0xfb9e, 2), ('\u{6bb}', 0xfba0, 4), ('\u{6be}', 0xfbaa, 4), ('\u{6c0}', 0xfba4, 2), ('\u{6c1}', 0xfba6, 4),
    ('\u{6c5}', 0xfbe0, 2), ('\u{6c6}', 0xfbd9, 2), ('\u{6c7}', 0xfbd7, 2), ('\u{6c8}', 0xfbdb, 2), ('\u{6c9}', 0xfbe2, 2), ('\u{6cb}', 0xfbde, 2),
    ('\u{6cc}', 0xfbfc, 4), ('\u{6d0}', 0xfbe4, 4), ('\u{6d2}', 0xfbae, 2), ('\u{6d3}', 0xfbb0, 2),
];

/// Lam and an alef are one letter: the alef, and the form alone; the next one is that after a letter that joins.
const LAM_ALEF: &[(char, u32)] = &[('\u{622}', 0xfef5), ('\u{623}', 0xfef7), ('\u{625}', 0xfef9), ('\u{627}', 0xfefb)];

fn forms_of(c: char) -> Option<(u32, u32)> {
    FORMS.binary_search_by_key(&c, |(letter, ..)| *letter).ok().and_then(|at| FORMS.get(at)).map(|(_, first, count)| (*first, *count))
}

/// Whether a character between two letters leaves them joined: vowel signs, and those that say a direction.
fn is_passed_over(c: char) -> bool {
    c != JOINER && c != NON_JOINER && (is_unseen(c) || matches!(bidi_class(c), BidiClass::NSM | BidiClass::BN))
}

/// `text` with every Arabic letter in the form its neighbours give it.
fn joined(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let takes_from_before = |c: char| c == TATWEEL || c == JOINER || forms_of(c).is_some_and(|(_, count)| count >= 2);
    let mut out = String::with_capacity(text.len());
    let mut joins = false;
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        let Some((first, count)) = forms_of(c) else {
            out.push(c);
            if !is_passed_over(c) {
                joins = c == TATWEEL || c == JOINER;
            }
            continue;
        };
        if c == LAM
            && let Some((_, both)) = LAM_ALEF.iter().find(|(alef, _)| chars.get(at) == Some(alef))
        {
            out.extend(char::from_u32(both + u32::from(joins)));
            joins = false;
            at += 1;
            continue;
        }
        let next = chars.iter().skip(at).copied().find(|c| !is_passed_over(*c));
        let before = joins && count >= 2;
        let after = count == 4 && next.is_some_and(takes_from_before);
        out.extend(char::from_u32(first + u32::from(before) + 2 * u32::from(after)));
        joins = after;
    }
    out
}

/// A bracket in right-to-left text opens the other way.
fn mirrored(c: char) -> char {
    const PAIRS: &[(char, char)] =
        &[('(', ')'), ('[', ']'), ('{', '}'), ('<', '>'), ('\u{ab}', '\u{bb}'), ('\u{2039}', '\u{203a}'), ('\u{2264}', '\u{2265}')];
    PAIRS.iter().find_map(|(open, close)| if c == *open { Some(*close) } else { (c == *close).then_some(*open) }).unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_left_to_right_is_as_it_was() {
        for text in ["", "Total (12)", "\u{5408}\u{8ba1} \u{2460}", "caf\u{e9} \u{1f680}"] {
            assert!(matches!(in_order(text), Cow::Borrowed(same) if same == text));
        }
        assert_eq!(in_order("\u{2764}\u{fe0f}!"), "\u{2764}!", "a variation selector shows nothing");
    }

    #[test]
    fn right_to_left_words_run_from_the_right() {
        assert_eq!(in_order("\u{5e9}\u{5dc}\u{5d5}\u{5dd} (12)"), "(12) \u{5dd}\u{5d5}\u{5dc}\u{5e9}");
        assert_eq!(in_order("Total \u{5e9}\u{5dc} 12"), "Total 12 \u{5dc}\u{5e9}");
    }

    #[test]
    fn arabic_letters_join_their_neighbours() {
        // Seen, lam and alef as one, meem alone after the alef; from the right.
        assert_eq!(in_order("\u{633}\u{644}\u{627}\u{645}"), "\u{fee1}\u{fefc}\u{feb3}");
        // Beh three times: at the start, between, at the end.
        assert_eq!(in_order("\u{628}\u{628}\u{628}"), "\u{fe90}\u{fe92}\u{fe91}");
        assert_eq!(in_order("\u{628}\u{64e}\u{628}"), "\u{fe90}\u{64e}\u{fe91}", "over a vowel sign");
        assert_eq!(in_order("\u{628}\u{200c}\u{628}"), "\u{fe8f}\u{fe8f}", "not over a non-joiner");
        // Persian: peh, gaf and yeh.
        assert_eq!(in_order("\u{67e}\u{6af}\u{6cc}"), "\u{fbfd}\u{fb95}\u{fb58}");
    }

    #[test]
    fn a_joined_form_stands_for_its_letters() {
        assert_eq!(letters_of('\u{fefc}'), Some(('\u{644}', Some('\u{627}'))));
        assert_eq!(letters_of('\u{fe92}'), Some(('\u{628}', None)));
        assert_eq!(letters_of('\u{628}'), None);
        assert!(FORMS.is_sorted_by_key(|(letter, ..)| *letter));
    }
}
