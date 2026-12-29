//! Codice fiscale italiano delle persone fisiche.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::confusion::{to_digit, to_letter, unique_repair};
use crate::mrz::{birth_century, today};
use crate::types::SexGuess;

const LENGTH: usize = 16;
const MONTHS: &[u8; 12] = b"ABCDEHLMPRST";
/// Lettere che sostituiscono le cifre 0-9 in caso di omocodia.
const OMOCODIA: &[u8; 10] = b"LMNPQRSTUV";
/// Posizioni numeriche (da zero): anno, giorno, codice catastale.
const NUMERIC: [usize; 7] = [6, 7, 9, 10, 12, 13, 14];
/// Valori dei caratteri in posizione dispari per `A..=Z`; le cifre valgono come `A..=J`.
const ODD: [u32; 26] = [
    1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24, 23,
];

/// Codice fiscale con carattere di controllo valido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FiscalCode {
    /// Codice come stampato (con le eventuali lettere di omocodia).
    pub code: String,
    pub sex: SexGuess,
    /// Il secolo non è nel codice: vale la data più recente non futura.
    /// Per confrontarla con una data nota usare [`FiscalCode::matches_birth_date`].
    pub birth_date: Date,
    /// Codice catastale del comune (`H501`) o dello stato estero (`Z404`), senza omocodia.
    pub belfiore: String,
    pub omocodia: bool,
    /// Il testo letto conteneva confusioni OCR corrette grazie al carattere di controllo.
    pub repaired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CfError {
    #[error("il codice fiscale deve avere 16 caratteri, ne ha {0}")]
    Length(usize),
    #[error("carattere non ammesso nel codice fiscale in posizione {0}")]
    InvalidCharacter(usize),
    #[error("carattere di controllo errato: atteso {expected}, trovato {found}")]
    CheckCharacter { expected: char, found: char },
    #[error("data di nascita non valida nel codice fiscale")]
    BirthDate,
}

impl FiscalCode {
    /// Confronta la data ignorando il secolo.
    pub fn matches_birth_date(&self, date: Date) -> bool {
        self.birth_date.year() % 100 == date.year() % 100
            && self.birth_date.month() == date.month()
            && self.birth_date.day() == date.day()
    }

    /// Le prime tre lettere corrispondono al cognome dato.
    pub fn matches_surname(&self, surname: &str) -> bool {
        self.code.get(0..3) == Some(surname_code(surname).as_str())
    }

    /// Le lettere 4-6 corrispondono ai nomi dati.
    pub fn matches_given_names(&self, names: &str) -> bool {
        self.code.get(3..6) == Some(given_names_code(names).as_str())
    }
}

/// Analizza un codice fiscale; spazi e minuscole sono tollerati, gli errori OCR no.
pub fn parse(cf: &str) -> Result<FiscalCode, CfError> {
    parse_at(cf, today())
}

/// Come [`parse`], con la data di riferimento per il secolo esplicita.
pub fn parse_at(cf: &str, today: Date) -> Result<FiscalCode, CfError> {
    let chars: Vec<char> = cf
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if chars.len() != LENGTH {
        return Err(CfError::Length(chars.len()));
    }
    let bytes = chars
        .iter()
        .enumerate()
        .map(|(i, c)| {
            u8::try_from(*c)
                .ok()
                .filter(u8::is_ascii_alphanumeric)
                .ok_or(CfError::InvalidCharacter(i + 1))
        })
        .collect::<Result<Vec<u8>, _>>()?;
    parse_bytes(&bytes, today)
}

fn parse_bytes(bytes: &[u8], today: Date) -> Result<FiscalCode, CfError> {
    let mut plain = bytes.to_vec();
    let mut omocodia = false;
    for (i, c) in plain.iter_mut().enumerate() {
        if NUMERIC.contains(&i) {
            if let Some(digit) = OMOCODIA.iter().position(|o| o == c) {
                *c = b"0123456789".get(digit).copied().unwrap_or(*c);
                omocodia = true;
            }
            if !c.is_ascii_digit() {
                return Err(CfError::InvalidCharacter(i + 1));
            }
        } else if !c.is_ascii_uppercase() {
            return Err(CfError::InvalidCharacter(i + 1));
        }
    }
    let [_, _, _, _, _, _, y1, y2, month, d1, d2, place @ .., found] = plain.as_slice() else {
        return Err(CfError::Length(plain.len()));
    };
    let expected = check_character(bytes);
    if *found != expected {
        return Err(CfError::CheckCharacter {
            expected: char::from(expected),
            found: char::from(*found),
        });
    }
    let two = |a: &u8, b: &u8| ((a - b'0') * 10 + (b - b'0')) as i8;
    let month = MONTHS
        .iter()
        .position(|m| m == month)
        .and_then(|m| i8::try_from(m + 1).ok())
        .ok_or(CfError::InvalidCharacter(9))?;
    let day = two(d1, d2);
    let (day, sex) = if day > 40 {
        (day - 40, SexGuess::Female)
    } else {
        (day, SexGuess::Male)
    };
    let birth_date =
        birth_century((i16::from(two(y1, y2)), month, day), today).ok_or(CfError::BirthDate)?;
    Ok(FiscalCode {
        code: String::from_utf8_lossy(bytes).into_owned(),
        sex,
        birth_date,
        belfiore: String::from_utf8_lossy(place).into_owned(),
        omocodia,
        repaired: false,
    })
}

