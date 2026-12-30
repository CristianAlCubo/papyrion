//! Default file names derived from human-readable note titles.

use unicode_normalization::UnicodeNormalization;

/// Longest file stem generated from a title, in characters.
pub const MAX_NOTE_STEM_CHARS: usize = 60;

const FALLBACK_STEM: &str = "untitled";

/// Latin combining diacritics (`é` → `e`). Marks of other scripts are kept
/// because they carry meaning there.
fn is_latin_diacritic(c: char) -> bool {
    ('\u{0300}'..='\u{036F}').contains(&c)
}

/// Converts a note title into a snake_case file stem, truncated at a word
/// boundary when it exceeds [`MAX_NOTE_STEM_CHARS`].
///
/// Returns `untitled` when the title has no letters or digits.
pub fn note_file_stem(title: &str) -> String {
    let plain: String = title
        .nfd()
        .filter(|c| !is_latin_diacritic(*c))
        .nfc()
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();

    let mut stem = String::new();
    let mut len = 0;
    for word in plain.split_whitespace() {
        let word_len = word.chars().count();
        if len == 0 {
            stem.extend(word.chars().take(MAX_NOTE_STEM_CHARS));
            len = word_len.min(MAX_NOTE_STEM_CHARS);
            continue;
        }
        if len + 1 + word_len > MAX_NOTE_STEM_CHARS {
            break;
        }
        stem.push('_');
        stem.push_str(word);
        len += 1 + word_len;
    }

    if stem.is_empty() {
        FALLBACK_STEM.to_string()
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_titles_to_snake_case() {
        assert_eq!(note_file_stem("Fourier Series"), "fourier_series");
        assert_eq!(
            note_file_stem("  ¿Qué  es el año-luz?  "),
            "que_es_el_ano_luz"
        );
        assert_eq!(
            note_file_stem("API v2.1: notes/draft"),
            "api_v2_1_notes_draft"
        );
        assert_eq!(note_file_stem("../../etc/passwd"), "etc_passwd");
        assert_eq!(note_file_stem("日本語 ガイド"), "日本語_ガイド");
    }

    #[test]
    fn falls_back_when_title_has_no_letters() {
        assert_eq!(note_file_stem(""), "untitled");
        assert_eq!(note_file_stem("🎉 !!!"), "untitled");
    }

    #[test]
    fn truncates_long_titles_at_a_word_boundary() {
        let stem = note_file_stem(&"palabra ".repeat(20));
        assert!(stem.chars().count() <= MAX_NOTE_STEM_CHARS);
        assert!(stem.ends_with("_palabra"));
        assert_eq!(
            note_file_stem(&"x".repeat(200)).chars().count(),
            MAX_NOTE_STEM_CHARS
        );
    }
}
