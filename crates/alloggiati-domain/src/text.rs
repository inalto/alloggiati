//! Traslitterazione in ASCII maiuscolo e normalizzazione per i confronti.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Converte in ASCII maiuscolo con spazi singoli.
///
/// Accento grave o acuto su vocale finale di parola: apostrofo, come nelle
/// tabelle ufficiali (`Nicolò` → `NICOLO'`); all'interno della parola l'accento
/// cade (`García` → `GARCIA`). Le altre lettere seguono le equivalenze ICAO 9303
/// (`Ä` → `AE`, `ß` → `SS`, `Å` → `AA`). I caratteri senza equivalente latino
/// sono scartati: validazione e composizione del record li segnalano come errore.
pub fn transliterate(s: &str) -> String {
    transliterate_checked(s).0
}

/// Come [`transliterate`], ma restituisce anche se sono stati scartati caratteri.
pub(crate) fn transliterate_checked(s: &str) -> (String, bool) {
    let mut out = String::with_capacity(s.len() + 4);
    let mut lossy = false;
    let mut chars = s.nfc().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() || c.is_control() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else if is_invisible(c) {
            // Residui di copia e incolla o OCR: nessun contenuto da segnalare.
        } else if is_apostrophe(c) {
            out.push('\'');
        } else if c.is_ascii() {
            out.push(c.to_ascii_uppercase());
        } else if let Some(base) = accented_vowel(c) {
            out.push(base);
            let continues = chars
                .peek()
                .is_some_and(|&n| n.is_alphanumeric() || is_apostrophe(n) || is_combining_mark(n));
            if !continues {
                out.push('\'');
            }
        } else if let Some(mapped) = special(c) {
            out.push_str(mapped);
        } else if !is_combining_mark(c) {
            let before = out.len();
            for d in std::iter::once(c).nfd().filter(|d| !is_combining_mark(*d)) {
                match d {
                    d if d.is_ascii() => out.push(d.to_ascii_uppercase()),
                    d => out.push_str(special(d).unwrap_or_default()),
                }
            }
            lossy |= out.len() == before;
        }
    }
    out.truncate(out.trim_end().len());
    (out, lossy)
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '`' | '’' | '‘' | '‛' | 'ʼ' | 'ʻ' | '´' | '′')
}

/// Caratteri di formattazione senza larghezza (trattino morbido, spazi nulli,
/// indicatori di direzione, BOM).
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

fn accented_vowel(c: char) -> Option<char> {
    Some(match c {
        'À' | 'Á' | 'à' | 'á' => 'A',
        'È' | 'É' | 'è' | 'é' => 'E',
        'Ì' | 'Í' | 'ì' | 'í' => 'I',
        'Ò' | 'Ó' | 'ò' | 'ó' => 'O',
        'Ù' | 'Ú' | 'ù' | 'ú' => 'U',
        _ => return None,
    })
}

fn special(c: char) -> Option<&'static str> {
    Some(match c {
        'Ä' | 'ä' | 'Æ' | 'æ' => "AE",
        'Ö' | 'ö' | 'Ø' | 'ø' | 'Œ' | 'œ' => "OE",
        'Ü' | 'ü' => "UE",
        'Å' | 'å' => "AA",
        'Ə' | 'ə' => "E",
        'ß' | 'ẞ' => "SS",
        'Þ' | 'þ' => "TH",
        'Ð' | 'ð' | 'Đ' | 'đ' => "D",
        'Ħ' | 'ħ' => "H",
        'ı' => "I",
        'Ĳ' | 'ĳ' => "IJ",
        'ĸ' => "K",
        'Ł' | 'ł' => "L",
        'Ŋ' | 'ŋ' => "N",
        'Ŧ' | 'ŧ' => "T",
        '‐' | '‑' | '‒' | '–' | '—' | '−' => "-",
        _ => return None,
    })
}

/// Forma di ricerca: maiuscole senza accenti, ogni altro segno diventa spazio.
pub(crate) fn search_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfd().filter(|c| !is_combining_mark(*c)) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
        } else if let Some(mapped) = special(c).filter(|m| *m != "-") {
            out.push_str(mapped);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Chiave di confronto dei nomi di comune: ignora spazi, apostrofi, accenti,
/// trattini e la grafia J/I (`JONADI` = `IONADI`).
pub(crate) fn match_key(s: &str) -> String {
    search_key(s)
        .chars()
        .filter(|c| *c != ' ')
        .map(|c| if c == 'J' { 'I' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn italian_accents_become_apostrophes_at_word_end() {
        assert_eq!(transliterate("À"), "A'");
        assert_eq!(
            transliterate("Nicolò dalla Libertà"),
            "NICOLO' DALLA LIBERTA'"
        );
        assert_eq!(transliterate("è é ì ò ù"), "E' E' I' O' U'");
        assert_eq!(transliterate("Alò-Conte"), "ALO'-CONTE");
        // Forma decomposta e apostrofo già presente.
        assert_eq!(transliterate("Nicolo\u{300}"), "NICOLO'");
        assert_eq!(transliterate("Nicolò'"), "NICOLO'");
    }

    #[test]
    fn foreign_letters() {
        assert_eq!(transliterate("García Muñoz"), "GARCIA MUNOZ");
        assert_eq!(transliterate("Müller-Weiß"), "MUELLER-WEISS");
        assert_eq!(transliterate("Łukasz Žižek"), "LUKASZ ZIZEK");
        assert_eq!(transliterate("Ångström Sørensen"), "AANGSTROEM SOERENSEN");
        assert_eq!(transliterate("Nguyễn Đức Ơn"), "NGUYEN DUC ON");
        assert_eq!(transliterate("İpek Yıldız Çağrı"), "IPEK YILDIZ CAGRI");
    }

    #[test]
    fn whitespace_and_typographic_signs() {
        assert_eq!(
            transliterate("  D’Angelo \u{a0}\t De  Rosa\n"),
            "D'ANGELO DE ROSA"
        );
        assert_eq!(transliterate("Anna–Maria"), "ANNA-MARIA");
    }

    #[test]
    fn invisible_characters_and_backticks() {
        assert_eq!(
            transliterate_checked("\u{feff}Ros\u{ad}si\u{200b}\u{200e}"),
            ("ROSSI".to_owned(), false)
        );
        assert_eq!(transliterate("Nicolo`"), "NICOLO'");
        assert_eq!(
            transliterate_checked("Əliyev"),
            ("ELIYEV".to_owned(), false)
        );
    }

    #[test]
    fn transliteration_is_idempotent() {
        for s in [
            "Nicolò D’Angelo",
            "García–Müller",
            "Ångström ẞ",
            " José  Đỗ ",
        ] {
            let once = transliterate(s);
            assert_eq!(transliterate(&once), once);
        }
    }

    #[test]
    fn unsupported_scripts_are_flagged() {
        assert_eq!(transliterate_checked("王 Li"), ("LI".to_owned(), true));
        assert!(transliterate_checked("Иван").1);
        assert!(!transliterate_checked("Zoë").1);
    }

    #[test]
    fn output_is_always_printable_ascii() {
        let all: String = ('\0'..='\u{ffff}').collect();
        let out = transliterate(&all);
        assert!(out.bytes().all(|b| (0x20..0x7f).contains(&b)));
        assert!(!out.contains("  "));
    }

    #[test]
    fn keys() {
        assert_eq!(search_key("Sant'Angelo in Vado"), "SANT ANGELO IN VADO");
        assert_eq!(match_key("ALÀ DEI SARDI"), match_key("ALA' DEI SARDI"));
        assert_eq!(match_key("JONADI"), match_key("Ionadi"));
    }
}
