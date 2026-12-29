//! Euristiche sulle etichette stampate (fronte CIE, passaporti, patenti UE).
//! Tutto ciò che esce da qui è un'ipotesi da confermare.

use jiff::civil::Date;

use crate::types::{DocKind, SexGuess};

/// Etichette riconosciute e mascherate, dalle più lunghe alle più corte dove si contengono.
const LABELS: &[&str] = &[
    "LUOGO E DATA DI NASCITA",
    "PLACE AND DATE OF BIRTH",
    "DATE AND PLACE OF BIRTH",
    "DATA E LUOGO DI NASCITA",
    "LUOGO DI NASCITA",
    "PLACE OF BIRTH",
    "LIEU DE NAISSANCE",
    "DATA DI NASCITA",
    "DATE OF BIRTH",
    "DATE DE NAISSANCE",
    "COMUNE DI RILASCIO",
    "COMUNE DI",
    "MUNICIPALITY",
    "DATA DI RILASCIO",
    "DATE OF ISSUE",
    "DATE DE DELIVRANCE",
    "DATA DI SCADENZA",
    "DATE OF EXPIRY",
    "DATE D'EXPIRATION",
    "SCADENZA",
    "EXPIRY",
    "EMISSIONE",
    "ISSUING",
    "COGNOME",
    "SURNAME",
    "GIVEN NAMES",
    "GIVEN NAME",
    "PRENOMS",
    "PRENOM",
    "NOME",
    "NAME",
    "NOM",
    "SESSO",
    "SEX",
    "SEXE",
    "STATURA",
    "HEIGHT",
    "CITTADINANZA",
    "NATIONALITY",
    "NATIONALITE",
    "AUTORITA",
    "AUTHORITY",
    "AUTORITE",
    "CODICE FISCALE",
    "FISCAL CODE",
    "INDIRIZZO DI RESIDENZA",
    "RESIDENCE",
    "FIRMA DEL TITOLARE",
    "HOLDER'S SIGNATURE",
    "DOCUMENT NUMBER",
    "PASSAPORTO N",
    "PASSPORT NO",
];

/// Dati dedotti dalle etichette.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LabelData {
    pub kind: Option<DocKind>,
    pub surname: Option<String>,
    pub given_names: Option<String>,
    pub sex: Option<SexGuess>,
    pub birth_date: Option<Date>,
    pub nationality: Option<String>,
    pub document_number: Option<String>,
    pub expiry: Option<Date>,
    pub birth_place: Option<String>,
    pub issue_place: Option<String>,
}

/// Maiuscola ASCII senza accento, un carattere per uno: le posizioni restano allineate.
pub(crate) fn fold_char(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
        'ç' | 'Ç' => 'C',
        'ñ' | 'Ñ' => 'N',
        '’' | '‘' | '`' | '´' => '\'',
        c if c.is_ascii() => c.to_ascii_uppercase(),
        _ => ' ',
    }
}

struct Line {
    /// Testo maiuscolo con gli accenti originali.
    text: Vec<char>,
    /// Stessa lunghezza di `text`, solo ASCII.
    folded: Vec<char>,
    /// Vero per i caratteri che fanno parte di un'etichetta.
    label: Vec<bool>,
}

impl Line {
    fn new(raw: &str) -> Self {
        let text: Vec<char> = raw
            .trim()
            .chars()
            .map(|c| {
                let mut upper = c.to_uppercase();
                // `ß` e simili diventano più caratteri: in quel caso si tiene l'originale.
                match (upper.next(), upper.next()) {
                    (Some(u), None) => u,
                    _ => c,
                }
            })
            .collect();
        let folded: Vec<char> = text.iter().map(|c| fold_char(*c)).collect();
        let mut label = vec![false; text.len()];
        for name in LABELS {
            for start in find_phrase(&folded, name) {
                for slot in label.iter_mut().skip(start).take(name.len()) {
                    *slot = true;
                }
            }
        }
        Self {
            text,
            folded,
            label,
        }
    }

    fn has_label(&self) -> bool {
        self.label.contains(&true)
    }

    fn contains(&self, phrase: &str) -> bool {
        !find_phrase(&self.folded, phrase).is_empty()
    }

