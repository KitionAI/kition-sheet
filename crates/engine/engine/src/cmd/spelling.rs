//! Spelling: checks text cells against the system word list (`/usr/share/dict/words` on macOS
//! and Linux; nothing is bundled), or the word list `KITION_SHEET_WORDS` names (one word a line,
//! for a machine with none), plus a user dictionary kept in the engine preferences. A hosted
//! session reads nothing of the machine it runs on (KHP section 10.6), so it has no word list.

use std::collections::HashSet;
use std::sync::OnceLock;

use kition_sheet_core::{RangeRef, Value};
use serde_json::{Value as Json, json};

use super::*;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "spelling.check", "Spelling", ["Review", "Proofing"], None, "{range?, sheet?} → misspelled words with cells and suggestions", has_doc, spelling),
        cmd!(noundo "spelling.addToDictionary", "Add to Dictionary", [], None, "{word}", has_doc, add_word),
        cmd!("spelling.change", "Change", [], None, "{cell, word, to, all?: bool}", has_doc, change),
        cmd!(query "spelling.thesaurus", "Thesaurus", ["Review", "Proofing"], None, "{word} → related words (words sharing the stem in the dictionary)", has_doc, thesaurus),
    ]
}

/// The word list `s` checks against: the system's, or none for a hosted session.
fn dictionary(s: &Session) -> &'static HashSet<String> {
    static NONE: OnceLock<HashSet<String>> = OnceLock::new();
    if s.hosted() {
        return NONE.get_or_init(HashSet::new);
    }
    system_words()
}

fn system_words() -> &'static HashSet<String> {
    static DICT: OnceLock<HashSet<String>> = OnceLock::new();
    DICT.get_or_init(|| {
        // Nothing is read on the web (no system word list), so `set` stays as made there.
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut set = HashSet::new();
        #[cfg(not(target_arch = "wasm32"))]
        for path in std::env::var_os("KITION_SHEET_WORDS")
            .map(std::path::PathBuf::from)
            .into_iter()
            .chain(["/usr/share/dict/words", "/usr/share/dict/american-english", "/usr/share/dict/british-english"].map(std::path::PathBuf::from))
        {
            if let Ok(text) = std::fs::read_to_string(path) {
                for w in text.lines().take(2_000_000) {
                    set.insert(w.trim().to_lowercase());
                }
                break;
            }
        }
        set
    })
}

fn known(s: &Session, w: &str) -> bool {
    let l = w.to_lowercase();
    let dict = dictionary(s);
    if dict.contains(&l) || s.prefs.user_dictionary.iter().any(|u| u.eq_ignore_ascii_case(w)) {
        return true;
    }
    // Simple inflections the list doesn't spell out.
    for suf in ["s", "es", "ed", "ing", "ly", "er", "ers", "'s"] {
        if let Some(stem) = l.strip_suffix(suf)
            && stem.len() > 2
            && (dict.contains(stem) || dict.contains(&format!("{stem}e")))
        {
            return true;
        }
    }
    if let Some(stem) = l.strip_suffix("ies")
        && dict.contains(&format!("{stem}y"))
    {
        return true;
    }
    false
}

fn edits1(w: &str) -> Vec<String> {
    let chars: Vec<char> = w.chars().collect();
    let mut out = Vec::new();
    let letters = "abcdefghijklmnopqrstuvwxyz";
    for i in 0..=chars.len() {
        if i < chars.len() {
            let mut d = chars.clone();
            d.remove(i);
            out.push(d.iter().collect());
            if i + 1 < chars.len() {
                let mut t = chars.clone();
                t.swap(i, i + 1);
                out.push(t.iter().collect());
            }
            for c in letters.chars() {
                let mut r = chars.clone();
                r[i] = c;
                out.push(r.iter().collect());
            }
        }
        for c in letters.chars() {
            let mut ins = chars.clone();
            ins.insert(i, c);
            out.push(ins.iter().collect());
        }
    }
    out
}

