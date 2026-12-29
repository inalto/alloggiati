//! Tracciato record da 168 caratteri.

use jiff::civil::Date;

use crate::guest::{Document, Guest, GuestField, GuestType, PlaceCode, Sex};
use crate::text::transliterate_checked;

/// Lunghezza di una riga del tracciato, senza terminatori.
pub const RECORD_LEN: usize = 168;

const SURNAME_LEN: usize = 50;
const NAME_LEN: usize = 30;
pub(crate) const DOC_NUMBER_LEN: usize = 20;
const DOC_TYPE_LEN: usize = 5;
const PLACE_LEN: usize = 9;

/// Errore di composizione o lettura del tracciato. Non contiene dati personali.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    #[error("la riga deve essere di 168 caratteri, trovati {0}")]
    Length(usize),
    #[error("la riga contiene caratteri non ammessi")]
    NotAscii,
    #[error("{0}: valore mancante")]
    Missing(GuestField),
    #[error("{0}: il campo deve essere vuoto")]
    Unexpected(GuestField),
    #[error("{0}: valore non valido")]
    Invalid(GuestField),
    #[error("{0}: contiene caratteri non latini, usare la grafia della zona a lettura ottica")]
    UnsupportedCharacters(GuestField),
    #[error("{field}: massimo {max} caratteri")]
    TooLong { field: GuestField, max: usize },
    #[error("ospite {}: {source}", index + 1)]
    Row {
        /// Posizione nell'elenco, da 0.
        index: usize,
        source: Box<RecordError>,
    },
}

/// Testo traslitterato, non vuoto e senza perdita di caratteri.
pub(crate) fn clean_text(value: &str, field: GuestField) -> Result<String, RecordError> {
    let (text, lossy) = transliterate_checked(value);
    if lossy {
        Err(RecordError::UnsupportedCharacters(field))
    } else if text.is_empty() {
        Err(RecordError::Missing(field))
    } else {
        Ok(text)
    }
}

pub(crate) fn clean_doc_number(value: &str) -> Result<String, RecordError> {
    let field = GuestField::DocumentNumber;
    let text = clean_text(value, field)?;
    if text.len() > DOC_NUMBER_LEN {
        return Err(RecordError::TooLong {
            field,
            max: DOC_NUMBER_LEN,
        });
    }
    Ok(text)
}

fn is_province(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}

fn is_doc_type(s: &str) -> bool {
    s.len() == DOC_TYPE_LEN
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Accoda `text` (ASCII) troncato e completato con spazi fino a `width`.
fn push_padded(out: &mut String, text: &str, width: usize) {
    let end = out.len() + width;
    out.extend(text.chars().take(width));
    while out.len() < end {
        out.push(' ');
    }
}

fn push_date(out: &mut String, date: Date, field: GuestField) -> Result<(), RecordError> {
    if !(1..=9999).contains(&date.year()) {
        return Err(RecordError::Invalid(field));
    }
    out.push_str(&format!(
        "{:02}/{:02}/{:04}",
        date.day(),
        date.month(),
        date.year()
    ));
    Ok(())
}

impl Guest {
    /// Compone la riga: esattamente 168 caratteri ASCII, senza terminatore.
    ///
    /// Controlla solo ciò che serve a una riga ben formata; le regole su date,
    /// tabelle e gruppi sono in [`Guest::validate`] e [`crate::validate_group`].
    pub fn to_record(&self) -> Result<String, RecordError> {
        let mut out = String::with_capacity(RECORD_LEN);
        out.push_str(&self.guest_type.code().to_string());
        push_date(&mut out, self.arrival, GuestField::Arrival)?;
        if !(1..=30).contains(&self.nights) {
            return Err(RecordError::Invalid(GuestField::Nights));
        }
        out.push_str(&format!("{:02}", self.nights));
        push_padded(
            &mut out,
            &clean_text(&self.surname, GuestField::Surname)?,
            SURNAME_LEN,
        );
        push_padded(
            &mut out,
            &clean_text(&self.name, GuestField::Name)?,
            NAME_LEN,
        );
        out.push_str(&self.sex.code().to_string());
        push_date(&mut out, self.birth_date, GuestField::BirthDate)?;

        if self.birth_state.is_italy() {
            let comune = self
                .birth_comune
                .as_ref()
                .ok_or(RecordError::Missing(GuestField::BirthComune))?;
            let province = self
                .birth_province
                .as_ref()
                .ok_or(RecordError::Missing(GuestField::BirthProvince))?
                .trim()
                .to_ascii_uppercase();
            if !is_province(&province) {
                return Err(RecordError::Invalid(GuestField::BirthProvince));
            }
            out.push_str(comune.as_str());
            out.push_str(&province);
        } else {
            if self.birth_comune.is_some() {
                return Err(RecordError::Unexpected(GuestField::BirthComune));
            }
            if self.birth_province.is_some() {
                return Err(RecordError::Unexpected(GuestField::BirthProvince));
            }
            push_padded(&mut out, "", PLACE_LEN + 2);
        }
        out.push_str(self.birth_state.as_str());
        out.push_str(self.citizenship.as_str());

        match (&self.document, self.guest_type.requires_document()) {
            (Some(doc), true) => {
                let doc_type = doc.doc_type.trim().to_ascii_uppercase();
                if !is_doc_type(&doc_type) {
                    return Err(RecordError::Invalid(GuestField::DocumentType));
                }
                out.push_str(&doc_type);
                push_padded(&mut out, &clean_doc_number(&doc.number)?, DOC_NUMBER_LEN);
                out.push_str(doc.issue_place.as_str());
            }
            (None, false) => {
                push_padded(&mut out, "", DOC_TYPE_LEN + DOC_NUMBER_LEN + PLACE_LEN);
            }
            (None, true) => return Err(RecordError::Missing(GuestField::DocumentType)),
            (Some(_), false) => return Err(RecordError::Unexpected(GuestField::DocumentType)),
        }

        if out.len() == RECORD_LEN {
            Ok(out)
        } else {
            Err(RecordError::Length(out.len()))
        }
    }
}

fn parse_date(raw: &str, field: GuestField) -> Result<Date, RecordError> {
    parse_italian_date(raw).ok_or(RecordError::Invalid(field))
}

/// Legge una data `gg/mm/aaaa`, senza tolleranze.
pub(crate) fn parse_italian_date(raw: &str) -> Option<Date> {
    let b = raw.as_bytes();
    let well_formed = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            2 | 5 => *c == b'/',
            _ => c.is_ascii_digit(),
        });
    if !well_formed {
        return None;
    }
    let day = raw.get(0..2)?.parse().ok()?;
    let month = raw.get(3..5)?.parse().ok()?;
    let year = raw.get(6..10)?.parse().ok()?;
    Date::new(year, month, day).ok()
}