    /// Testo dopo `from`, senza etichette né punteggiatura ai bordi.
    fn residual(&self, from: usize) -> String {
        let text: String = self
            .text
            .iter()
            .zip(&self.label)
            .skip(from)
            .map(|(c, label)| if *label { ' ' } else { *c })
            .collect();
        tidy(&text)
    }
}

/// Posizioni in cui compare la frase delimitata da caratteri non alfanumerici.
fn find_phrase(haystack: &[char], phrase: &str) -> Vec<usize> {
    let needle: Vec<char> = phrase.chars().collect();
    haystack
        .windows(needle.len().max(1))
        .enumerate()
        .filter(|(i, window)| {
            let before = i.checked_sub(1).and_then(|b| haystack.get(b));
            let after = haystack.get(i + needle.len());
            *window == needle.as_slice()
                && !before.is_some_and(char::is_ascii_alphanumeric)
                && !after.is_some_and(char::is_ascii_alphanumeric)
        })
        .map(|(i, _)| i)
        .collect()
}

/// Spazi singoli, niente rimandi numerici tra parentesi e niente punteggiatura ai bordi.
fn tidy(text: &str) -> String {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| {
            let inner = w.trim_matches(|c: char| !c.is_alphanumeric());
            let note = w.starts_with('(') && inner.chars().all(|c| c.is_ascii_digit());
            !inner.is_empty() && !note
        })
        .collect();
    words
        .join(" ")
        .trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '(' | ')' | '\''))
        .to_string()
}

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphabetic()).count()
}

/// Valore accanto all'etichetta o nella prima riga piena che la segue.
fn value_of(lines: &[Line], labels: &[&str]) -> Option<String> {
    value_with(lines, labels, 2)
}

/// Come [`value_of`], con il numero minimo di caratteri alfanumerici del valore.
fn value_with(lines: &[Line], labels: &[&str], min: usize) -> Option<String> {
    let usable = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count() >= min;
    for label in labels {
        for (i, line) in lines.iter().enumerate() {
            let Some(start) = find_phrase(&line.folded, label).first().copied() else {
                continue;
            };
            let same_line = line.residual(start + label.len());
            if usable(&same_line) {
                return Some(same_line);
            }
            let next = lines
                .iter()
                .skip(i + 1)
                .find(|l| usable(&l.residual(0)) || l.has_label());
            if let Some(next) = next.filter(|l| !l.has_label()) {
                return Some(next.residual(0));
            }
        }
    }
    None
}

/// Un nome non contiene cifre.
fn name_of(lines: &[Line], labels: &[&str]) -> Option<String> {
    value_of(lines, labels).filter(|v| letters(v) >= 2 && !v.chars().any(|c| c.is_ascii_digit()))
}

/// Date `gg.mm.aaaa` o `gg/mm/aa` con la posizione del loro intervallo di caratteri.
fn dates(text: &[char]) -> Vec<(usize, usize, i16, i8, i8, bool)> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let boundary = i
            .checked_sub(1)
            .and_then(|b| text.get(b))
            .is_none_or(|c| !c.is_ascii_digit());
        if boundary && let Some((end, y, m, d, short)) = date_at(text, i) {
            found.push((i, end, y, m, d, short));
            i = end;
        } else {
            i += 1;
        }
    }
    found
}

fn date_at(text: &[char], start: usize) -> Option<(usize, i16, i8, i8, bool)> {
    let number = |from: usize| -> (usize, i16) {
        let digits: Vec<i16> = text
            .iter()
            .skip(from)
            .take(5)
            .map_while(|c| c.to_digit(10).and_then(|d| i16::try_from(d).ok()))
            .collect();
        let value = digits
            .iter()
            .take(4)
            .fold(0i16, |acc, d| acc.saturating_mul(10).saturating_add(*d));
        (digits.len(), value)
    };
    let separator = |at: usize| matches!(text.get(at), Some('.' | '/' | '-' | ' '));
    let (day_len, day) = number(start);
    let month_at = start + day_len + 1;
    let (month_len, month) = number(month_at);
    let year_at = month_at + month_len + 1;
    let (year_len, year) = number(year_at);
    let shape = matches!(day_len, 1 | 2)
        && matches!(month_len, 1 | 2)
        && matches!(year_len, 2 | 4)
        && separator(start + day_len)
        && text.get(start + day_len) == text.get(month_at + month_len);
    // L'anno breve con separatore spazio sarebbe troppo ambiguo.
    if !shape || (year_len == 2 && text.get(start + day_len) == Some(&' ')) {
        return None;
    }
    let (month, day) = (i8::try_from(month).ok()?, i8::try_from(day).ok()?);
    Date::new(2000, month, day).ok()?;
    Some((year_at + year_len, year, month, day, year_len == 2))
}