/// Carattere di controllo dei primi 15 caratteri (così come stampati).
fn check_character(bytes: &[u8]) -> u8 {
    let sum: u32 = bytes
        .iter()
        .take(LENGTH - 1)
        .enumerate()
        .map(|(i, c)| {
            let value = if c.is_ascii_digit() {
                c - b'0'
            } else {
                c.saturating_sub(b'A')
            };
            // La numerazione ufficiale parte da 1: l'indice pari è una posizione dispari.
            if i % 2 == 0 {
                ODD.get(usize::from(value)).copied().unwrap_or(0)
            } else {
                u32::from(value)
            }
        })
        .sum();
    b'A' + u8::try_from(sum % 26).unwrap_or(0)
}

/// Cerca un codice fiscale nel testo OCR, anche spezzato da spazi o con confusioni
/// lettera/cifra; queste sono corrette solo se il carattere di controllo le conferma.
pub fn find_in_text(text: &str) -> Option<FiscalCode> {
    find_in_text_at(text, today())
}

/// Come [`find_in_text`], con la data di riferimento per il secolo esplicita.
pub fn find_in_text_at(text: &str, today: Date) -> Option<FiscalCode> {
    let upper = text.to_uppercase();
    let lines: Vec<Vec<&str>> = upper
        .lines()
        .map(|line| {
            line.split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .collect();
    // Prima le letture esatte in tutto il testo, poi quelle da riparare.
    let exact = lines.iter().find_map(|tokens| {
        aligned_windows(tokens)
            .iter()
            .find_map(|w| parse_bytes(w, today).ok())
            .or_else(|| {
                tokens
                    .iter()
                    .flat_map(|t| t.as_bytes().windows(LENGTH))
                    .find_map(|w| parse_bytes(w, today).ok())
            })
    });
    exact.or_else(|| {
        lines
            .iter()
            .flat_map(|tokens| aligned_windows(tokens))
            .find_map(|w| repair(&w, today))
    })
}

/// Sequenze di parole intere che insieme fanno 16 caratteri.
fn aligned_windows(tokens: &[&str]) -> Vec<Vec<u8>> {
    let mut windows = Vec::new();
    for start in 0..tokens.len() {
        let mut joined = Vec::new();
        for token in tokens.iter().skip(start) {
            joined.extend_from_slice(token.as_bytes());
            if joined.len() >= LENGTH {
                break;
            }
        }
        if joined.len() == LENGTH {
            windows.push(joined);
        }
    }
    windows
}

fn repair(window: &[u8], today: Date) -> Option<FiscalCode> {
    // Correzioni obbligate: cifre nelle posizioni alfabetiche, lettere impossibili in quelle
    // numeriche.
    let forced: Vec<u8> = window
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if !NUMERIC.contains(&i) {
                to_letter(*c)
            } else if OMOCODIA.contains(c) {
                *c
            } else {
                to_digit(*c)
            }
        })
        .collect();
    let valid = |candidate: &[u8]| parse_bytes(candidate, today).ok();
    let mut found = valid(&forced).or_else(|| {
        // Lettere ambigue: potrebbero essere omocodia o cifre lette male.
        let swap = |i: usize, c: u8| {
            (NUMERIC.contains(&i) && c.is_ascii_uppercase())
                .then(|| to_digit(c))
                .filter(u8::is_ascii_digit)
        };
        unique_repair(&forced, swap, 3, |c| valid(c).is_some()).and_then(|c| valid(&c))
    })?;
    found.repaired = true;
    Some(found)
}

fn split_letters(s: &str) -> (Vec<char>, Vec<char>) {
    s.chars()
        .map(crate::labels::fold_char)
        .filter(char::is_ascii_uppercase)
        .partition(|c| !matches!(c, 'A' | 'E' | 'I' | 'O' | 'U'))
}

fn compose(consonants: Vec<char>, vowels: Vec<char>) -> String {
    consonants
        .into_iter()
        .chain(vowels)
        .chain(['X'; 3])
        .take(3)
        .collect()
}

fn surname_code(surname: &str) -> String {
    let (consonants, vowels) = split_letters(surname);
    compose(consonants, vowels)
}