fn parse_place(raw: &str, field: GuestField) -> Result<PlaceCode, RecordError> {
    if raw.trim().is_empty() {
        return Err(RecordError::Missing(field));
    }
    PlaceCode::new(raw).map_err(|_| RecordError::Invalid(field))
}

/// Testo allineato a sinistra e non vuoto.
fn parse_text(raw: &str, field: GuestField) -> Result<String, RecordError> {
    let text = raw.trim_end_matches(' ');
    if text.is_empty() {
        Err(RecordError::Missing(field))
    } else if text.starts_with(' ') {
        Err(RecordError::Invalid(field))
    } else {
        Ok(text.to_owned())
    }
}

/// Legge una riga del tracciato (inverso di [`Guest::to_record`]).
/// Un terminatore CR/LF finale è ignorato.
pub fn parse_record(line: &str) -> Result<Guest, RecordError> {
    let line = line.trim_end_matches(['\r', '\n']);
    if !line.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        return Err(RecordError::NotAscii);
    }
    if line.len() != RECORD_LEN {
        return Err(RecordError::Length(line.len()));
    }

    // Offset 0-based di docs/ricerca/02, §1. La riga è ASCII di 168 byte.
    let guest_type = line[0..2]
        .parse()
        .ok()
        .and_then(GuestType::from_code)
        .ok_or(RecordError::Invalid(GuestField::GuestType))?;
    let nights_raw = line[12..14].trim();
    let nights = Some(nights_raw)
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|n| (1..=30).contains(n))
        .ok_or(RecordError::Invalid(GuestField::Nights))?;
    let sex = match &line[94..95] {
        "1" => Sex::Male,
        "2" => Sex::Female,
        _ => return Err(RecordError::Invalid(GuestField::Sex)),
    };

    let birth_state = parse_place(&line[116..125], GuestField::BirthState)?;
    let (comune, province) = (&line[105..114], &line[114..116]);
    let (birth_comune, birth_province) = if birth_state.is_italy() {
        if province.trim().is_empty() {
            return Err(RecordError::Missing(GuestField::BirthProvince));
        }
        if !is_province(province) {
            return Err(RecordError::Invalid(GuestField::BirthProvince));
        }
        (
            Some(parse_place(comune, GuestField::BirthComune)?),
            Some(province.to_owned()),
        )
    } else {
        if !comune.trim().is_empty() {
            return Err(RecordError::Unexpected(GuestField::BirthComune));
        }
        if !province.trim().is_empty() {
            return Err(RecordError::Unexpected(GuestField::BirthProvince));
        }
        (None, None)
    };

    let document = if guest_type.requires_document() {
        let doc_type = &line[134..139];
        if doc_type.trim().is_empty() {
            return Err(RecordError::Missing(GuestField::DocumentType));
        }
        if !is_doc_type(doc_type) {
            return Err(RecordError::Invalid(GuestField::DocumentType));
        }
        Some(Document {
            doc_type: doc_type.to_owned(),
            number: parse_text(&line[139..159], GuestField::DocumentNumber)?,
            issue_place: parse_place(&line[159..168], GuestField::DocumentIssuePlace)?,
        })
    } else {
        if !line[134..168].trim().is_empty() {
            return Err(RecordError::Unexpected(GuestField::DocumentType));
        }
        None
    };

    Ok(Guest {
        guest_type,
        arrival: parse_date(&line[2..12], GuestField::Arrival)?,
        nights,
        surname: parse_text(&line[14..64], GuestField::Surname)?,
        name: parse_text(&line[64..94], GuestField::Name)?,
        sex,
        birth_date: parse_date(&line[95..105], GuestField::BirthDate)?,
        birth_comune,
        birth_province,
        birth_state,
        citizenship: parse_place(&line[125..134], GuestField::Citizenship)?,
        document,
    })
}