fn birth(y: i16, m: i8, d: i8, short: bool, today: Date) -> Option<Date> {
    if short {
        crate::mrz::birth_century((y, m, d), today)
    } else {
        Date::new(y, m, d).ok().filter(|x| *x <= today)
    }
}

/// Divide un valore del tipo `ROMA (RM) 30.12.1964` in luogo e data.
fn place_and_date(value: &str, today: Date) -> (Option<String>, Option<Date>) {
    let mut chars: Vec<char> = value.chars().collect();
    let found = dates(&chars);
    for (start, end, ..) in &found {
        for c in chars.iter_mut().take(*end).skip(*start) {
            *c = ' ';
        }
    }
    let place = tidy(&chars.iter().collect::<String>());
    let date = found
        .first()
        .and_then(|(_, _, y, m, d, short)| birth(*y, *m, *d, *short, today));
    ((letters(&place) >= 2).then_some(place), date)
}

fn date_of(lines: &[Line], labels: &[&str]) -> Option<(i16, i8, i8, bool)> {
    let value: Vec<char> = value_of(lines, labels)?.chars().collect();
    dates(&value)
        .first()
        .map(|(_, _, y, m, d, short)| (*y, *m, *d, *short))
}

/// Data di scadenza. Emissione e scadenza condividono spesso la riga dei valori: in quel
/// caso servono entrambe le date e vale la più recente.
fn expiry_of(lines: &[Line]) -> Option<Date> {
    let issue = |line: &Line| {
        [
            "EMISSIONE",
            "DATA DI RILASCIO",
            "DATE OF ISSUE",
            "DATE DE DELIVRANCE",
            "ISSUING",
        ]
        .iter()
        .any(|l| line.contains(l))
    };
    let dates_in = |text: &str| -> Vec<Date> {
        dates(&text.chars().collect::<Vec<_>>())
            .into_iter()
            .filter_map(|(_, _, y, m, d, short)| {
                Date::new(if short { 2000 + y } else { y }, m, d).ok()
            })
            .collect()
    };
    for label in ["DATA DI SCADENZA", "DATE OF EXPIRY", "SCADENZA", "EXPIRY"] {
        for (i, line) in lines.iter().enumerate() {
            let Some(start) = find_phrase(&line.folded, label).first().copied() else {
                continue;
            };
            if let Some(date) = dates_in(&line.residual(start + label.len()))
                .into_iter()
                .max()
            {
                return Some(date);
            }
            let empty_issue = |l: &Line| issue(l) && dates_in(&l.residual(0)).is_empty();
            let before = i.checked_sub(1).and_then(|b| lines.get(b));
            let after = lines.get(i + 1).filter(|l| empty_issue(l));
            let shared = empty_issue(line) || before.is_some_and(empty_issue) || after.is_some();
            let values = lines
                .iter()
                .skip(i + 1 + usize::from(after.is_some()))
                .take_while(|l| !l.has_label())
                .take(if shared { 3 } else { 1 })
                .flat_map(|l| dates_in(&l.residual(0)))
                .collect::<Vec<_>>();
            if values.len() > usize::from(shared) {
                return values.into_iter().max();
            }
        }
    }
    None
}

/// `CA00000AA` (CIE) oppure `YA0000000` (passaporto italiano).
fn has_shape(token: &str, shape: &str) -> bool {
    token.len() == shape.len()
        && token.bytes().zip(shape.bytes()).all(|(c, s)| match s {
            b'L' => c.is_ascii_uppercase(),
            _ => c.is_ascii_digit(),
        })
}

