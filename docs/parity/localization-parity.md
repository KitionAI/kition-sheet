# Localization parity

Per-language status against Excel, which ships its UI in dozens of languages (Windows language
packs cover 100+), with localized function names, argument separators, number and date formats,
right-to-left sheets and full complex-script support. Part of
[target-app-parity.md](target-app-parity.md). **Localization: ~10% ready** (estimated).

## Where we are (measured from source)

- **Catalogs for the ribbon's labels.** The kit's editor (`web/`) takes its language from the
  host (`host.init.locale`) and loads English-keyed label catalogs for Korean, Russian, Brazilian
  Portuguese and Simplified Chinese (`web/src/i18n/upstream/*.rs`, 266 labels each), plus its own
  `en-US` and `zh-CN` strings (`web/src/strings.ts`). There is no Japanese catalog. Untranslated
  labels fall back to English.
- **About 2,200 user-visible strings** in all (heuristic source scan: ~1,700 UI and command
  strings plus ~500 function descriptions), so each shipped language covers **~12%** (measured
  count / estimated total).
- **en-US only formulas and formats.** Function names, `,` argument separator, `.` decimal
  separator, en-US number and date formats (`crates/engine/numfmt` says "en-US only"). Users ask for
  localized function names and `;` separators.
- **Script support.** The kit brings its own fonts (`resources.lock.json`), each read once a
  workbook's text needs it: Droid Sans Fallback for characters the built-in faces lack (Chinese
  text), Nanum Gothic for Korean, which Droid Sans Fallback lacks (`regressions/issue-korean-drawn`; regular
  weight), Noto Sans Arabic, Arimo for Hebrew and BIZ UDPGothic for numbers in signs
  (`regressions/issue-signs-and-right-to-left-text`), Noto Sans Thai, Noto Sans Devanagari, and Noto Sans
  Symbols, Symbols 2 and Math for other signs (`regressions/issue-thai-hindi-and-more-signs`).
  Right-to-left words are drawn in their order with Arabic letters joined, in the grid and in a PDF; while
  such a cell is typed in, the caret still goes a character at a time from the left. Thai marks stand on the
  vowels under them. In Devanagari the vowel I stands left of its letter, but the letters of a group are
  drawn apart, each with its virama. **Sheet Right-to-Left** is a stored flag (`view.rightToLeft`) but the grid doesn't mirror, so the editor has no button for it. An input method composes
  in the cell being typed, underlined at the caret, with its candidate window beside the cell
  (`sheet.editor.input-method`, web/tests/hand/ime.mjs, as WPS shows it); checked with Chromium's
  composition only, a real Chinese, Japanese or Korean input method not yet by hand.
- **PDF export** writes Latin text in the 14 standard PDF fonts, and other text in a subset of a
  face the kit has; a character no face has is an empty box, and itself in the PDF's text.

## Languages

UI strings translated are measured counts against the ~2,200 estimate. Estimates to `full`
include the rest of the catalog work below, localized function names,
separators, number/date formats, machine translation with agent review, and script work.

| Language | Code | UI strings translated | Dialogs / tooltips / help | Script support | Native review | Status |
|---|---|---|---|---|---|---|
| English | en | ~2,200 / ~2,200 (100%, source) | yes | Latin: yes | yes | full |
| Simplified Chinese (Mandarin) | zh-Hans | 266 (~12%) | no | Droid Sans Fallback added at run time; IME composes in the cell (real input methods not yet tried by hand); PDF with the host's font | no | menus only |
| Spanish | es | 0 (0%) | no | Latin: yes | no | none |
| Hindi | hi | 0 (0%) | no | Noto Sans Devanagari, a letter at a time (`regressions/issue-thai-hindi-and-more-signs`): **no conjuncts** | no | none |
| Arabic | ar | 0 (0%) | no | Noto Sans Arabic, right to left with its letters joined (`regressions/issue-signs-and-right-to-left-text`); no RTL UI, RTL sheet flag not rendered | no | none |
| French | fr | 0 (0%) | no | Latin: yes | no | none |
| Portuguese | pt-BR | 266 (~12%) | no | Latin: yes | no | menus only |
| Indonesian | id | 0 (0%) | no | Latin: yes | no | none |
| Japanese | ja | 0 (0%; no Japanese catalog in `web/`) | no | Droid Sans Fallback added at run time, unverified for Japanese; IME unverified; no furigana display | no | none |
| German | de | 0 (0%) | no | Latin: yes | no | none |
| Korean | ko | 266 (~12%) | no | Nanum Gothic added at run time (`regressions/issue-korean-drawn`); IME unverified | no | menus only |
| Vietnamese | vi | 0 (0%) | no | Latin with stacked diacritics: unverified | no | none |

Other shipped languages: Russian (ru), 266 labels (~12%), menus only.

Parallelizes almost fully
once the catalog covers dialogs and commands. **Needs a human:** native-speaker review of every
language (none has had one) and of localized function names.

## Infrastructure (do first)

1. Extend the catalog from the ribbon to every user-visible string (dialogs, menus, task panes,
   status and error messages, command labels, function descriptions), with a missing-key check
   in `cargo xtask ci`. The editor already follows the host's language (`host.init.locale`).
2. Locale-aware formulas: localized function-name tables and separators at the formula-bar
   boundary only (files keep en-US invariant names), locale number and date formats, list
   separators in CSV.
3. Text shaping and fallback: a shaping engine for grid, editor and PDF text (Arabic, Devanagari,
   Thai), system font fallback for CJK, bidirectional runs, and a real right-to-left sheet layout;
   PDF text in the scripts the host adds no font for.
