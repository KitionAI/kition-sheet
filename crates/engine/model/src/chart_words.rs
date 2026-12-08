//! The words a chart's trendline and error bar kinds are stored, taken and read as, and the
//! codes the shared chart description and the `.xlsx` chart part use for them.
//!
//! A stored chart, a command's parameters and a readout hold the word (`exponential`,
//! `standardError`); the code (`exp`, `stdErr`) is only what the shared chart description's
//! drawing and the `.xlsx` codec take. This is the one list of both.

/// A trendline's kinds: (word, code).
pub const TRENDLINE_KINDS: [(&str, &str); 6] = [
    ("linear", "linear"),
    ("exponential", "exp"),
    ("logarithmic", "log"),
    ("polynomial", "poly"),
    ("power", "power"),
    ("movingAverage", "movingAvg"),
];

/// An error bar amount's kinds: (word, code). `custom` (amounts per point) is stored and read,
/// but not taken by a command: its amounts come from a file.
pub const ERROR_BAR_KINDS: [(&str, &str); 5] =
    [("fixedValue", "fixedVal"), ("percentage", "percentage"), ("standardDeviation", "stdDev"), ("standardError", "stdErr"), ("custom", "cust")];

/// The error bar word whose amounts are given per point.
pub const CUSTOM_ERROR_BARS: &str = "custom";

fn code_of(list: &[(&'static str, &'static str)], word: &str) -> Option<&'static str> {
    list.iter().find(|(w, _)| *w == word).map(|(_, c)| *c)
}

fn word_of(list: &[(&'static str, &'static str)], code: &str) -> Option<&'static str> {
    list.iter().find(|(_, c)| *c == code).map(|(w, _)| *w)
}

/// The code of trendline word `word`.
#[must_use]
pub fn trendline_code(word: &str) -> Option<&'static str> {
    code_of(&TRENDLINE_KINDS, word)
}

/// The word of trendline code `code`.
#[must_use]
pub fn trendline_word(code: &str) -> Option<&'static str> {
    word_of(&TRENDLINE_KINDS, code)
}

/// The code of error bar word `word`.
#[must_use]
pub fn error_bars_code(word: &str) -> Option<&'static str> {
    code_of(&ERROR_BAR_KINDS, word)
}

/// The word of error bar code `code`.
#[must_use]
pub fn error_bars_word(code: &str) -> Option<&'static str> {
    word_of(&ERROR_BAR_KINDS, code)
}

/// The trendline words a command takes, for an error message.
#[must_use]
pub fn trendline_words() -> String {
    TRENDLINE_KINDS.iter().map(|(w, _)| *w).collect::<Vec<_>>().join(", ")
}

/// The error bar words a command takes (not `custom`), for an error message.
#[must_use]
pub fn error_bars_words() -> String {
    ERROR_BAR_KINDS.iter().map(|(w, _)| *w).filter(|w| *w != CUSTOM_ERROR_BARS).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_and_code_goes_both_ways() {
        for (w, c) in TRENDLINE_KINDS {
            assert_eq!((trendline_code(w), trendline_word(c)), (Some(c), Some(w)));
        }
        for (w, c) in ERROR_BAR_KINDS {
            assert_eq!((error_bars_code(w), error_bars_word(c)), (Some(c), Some(w)));
        }
        assert_eq!(trendline_code("exp"), None);
        assert_eq!(error_bars_code("stdErr"), None);
        assert!(!error_bars_words().contains("custom"));
    }
}