fn detect_kind(lines: &[Line], has_cie_number: bool) -> Option<DocKind> {
    let any = |phrases: &[&str]| phrases.iter().any(|p| lines.iter().any(|l| l.contains(p)));
    if any(&["PATENTE DI GUIDA", "DRIVING LICENCE", "PERMIS DE CONDUIRE"]) {
        Some(DocKind::DrivingLicence)
    } else if any(&[
        "PASSAPORTO",
        "PASSPORT",
        "PASSEPORT",
        "REISEPASS",
        "PASAPORTE",
    ]) {
        Some(DocKind::Passport)
    } else if any(&[
        "CARTA DI IDENTITA",
        "CARTA D'IDENTITA",
        "IDENTITY CARD",
        "CARTE D'IDENTITE",
        "CARTE NATIONALE D'IDENTITE",
        "PERSONALAUSWEIS",
        "DOCUMENTO NACIONAL DE IDENTIDAD",
    ]) {
        Some(if has_cie_number {
            DocKind::ItalianEId
        } else {
            DocKind::IdCard
        })
    } else {
        None
    }
}

/// Campi numerati del modello UE di patente: 1 cognome, 2 nome, 3 nascita, 4b scadenza,
/// 4c autorità, 5 numero.
fn licence_field(lines: &[Line], tag: &str) -> Option<String> {
    let tag: Vec<char> = tag.chars().collect();
    lines.iter().find_map(|line| {
        let start = (0..=line.folded.len().saturating_sub(tag.len())).find(|i| {
            let boundary = i
                .checked_sub(1)
                .and_then(|b| line.folded.get(b))
                .is_none_or(|c| *c == ' ');
            let after = line.folded.get(i + tag.len());
            boundary
                && line.folded.get(*i..i + tag.len()) == Some(tag.as_slice())
                && matches!(after, Some('.' | ' ' | ')'))
        })?;
        let from = start + tag.len() + 1;
        // Sulla stessa riga può seguire un altro campo della serie 4.
        let end = (from..line.folded.len())
            .find(|i| {
                matches!(
                    line.folded.get(*i..i + 3),
                    Some([' ', '4', 'A' | 'B' | 'C' | 'D'])
                )
            })
            .unwrap_or(line.text.len());
        let value = tidy(&line.text.get(from..end)?.iter().collect::<String>());
        (!value.is_empty()).then_some(value)
    })
}

fn issue_place(lines: &[Line]) -> Option<String> {
    // "Comune di nascita/residenza" non è il luogo di rilascio.
    let eligible = |line: &Line| {
        !["COMUNE DI NASCITA", "COMUNE DI RESIDENZA"]
            .iter()
            .any(|p| line.contains(p))
    };
    let blocks: Vec<&[Line]> = (0..lines.len())
        .filter(|i| lines.get(*i).is_some_and(eligible))
        .filter_map(|i| lines.get(i..lines.len().min(i + 3)))
        .collect();
    let labelled = blocks.iter().find_map(|block| {
        let head = block.first()?;
        ["COMUNE DI RILASCIO", "COMUNE DI"]
            .iter()
            .find(|l| head.contains(l))
            .and_then(|l| name_of(block, &[l]))
    });
    labelled.or_else(|| {
        lines.iter().find_map(|line| {
            let start = find_phrase(&line.folded, "QUESTURA DI").first().copied()?;
            Some(line.residual(start + "QUESTURA DI".len())).filter(|v| letters(v) >= 2)
        })
    })
}