fn suggestions(s: &Session, w: &str) -> Vec<String> {
    let dict = dictionary(s);
    let l = w.to_lowercase();
    let mut out: Vec<String> = edits1(&l).into_iter().filter(|c| dict.contains(c)).collect();
    out.sort();
    out.dedup();
    out.truncate(6);
    // Keep the original capitalisation.
    let cap = w.chars().next().is_some_and(char::is_uppercase);
    out.into_iter()
        .map(|s| {
            if cap {
                let mut c = s.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(s)
            } else {
                s
            }
        })
        .collect()
}

fn spelling(s: &mut Session, p: &Json) -> Result<Json> {
    if s.hosted() {
        return Err(EngineError::Other("Spelling isn't available here: a workbook its host runs reads no system word list.".into()));
    }
    if dictionary(s).is_empty() {
        return Err(EngineError::Other("No dictionary is available on this system (Kition Sheet uses the system word list).".into()));
    }
    let si = target_sheet(s, p)?;
    let d = s.doc()?;
    let sh = d.wb.sheet(si).ok_or(EngineError::NoDocument)?;
    let scope = match str_param(p, "range") {
        Some(_) => target_range(s, p)?,
        None => sh.used_range().unwrap_or(RangeRef::cell(d.selection.active)),
    };
    let mut issues = Vec::new();
    for (c, cell) in sh.cells.iter_range(scope) {
        if cell.formula.is_some() {
            continue;
        }
        let Value::Text(t) = &cell.value else { continue };
        for w in t.split(|ch: char| !(ch.is_alphabetic() || ch == '\'')) {
            let w = w.trim_matches('\'');
            if w.chars().count() < 2 || w.chars().all(char::is_uppercase) || !w.is_ascii() {
                continue;
            }
            if !known(s, w) {
                issues.push(json!({"cell": c.a1(), "word": w, "suggestions": suggestions(s, w)}));
            }
        }
        if issues.len() >= 500 {
            break;
        }
    }
    Ok(json!({"issues": issues, "done": issues.is_empty()}))
}

fn add_word(s: &mut Session, p: &Json) -> Result<Json> {
    let w = str_param(p, "word").ok_or_else(|| bad("spelling.addToDictionary", "missing `word`"))?.to_string();
    if !s.prefs.user_dictionary.iter().any(|u| u.eq_ignore_ascii_case(&w)) {
        s.prefs.user_dictionary.push(w);
    }
    ok()
}

fn change(s: &mut Session, p: &Json) -> Result<Json> {
    let word = str_param(p, "word").ok_or_else(|| bad("spelling.change", "missing `word`"))?.to_string();
    let to = str_param(p, "to").ok_or_else(|| bad("spelling.change", "missing `to`"))?.to_string();
    if bool_param(p, "all").unwrap_or(false) {
        return s.execute("edit.replace", json!({"text": word, "replacement": to, "matchCase": true, "all": true}));
    }
    let c = cell_param(p, "cell").ok_or_else(|| bad("spelling.change", "give `cell`, the cell to change, or `all: true` for every cell"))?;
    let text = s.doc()?.wb.active().and_then(|sh| sh.cell(c)).map(|x| x.input_text()).unwrap_or_default();
    s.execute("cell.set", json!({"cell": c.a1(), "input": text.replacen(&word, &to, 1)}))
}

fn thesaurus(s: &mut Session, p: &Json) -> Result<Json> {
    let w = text_or_empty("spelling.thesaurus", p, "word")?.to_lowercase();
    if w.len() < 3 {
        return Ok(json!([]));
    }
    let stem: String = w.chars().take(w.chars().count().saturating_sub(2).max(3)).collect();
    let mut related: Vec<&String> = dictionary(s).iter().filter(|d| d.starts_with(&stem) && **d != w && d.len() <= w.len() + 4).collect();
    related.sort();
    related.truncate(20);
    Ok(json!(related))
}