/// Compone le righe di tutti gli ospiti, nell'ordine dato. In caso di errore
/// [`RecordError::Row`] indica l'ospite. Non verifica la composizione dei
/// gruppi: usare prima [`crate::validate_group`].
pub fn build_records(guests: &[Guest]) -> Result<Vec<String>, RecordError> {
    guests
        .iter()
        .enumerate()
        .map(|(index, guest)| {
            guest.to_record().map_err(|e| RecordError::Row {
                index,
                source: Box::new(e),
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use jiff::civil::date;

    pub(crate) fn code(s: &str) -> PlaceCode {
        PlaceCode::new(s).unwrap()
    }

    pub(crate) fn italian() -> Guest {
        Guest {
            guest_type: GuestType::Single,
            arrival: date(2026, 12, 29),
            nights: 3,
            surname: "Rossi".into(),
            name: "Nicolò".into(),
            sex: Sex::Male,
            birth_date: date(1980, 2, 1),
            birth_comune: Some(code("412058091")),
            birth_province: Some("RM".into()),
            birth_state: PlaceCode::italy(),
            citizenship: PlaceCode::italy(),
            document: Some(Document {
                doc_type: "IDELE".into(),
                number: "CA12345AA".into(),
                issue_place: code("412058091"),
            }),
        }
    }

    pub(crate) fn foreign_member() -> Guest {
        Guest {
            guest_type: GuestType::FamilyMember,
            sex: Sex::Female,
            surname: "Müller".into(),
            name: "Anna Lena".into(),
            birth_comune: None,
            birth_province: None,
            birth_state: code("100000216"),
            citizenship: code("100000241"),
            document: None,
            ..italian()
        }
    }

    #[test]
    fn every_field_is_at_its_official_offset() {
        let r = italian().to_record().unwrap();
        assert_eq!(r.len(), 168);
        assert!(r.is_ascii());
        assert_eq!(&r[0..2], "16");
        assert_eq!(&r[2..12], "29/12/2026");
        assert_eq!(&r[12..14], "03");
        assert_eq!(&r[14..64], format!("{:<50}", "ROSSI"));
        assert_eq!(&r[64..94], format!("{:<30}", "NICOLO'"));
        assert_eq!(&r[94..95], "1");
        assert_eq!(&r[95..105], "01/02/1980");
        assert_eq!(&r[105..114], "412058091");
        assert_eq!(&r[114..116], "RM");
        assert_eq!(&r[116..125], "100000100");
        assert_eq!(&r[125..134], "100000100");
        assert_eq!(&r[134..139], "IDELE");
        assert_eq!(&r[139..159], format!("{:<20}", "CA12345AA"));
        assert_eq!(&r[159..168], "412058091");
    }

    #[test]
    fn foreign_member_has_blank_comune_and_document() {
        let r = foreign_member().to_record().unwrap();
        assert_eq!(r.len(), 168);
        assert_eq!(&r[0..2], "19");
        assert_eq!(&r[94..95], "2");
        assert_eq!(&r[105..116], " ".repeat(11));
        assert_eq!(&r[116..134], "100000216100000241");
        assert_eq!(&r[134..168], " ".repeat(34));
    }

    #[test]
    fn round_trip() {
        for mut guest in [italian(), foreign_member()] {
            let line = guest.to_record().unwrap();
            guest.surname = crate::transliterate(&guest.surname);
            guest.name = crate::transliterate(&guest.name);
            let parsed = parse_record(&line).unwrap();
            assert_eq!(parsed, guest);
            assert_eq!(parsed.to_record().unwrap(), line);
            assert_eq!(parse_record(&format!("{line}\r\n")).unwrap(), guest);
        }
    }

    #[test]
    fn long_names_are_truncated_after_transliteration() {
        let mut g = italian();
        g.surname = "ß".repeat(40);
        g.name = "Ö".repeat(31);
        let r = g.to_record().unwrap();
        assert_eq!(r.len(), 168);
        assert_eq!(&r[14..64], "S".repeat(50));
        assert_eq!(&r[64..94], "OE".repeat(15));
        assert_eq!(&r[94..95], "1");
    }

    #[test]
    fn rejects_unrepresentable_guests() {
        let check = |edit: fn(&mut Guest), expected: RecordError| {
            let mut g = italian();
            edit(&mut g);
            assert_eq!(g.to_record(), Err(expected));
        };
        use GuestField as F;
        check(|g| g.nights = 0, RecordError::Invalid(F::Nights));
        check(|g| g.nights = 31, RecordError::Invalid(F::Nights));
        check(
            |g| g.surname = "  ".into(),
            RecordError::Missing(F::Surname),
        );
        check(
            |g| g.name = "Иван".into(),
            RecordError::UnsupportedCharacters(F::Name),
        );
        check(
            |g| g.birth_comune = None,
            RecordError::Missing(F::BirthComune),
        );
        check(
            |g| g.birth_province = Some("ROMA".into()),
            RecordError::Invalid(F::BirthProvince),
        );
        check(
            |g| g.birth_state = code("100000216"),
            RecordError::Unexpected(F::BirthComune),
        );
        check(|g| g.document = None, RecordError::Missing(F::DocumentType));
        check(
            |g| g.guest_type = GuestType::GroupMember,
            RecordError::Unexpected(F::DocumentType),
        );
        check(
            |g| g.birth_date = date(-5, 1, 1),
            RecordError::Invalid(F::BirthDate),
        );
        check(
            |g| g.document.as_mut().unwrap().number = "A".repeat(21),
            RecordError::TooLong {
                field: F::DocumentNumber,
                max: 20,
            },
        );
        check(
            |g| g.document.as_mut().unwrap().doc_type = "CI".into(),
            RecordError::Invalid(F::DocumentType),
        );
    }

    #[test]
    fn parse_rejects_malformed_lines() {
        let line = italian().to_record().unwrap();
        let with = |range: std::ops::Range<usize>, value: &str| {
            let mut l = line.clone();
            l.replace_range(range, value);
            parse_record(&l)
        };
        use GuestField as F;
        assert_eq!(parse_record(&line[..167]), Err(RecordError::Length(167)));
        assert_eq!(
            parse_record(&format!("{line} ")),
            Err(RecordError::Length(169))
        );
        assert_eq!(with(14..16, "È"), Err(RecordError::NotAscii));
        assert_eq!(with(0..2, "21"), Err(RecordError::Invalid(F::GuestType)));
        assert_eq!(
            with(2..12, "31/02/2026"),
            Err(RecordError::Invalid(F::Arrival))
        );
        assert_eq!(
            with(2..12, "2026-12-29"),
            Err(RecordError::Invalid(F::Arrival))
        );
        assert_eq!(with(12..14, "+3"), Err(RecordError::Invalid(F::Nights)));
        assert_eq!(with(94..95, "X"), Err(RecordError::Invalid(F::Sex)));
        assert_eq!(
            with(105..114, "         "),
            Err(RecordError::Missing(F::BirthComune))
        );
        assert_eq!(
            with(125..134, "10000010A"),
            Err(RecordError::Invalid(F::Citizenship))
        );
        // Documento presente su un familiare.
        assert_eq!(
            with(0..2, "19"),
            Err(RecordError::Unexpected(F::DocumentType))
        );
        assert_eq!(with(12..14, " 3").unwrap().nights, 3);
    }

    #[test]
    fn build_records_reports_the_failing_guest() {
        let mut bad = foreign_member();
        bad.nights = 99;
        let err = build_records(&[italian(), bad]).unwrap_err();
        assert_eq!(
            err.to_string(),
            "ospite 2: giorni di permanenza: valore non valido"
        );
        let ok = build_records(&[italian(), foreign_member()]).unwrap();
        assert!(ok.iter().all(|r| r.len() == RECORD_LEN));
    }

    #[test]
    fn guest_json_is_camel_case_and_validates_codes() {
        let json = serde_json::to_value(italian()).unwrap();
        assert_eq!(json["guestType"], "single");
        assert_eq!(json["birthComune"], "412058091");
        assert_eq!(json["birthDate"], "1980-02-01");
        assert_eq!(
            serde_json::from_value::<Guest>(json.clone()).unwrap(),
            italian()
        );
        let mut broken = json;
        broken["citizenship"] = "ITA".into();
        assert!(serde_json::from_value::<Guest>(broken).is_err());
    }
}