/// Applica le euristiche a tutto il testo, ignorando le righe della MRZ.
pub(crate) fn read(text: &str, today: Date) -> LabelData {
    let lines: Vec<Line> = text
        .lines()
        .filter(|l| !l.contains("<<") && !l.contains(['«', '‹']))
        .map(Line::new)
        .filter(|l| !l.text.is_empty())
        .collect();
    let tokens: Vec<String> = lines
        .iter()
        .flat_map(|l| {
            l.folded
                .split(|c| !c.is_ascii_alphanumeric())
                .map(|t| t.iter().collect::<String>())
                .collect::<Vec<_>>()
        })
        .collect();
    let cie_number = tokens.iter().find(|t| has_shape(t, "LLDDDDDLL")).cloned();
    let kind = detect_kind(&lines, cie_number.is_some());
    let mut data = LabelData {
        kind,
        issue_place: issue_place(&lines),
        ..LabelData::default()
    };

    if kind == Some(DocKind::DrivingLicence) {
        let is_name = |v: &String| letters(v) >= 2 && !v.chars().any(|c| c.is_ascii_digit());
        data.surname = licence_field(&lines, "1").filter(is_name);
        data.given_names = licence_field(&lines, "2").filter(is_name);
        if let Some(value) = licence_field(&lines, "3") {
            (data.birth_place, data.birth_date) = place_and_date(&value, today);
        }
        data.expiry = licence_field(&lines, "4B").and_then(|v| {
            let chars: Vec<char> = v.chars().collect();
            let (_, _, y, m, d, short) = *dates(&chars).first()?;
            Date::new(if short { 2000 + y } else { y }, m, d).ok()
        });
        data.document_number =
            licence_field(&lines, "5").filter(|v| v.chars().any(|c| c.is_ascii_digit()));
        return data;
    }

    data.document_number = match kind {
        Some(DocKind::Passport) => tokens.iter().find(|t| has_shape(t, "LLDDDDDDD")).cloned(),
        _ => cie_number,
    };
    data.surname = name_of(&lines, &["COGNOME", "SURNAME"]);
    data.given_names = name_of(&lines, &["NOME", "GIVEN NAMES", "GIVEN NAME"]);
    if let Some(value) = value_of(
        &lines,
        &[
            "LUOGO E DATA DI NASCITA",
            "PLACE AND DATE OF BIRTH",
            "DATA E LUOGO DI NASCITA",
            "DATE AND PLACE OF BIRTH",
            "LUOGO DI NASCITA",
            "PLACE OF BIRTH",
        ],
    ) {
        (data.birth_place, data.birth_date) = place_and_date(&value, today);
    }
    if data.birth_date.is_none() {
        data.birth_date = date_of(&lines, &["DATA DI NASCITA", "DATE OF BIRTH"])
            .and_then(|(y, m, d, short)| birth(y, m, d, short, today));
    }
    data.expiry = expiry_of(&lines);
    // Su queste righe più etichette condividono la riga dei valori: `F 165 ITA`.
    data.sex = value_with(&lines, &["SESSO", "SEX"], 1).and_then(|v| {
        v.split_whitespace().find_map(|t| match t {
            "M" | "M/M" => Some(SexGuess::Male),
            "F" | "F/F" => Some(SexGuess::Female),
            _ => None,
        })
    });
    data.nationality = value_of(&lines, &["CITTADINANZA", "NATIONALITY"]).and_then(|v| {
        v.split_whitespace()
            .find(|t| t.len() == 3 && t.bytes().all(|c| c.is_ascii_uppercase()))
            .map(str::to_string)
    });
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);

    #[test]
    fn reads_cie_front() {
        let data = read(
            "REPUBBLICA ITALIANA\nMINISTERO DELL'INTERNO\nCARTA DI IDENTITÀ / IDENTITY CARD CA00000AA\n\
             COMUNE DI / MUNICIPALITY\nForlì\nCOGNOME / SURNAME\nROSSI\nNOME / NAME\nBIANCA\n\
             LUOGO E DATA DI NASCITA\nPLACE AND DATE OF BIRTH\nROMA (RM) 30.12.1964\n\
             SESSO STATURA CITTADINANZA\nSEX HEIGHT NATIONALITY\nF 165 ITA\n\
             EMISSIONE / ISSUING SCADENZA / EXPIRY\n02.03.2020 30.12.2030\n",
            TODAY,
        );
        assert_eq!(data.kind, Some(DocKind::ItalianEId));
        assert_eq!(data.issue_place.as_deref(), Some("FORLÌ"));
        assert_eq!(data.surname.as_deref(), Some("ROSSI"));
        assert_eq!(data.given_names.as_deref(), Some("BIANCA"));
        assert_eq!(data.document_number.as_deref(), Some("CA00000AA"));
        assert_eq!(data.birth_place.as_deref(), Some("ROMA (RM)"));
        assert_eq!(data.birth_date, Some(date(1964, 12, 30)));
        assert_eq!(data.sex, Some(SexGuess::Female));
        assert_eq!(data.nationality.as_deref(), Some("ITA"));
        assert_eq!(data.expiry, Some(date(2030, 12, 30)));
    }

    #[test]
    fn issue_date_is_never_taken_as_expiry() {
        let expiry = |text: &str| read(text, TODAY).expiry;
        let expected = Some(date(2030, 12, 30));
        for text in [
            "EMISSIONE SCADENZA\n02.03.2020\n30.12.2030",
            "EMISSIONE\nSCADENZA\n02.03.2020 30.12.2030",
            "SCADENZA\nEMISSIONE\n30.12.2030\n02.03.2020",
            "EMISSIONE 02.03.2020 SCADENZA 30.12.2030",
            "SCADENZA 30.12.2030 EMISSIONE 02.03.2020",
            "DATA DI RILASCIO\n02.03.2020\nDATA DI SCADENZA\n30.12.2030",
        ] {
            assert_eq!(expiry(text), expected, "{text}");
        }
        // Una sola data leggibile: non si sa quale sia.
        assert_eq!(expiry("EMISSIONE SCADENZA\n02.03.2020"), None);
    }

    #[test]
    fn value_can_be_on_the_label_line_or_below() {
        let data = read(
            "Cognome: D'Amico\nNome\nNiccolò\nLuogo di nascita: Reggio nell'Emilia (RE)\n\
             Data di nascita 1/2/1990\nSesso: M\nScadenza 03.04.2031\nComune di Bologna",
            TODAY,
        );
        assert_eq!(data.surname.as_deref(), Some("D'AMICO"));
        assert_eq!(data.given_names.as_deref(), Some("NICCOLÒ"));
        assert_eq!(data.birth_place.as_deref(), Some("REGGIO NELL'EMILIA (RE)"));
        assert_eq!(data.birth_date, Some(date(1990, 2, 1)));
        assert_eq!(data.sex, Some(SexGuess::Male));
        assert_eq!(data.expiry, Some(date(2031, 4, 3)));
        assert_eq!(data.issue_place.as_deref(), Some("BOLOGNA"));
    }

    #[test]
    fn shared_value_row_and_place_with_date() {
        let data = read(
            "LUOGO E DATA DI NASCITA / PLACE AND DATE OF BIRTH\nROMA (RM) 30.12.1964\n\
             SESSO / SEX\nF 165 ITA",
            TODAY,
        );
        assert_eq!(data.birth_place.as_deref(), Some("ROMA (RM)"));
        assert_eq!(data.birth_date, Some(date(1964, 12, 30)));
        assert_eq!(data.sex, Some(SexGuess::Female));
    }

    #[test]
    fn birth_municipality_is_not_the_issue_place() {
        assert_eq!(read("COMUNE DI NASCITA\nMILANO", TODAY).issue_place, None);
        let data = read("PASSAPORTO\nQUESTURA DI TORINO", TODAY);
        assert_eq!(data.issue_place.as_deref(), Some("TORINO"));
        assert_eq!(data.kind, Some(DocKind::Passport));
    }

    #[test]
    fn reads_eu_licence_fields() {
        let data = read(
            "PATENTE DI GUIDA REPUBBLICA ITALIANA\n1. ROSSI\n2. MARIO\n3. 01/01/80 ROMA (RM)\n\
             4a. 02/03/2020 4c. MIT-UCO\n4b. 01/01/2030\n5. U1A234567B",
            TODAY,
        );
        assert_eq!(data.kind, Some(DocKind::DrivingLicence));
        assert_eq!(data.surname.as_deref(), Some("ROSSI"));
        assert_eq!(data.given_names.as_deref(), Some("MARIO"));
        assert_eq!(data.birth_date, Some(date(1980, 1, 1)));
        assert_eq!(data.birth_place.as_deref(), Some("ROMA (RM)"));
        assert_eq!(data.expiry, Some(date(2030, 1, 1)));
        assert_eq!(data.document_number.as_deref(), Some("U1A234567B"));
    }

    #[test]
    fn invalid_dates_are_ignored() {
        let chars: Vec<char> = "32.01.2020 12.13.2020 1234.1.2020 5-6-2021"
            .chars()
            .collect();
        let found: Vec<_> = dates(&chars).iter().map(|d| (d.2, d.3, d.4)).collect();
        assert_eq!(found, vec![(2021, 6, 5)]);
    }
}