fn given_names_code(names: &str) -> String {
    let (mut consonants, vowels) = split_letters(names);
    // Con quattro o più consonanti si prendono prima, terza e quarta.
    if consonants.len() >= 4 {
        consonants.remove(1);
    }
    compose(consonants, vowels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);

    /// Completa 15 caratteri con il controllo.
    fn complete(prefix: &str) -> String {
        format!("{prefix}{}", check_character(prefix.as_bytes()) as char)
    }

    #[test]
    fn parses_known_male_code() {
        // Esempio canonico Mario Rossi, 1/1/1980, Roma.
        let cf = parse_at("RSSMRA80A01H501U", TODAY).unwrap();
        assert_eq!(cf.sex, SexGuess::Male);
        assert_eq!(cf.birth_date, date(1980, 1, 1));
        assert_eq!(cf.belfiore, "H501");
        assert!(!cf.omocodia && !cf.repaired);
        assert!(cf.matches_surname("Rossi") && cf.matches_given_names("Mario"));
        assert!(!cf.matches_surname("Bianchi"));
    }

    #[test]
    fn parses_female_born_abroad() {
        let code = complete("RSSBNC64T70Z404");
        let cf = parse_at(&code.to_lowercase(), TODAY).unwrap();
        assert_eq!(cf.sex, SexGuess::Female);
        assert_eq!(cf.birth_date, date(1964, 12, 30));
        assert_eq!(cf.belfiore, "Z404");
        assert_eq!(cf.code, code);
    }

    #[test]
    fn decodes_omocodia_and_checks_printed_string() {
        let code = complete("RSSMRA80A01H5LM");
        let cf = parse_at(&code, TODAY).unwrap();
        assert!(cf.omocodia);
        assert_eq!(cf.belfiore, "H501");
        assert_eq!(cf.code, code);
        let all = complete("RSSMRAULALMHRLM");
        let cf = parse_at(&all, TODAY).unwrap();
        assert_eq!(
            (cf.birth_date, cf.belfiore.as_str()),
            (date(1980, 1, 1), "H501")
        );
    }

    #[test]
    fn rejects_invalid_codes() {
        assert_eq!(parse_at("RSSMRA80", TODAY), Err(CfError::Length(8)));
        assert_eq!(
            parse_at("RSSMRA80A01H501X", TODAY),
            Err(CfError::CheckCharacter {
                expected: 'U',
                found: 'X'
            })
        );
        assert_eq!(
            parse_at("RSSMR480A01H501U", TODAY),
            Err(CfError::InvalidCharacter(6))
        );
        assert_eq!(
            parse_at("RSSMRÀ80A01H501U", TODAY),
            Err(CfError::InvalidCharacter(6))
        );
        assert_eq!(
            parse_at(&complete("RSSMRA80B31H501"), TODAY),
            Err(CfError::BirthDate)
        );
        assert_eq!(
            parse_at(&complete("RSSMRA80F01H501"), TODAY),
            Err(CfError::InvalidCharacter(9))
        );
    }

    #[test]
    fn century_ignored_when_matching() {
        let cf = parse_at(&complete("RSSMRA20A01H501"), TODAY).unwrap();
        assert_eq!(cf.birth_date, date(2020, 1, 1));
        assert!(cf.matches_birth_date(date(1920, 1, 1)));
        assert!(!cf.matches_birth_date(date(1920, 1, 2)));
    }

    #[test]
    fn finds_in_dirty_text() {
        for text in [
            "CODICE FISCALE / FISCAL CODE\nRSSMRA80A01H501U\n",
            "Cod. Fisc.: RSS MRA 80A01 H501U via Roma 1",
            "*rssmra80a01h501u*",
            "CODICEFISCALERSSMRA80A01H501U",
        ] {
            let cf = find_in_text_at(text, TODAY).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(cf.code, "RSSMRA80A01H501U");
            assert!(!cf.repaired);
        }
        assert_eq!(
            find_in_text_at("REPUBBLICA ITALIANA 1234567890123456", TODAY),
            None
        );
    }

    #[test]
    fn repairs_confusions_verified_by_check_character() {
        // O/0, I/1 nelle cifre e 5/S nelle lettere.
        let cf = find_in_text_at("R5SMRA8OAOIH5O1U", TODAY).unwrap();
        assert_eq!(cf.code, "RSSMRA80A01H501U");
        assert!(cf.repaired);
        // S al posto di 5 è anche una lettera di omocodia (6): decide il controllo.
        let cf = find_in_text_at("RSSMRA80A01HS01U", TODAY).unwrap();
        assert_eq!(cf.code, "RSSMRA80A01H501U");
    }

    #[test]
    fn name_codes_follow_the_rules() {
        assert_eq!(surname_code("Fo"), "FOX");
        assert_eq!(surname_code("D'Amico"), "DMC");
        assert_eq!(given_names_code("Gianfranco"), "GFR");
        assert_eq!(given_names_code("Bianca"), "BNC");
        assert_eq!(given_names_code("Niccolò"), "NCL");
        assert_eq!(given_names_code("Aia"), "AIA");
    }
}
