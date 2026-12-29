//! Dai dati grezzi letti sul documento ai codici ufficiali della schedina.

use std::fmt;

use alloggiati_docscan::{Confidence, DocKind, Field, ScannedDocument, SexGuess, Source};
use alloggiati_domain::{DocType, GuestField, Place, PlaceKind, Sex, Tables, transliterate};
use jiff::civil::Date;
use serde::Serialize;

use crate::app::App;

/// Codice MRZ dell'Italia.
const ITALY_ISO3: &str = "ITA";
/// Diciture che precedono il nome del comune nel luogo di rilascio.
const ISSUER_PREFIXES: [&str; 6] = [
    "COMUNE DI ",
    "COMUNE ",
    "QUESTURA DI ",
    "QUESTURA ",
    "MUNICIPALITY OF ",
    "MUNICIPALITY ",
];
/// Abbastanza da contenere tutti gli omonimi esatti, che la ricerca mette per primi.
const SEARCH_LIMIT: usize = 50;

/// Proposta di compilazione ricavata da un documento.
///
/// I luoghi e il tipo di documento portano già codice e descrizione. Ciò che il
/// documento non dice resta vuoto: non viene mai dedotto (per esempio lo stato
/// di nascita dalla cittadinanza).
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestDraft {
    pub surname: Field<String>,
    pub name: Field<String>,
    pub sex: Field<Sex>,
    pub birth_date: Field<Date>,
    /// Solo per i nati in Italia; contiene anche la provincia.
    pub birth_comune: Field<Place>,
    pub birth_state: Field<Place>,
    pub citizenship: Field<Place>,
    pub document_type: Field<DocType>,
    pub document_number: Field<String>,
    /// Comune se rilasciato in Italia, altrimenti stato.
    pub document_issue_place: Field<Place>,
    pub document_expiry: Field<Date>,
    /// Campi mancanti o non verificati, da evidenziare per il controllo.
    pub fields_to_check: Vec<GuestField>,
    /// Avvisi per l'utente, in italiano.
    pub warnings: Vec<String>,
}

/// `Debug` non mostra i dati personali.
impl fmt::Debug for GuestDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GuestDraft")
            .field("fields_to_check", &self.fields_to_check)
            .finish_non_exhaustive()
    }
}

impl App {
    /// Converte i dati letti da un documento in una proposta di schedina.
    pub fn map_scan(&self, scan: &ScannedDocument, today: Date) -> GuestDraft {
        map_scan(scan, today)
    }
}

fn map_scan(scan: &ScannedDocument, today: Date) -> GuestDraft {
    let tables = Tables::embedded();
    let mut draft = GuestDraft {
        surname: text(&scan.surname),
        name: text(&scan.given_names),
        sex: convert(&scan.sex, |sex| {
            Some(match sex {
                SexGuess::Male => Sex::Male,
                SexGuess::Female => Sex::Female,
            })
        }),
        birth_date: scan.birth_date.clone(),
        document_type: document_type(tables, scan),
        document_number: convert(&scan.document_number, |number| {
            let number: String = transliterate(number).split_whitespace().collect();
            (!number.is_empty()).then_some(number)
        }),
        document_expiry: scan.expiry.clone(),
        warnings: scan.warnings.clone(),
        ..GuestDraft::default()
    };
    draft.citizenship = state(
        tables,
        &scan.nationality_iso3,
        "Cittadinanza",
        &mut draft.warnings,
    );
    map_birth_place(tables, scan, today, &mut draft);
    map_issue_place(tables, scan, today, &mut draft);
    draft.fields_to_check = fields_to_check(&draft);
    draft
}

/// Stessa affidabilità e provenienza; vuoto se il valore non è convertibile.
fn convert<T, U>(field: &Field<T>, convert: impl FnOnce(&T) -> Option<U>) -> Field<U> {
    match field.value.as_ref().and_then(convert) {
        Some(value) => Field::new(value, field.confidence, field.source),
        None => Field::default(),
    }
}

fn text(field: &Field<String>) -> Field<String> {
    convert(field, |value| {
        let value = transliterate(value);
        (!value.is_empty()).then_some(value)
    })
}

fn state(
    tables: &Tables,
    iso3: &Field<String>,
    what: &str,
    warnings: &mut Vec<String>,
) -> Field<Place> {
    let found = convert(iso3, |code| tables.state_by_iso3(code).cloned());
    if let (Some(code), None) = (&iso3.value, &found.value) {
        warnings.push(format!(
            "{what}: lo stato con codice {code} non è nelle tabelle ufficiali, sceglilo a mano."
        ));
    }
    found
}

fn document_type(tables: &Tables, scan: &ScannedDocument) -> Field<DocType> {
    let code = match scan.kind {
        Some(DocKind::ItalianEId) => "IDELE",
        Some(DocKind::Passport) => "PASOR",
        Some(DocKind::IdCard) => "IDENT",
        Some(DocKind::DrivingLicence) => "PATEN",
        Some(DocKind::Unknown) | None => return Field::default(),
    };
    let Some(found) = tables.document_types().iter().find(|d| d.code == code) else {
        return Field::default();
    };
    // Il tipo non ha un'affidabilità propria: vale quella della fonte. La MRZ non
    // distingue, per esempio, un passaporto ordinario da uno di servizio.
    let source = scan.issuing_state_iso3.source;
    let confidence = if !scan.issuing_state_iso3.is_empty() && source == Source::Mrz {
        Confidence::Likely
    } else {
        Confidence::Guess
    };
    Field::new(found.clone(), confidence, source)
}

fn map_birth_place(tables: &Tables, scan: &ScannedDocument, today: Date, draft: &mut GuestDraft) {
    let belfiore = &scan.birth_place_belfiore;
    if let Some(code) = &belfiore.value {
        if code.to_ascii_uppercase().starts_with('Z') {
            draft.birth_state = convert(belfiore, |c| tables.state_by_belfiore(c).cloned());
            if draft.birth_state.is_empty() {
                draft.warnings.push(format!(
                    "Stato di nascita con codice {code} non riconosciuto: sceglilo a mano."
                ));
            }
            return;
        }
        draft.birth_state = italy(tables, belfiore);
        // Il comune dipende anche dalla data: vale la meno affidabile delle due.
        let confidence = belfiore.confidence.min(scan.birth_date.confidence);
        let comune = scan
            .birth_date
            .value
            .and_then(|birth| tables.comune_by_belfiore(code, birth));
        match comune {
            Some(place) => {
                draft.birth_comune = Field::new(place.clone(), confidence, belfiore.source);
            }
            None => {
                // Il testo stampato può bastare dove il codice è ambiguo.
                draft.birth_comune = convert(&scan.birth_place_text, |text| {
                    find_comune(tables, text, scan.birth_date.value.unwrap_or(today))
                });
                if draft.birth_comune.is_empty() {
                    draft.warnings.push(format!(
                        "Comune di nascita con codice {code} non riconosciuto: sceglilo a mano."
                    ));
                }
            }
        }
        return;
    }

    let text = &scan.birth_place_text;
    let Some(value) = &text.value else { return };
    let birth = scan.birth_date.value.unwrap_or(today);
    // Su un documento estero senza provincia un nome uguale a un comune italiano
    // è più probabilmente una città straniera.
    let foreign = scan
        .issuing_state_iso3
        .value
        .as_deref()
        .is_some_and(|iso| iso != ITALY_ISO3);
    let comune = (!foreign || split_hint(value).1.is_some())
        .then(|| find_comune(tables, value, birth))
        .flatten();
    if let Some(comune) = comune {
        draft.birth_comune = Field::new(comune, text.confidence, text.source);
        draft.birth_state = italy(tables, text);
    } else {
        draft.birth_state = convert(text, |value| find_state(tables, value));
    }
    if draft.birth_state.is_empty() {
        draft
            .warnings
            .push("Luogo di nascita letto ma non riconosciuto: sceglilo a mano.".to_owned());
    }
}

fn map_issue_place(tables: &Tables, scan: &ScannedDocument, today: Date, draft: &mut GuestDraft) {
    let issuer = &scan.issuing_state_iso3;
    let italian =
        scan.kind == Some(DocKind::ItalianEId) || issuer.value.as_deref() == Some(ITALY_ISO3);
    if !italian && !issuer.is_empty() {
        draft.document_issue_place = state(
            tables,
            issuer,
            "Rilascio del documento",
            &mut draft.warnings,
        );
        return;
    }
    draft.document_issue_place = convert(&scan.issue_place_text, |text| {
        let name = transliterate(text);
        let name = ISSUER_PREFIXES
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))
            .unwrap_or(&name);
        find_comune(tables, name, today)
    });
    if italian && draft.document_issue_place.is_empty() {
        draft
            .warnings
            .push("Comune di rilascio del documento non riconosciuto: sceglilo a mano.".to_owned());
    }
}

fn italy<T>(tables: &Tables, origin: &Field<T>) -> Field<Place> {
    match tables.place(alloggiati_domain::ITALY) {
        Some(place) => Field::new(place.clone(), origin.confidence, origin.source),
        None => Field::default(),
    }
}

/// Separa `ROMA (RM)`, `ROMA RM` o `TIRANA (ALB)` in nome e sigla.
fn split_hint(text: &str) -> (String, Option<String>) {
    let text = transliterate(text);
    let text = text.trim_end_matches(')').trim_end();
    let split = match text.rsplit_once('(') {
        Some((name, hint)) => Some((name, hint, true)),
        None => text
            .rsplit_once(' ')
            .map(|(name, hint)| (name, hint, false)),
    };
    match split {
        Some((name, hint, bracketed))
            if is_code(hint.trim(), if bracketed { 1..=3 } else { 2..=2 }) =>
        {
            (name.trim().to_owned(), Some(hint.trim().to_owned()))
        }
        _ => (text.to_owned(), None),
    }
}

fn is_code(text: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Solo lettere e cifre: apostrofi, trattini e spazi cambiano da fonte a fonte.
fn key(name: &str) -> String {
    transliterate(name)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// Comune con quel nome esatto, se univoco. Con la sigla la provincia deve
/// coincidere; fra soppresso e ricostituito vale quello in vigore alla data.
fn find_comune(tables: &Tables, text: &str, on: Date) -> Option<Place> {
    let whole = transliterate(text);
    let (name, hint) = split_hint(text);
    let exact = |name: &str| -> Vec<&Place> {
        let wanted = key(name);
        tables
            .search_places(name, Some(PlaceKind::Comune), None, SEARCH_LIMIT)
            .into_iter()
            .filter(|p| key(&p.name) == wanted)
            .collect()
    };
    let mut found = exact(&name);
    if let Some(hint) = &hint {
        found.retain(|p| p.province == *hint);
        if found.is_empty() {
            // Le ultime due lettere potevano far parte del nome.
            found = exact(&whole);
        }
    }
    if found.iter().any(|p| p.is_valid_on(on)) {
        found.retain(|p| p.is_valid_on(on));
    }
    let first = *found.first()?;
    if found.iter().any(|p| p.province != first.province) {
        return None;
    }
    found
        .into_iter()
        .min_by_key(|p| p.end_validity.unwrap_or(Date::MAX))
        .cloned()
}

/// Stato indicato per esteso (`ALBANIA`) o come sigla (`TIRANA (ALB)`).
fn find_state(tables: &Tables, text: &str) -> Option<Place> {
    let (name, hint) = split_hint(text);
    if let Some(place) = hint
        .filter(|h| h.len() == 3)
        .and_then(|h| tables.state_by_iso3(&h))
    {
        return Some(place.clone());
    }
    let wanted = key(&name);
    tables
        .search_places(&name, Some(PlaceKind::State), None, SEARCH_LIMIT)
        .into_iter()
        .find(|p| key(&p.name) == wanted)
        .cloned()
}

fn fields_to_check(draft: &GuestDraft) -> Vec<GuestField> {
    fn uncertain<T>(field: &Field<T>) -> bool {
        field.is_empty() || field.confidence < Confidence::Verified
    }
    let born_abroad = draft
        .birth_state
        .value
        .as_ref()
        .is_some_and(|p| !p.code.is_italy());
    [
        (GuestField::Surname, uncertain(&draft.surname)),
        (GuestField::Name, uncertain(&draft.name)),
        (GuestField::Sex, uncertain(&draft.sex)),
        (GuestField::BirthDate, uncertain(&draft.birth_date)),
        (GuestField::BirthState, uncertain(&draft.birth_state)),
        (
            GuestField::BirthComune,
            !born_abroad && uncertain(&draft.birth_comune),
        ),
        (GuestField::Citizenship, uncertain(&draft.citizenship)),
        (GuestField::DocumentType, uncertain(&draft.document_type)),
        (
            GuestField::DocumentNumber,
            uncertain(&draft.document_number),
        ),
        (
            GuestField::DocumentIssuePlace,
            uncertain(&draft.document_issue_place),
        ),
    ]
    .into_iter()
    .filter_map(|(field, check)| check.then_some(field))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloggiati_docscan::{extract_from_text, fiscal_code};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);
    /// Facsimile ministeriale della CIE (docs/ricerca/04).
    const CIE: &str = "C<ITACA00000AA4<<<<<<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<<<<<<<<<<<<";

    fn cf(prefix: &str) -> String {
        ('A'..='Z')
            .map(|c| format!("{prefix}{c}"))
            .find(|c| fiscal_code::parse_at(c, TODAY).is_ok())
            .unwrap()
    }

    fn code(field: &Field<Place>) -> Option<&str> {
        field.value.as_ref().map(|p| p.code.as_str())
    }

    fn guess(value: &str) -> Field<String> {
        Field::new(value.to_owned(), Confidence::Guess, Source::Ocr)
    }

    fn has_warning(draft: &GuestDraft, part: &str) -> bool {
        draft.warnings.iter().any(|w| w.contains(part))
    }

    #[test]
    fn cie_facsimile_front_and_back() {
        let text = format!("COMUNE DI\nTIVOLI\n{}\n{CIE}", cf("RSSBNC64T70H501"));
        let draft = map_scan(&extract_from_text(&text, TODAY), TODAY);
        assert_eq!(draft.surname.value.as_deref(), Some("ROSSI"));
        assert_eq!(draft.name.value.as_deref(), Some("BIANCA"));
        assert_eq!(draft.sex.value, Some(Sex::Female));
        assert_eq!(draft.birth_date.value, Some(date(1964, 12, 30)));
        let comune = draft.birth_comune.value.as_ref().unwrap();
        assert_eq!(
            (comune.code.as_str(), comune.province.as_str()),
            ("412058091", "RM")
        );
        assert_eq!(draft.birth_comune.confidence, Confidence::Verified);
        assert_eq!(code(&draft.birth_state), Some("100000100"));
        assert_eq!(code(&draft.citizenship), Some("100000100"));
        assert_eq!(draft.document_type.value.as_ref().unwrap().code, "IDELE");
        assert_eq!(draft.document_number.value.as_deref(), Some("CA00000AA"));
        assert_eq!(
            draft.document_issue_place.value.as_ref().unwrap().name,
            "TIVOLI"
        );
        assert_eq!(
            draft.fields_to_check,
            [
                GuestField::Surname,
                GuestField::Name,
                GuestField::Citizenship,
                GuestField::DocumentType,
                GuestField::DocumentIssuePlace,
            ]
        );
        assert!(has_warning(&draft, "scaduto"));
        let json = serde_json::to_value(&draft).unwrap();
        assert_eq!(json["birthComune"]["value"]["name"], "ROMA");
        assert_eq!(json["fieldsToCheck"][3], "documentType");
        assert!(!format!("{draft:?}").contains("ROSSI"));
    }

    #[test]
    fn cie_back_alone_does_not_invent_places() {
        let draft = map_scan(&extract_from_text(CIE, TODAY), TODAY);
        assert!(draft.birth_state.is_empty() && draft.birth_comune.is_empty());
        assert!(draft.document_issue_place.is_empty());
        assert!(has_warning(&draft, "Comune di rilascio"));
        for field in [
            GuestField::BirthState,
            GuestField::BirthComune,
            GuestField::DocumentIssuePlace,
        ] {
            assert!(draft.fields_to_check.contains(&field));
        }
    }

    #[test]
    fn foreign_passport_uses_issuing_state() {
        let mut scan = ScannedDocument {
            kind: Some(DocKind::Passport),
            surname: guess("Müller"),
            document_number: guess("c01x 00t47"),
            nationality_iso3: Field::new("D".into(), Confidence::Likely, Source::Mrz),
            issuing_state_iso3: Field::new("D".into(), Confidence::Likely, Source::Mrz),
            birth_place_text: guess("ROMA"),
            ..ScannedDocument::default()
        };
        let draft = map_scan(&scan, TODAY);
        assert_eq!(draft.surname.value.as_deref(), Some("MUELLER"));
        assert_eq!(draft.document_number.value.as_deref(), Some("C01X00T47"));
        assert_eq!(draft.document_type.value.as_ref().unwrap().code, "PASOR");
        let germany = Tables::embedded().state_by_iso3("DEU").unwrap();
        assert_eq!(code(&draft.citizenship), Some(germany.code.as_str()));
        assert_eq!(
            code(&draft.document_issue_place),
            Some(germany.code.as_str())
        );
        // Città senza provincia su un documento estero: nessuna ipotesi.
        assert!(draft.birth_state.is_empty() && has_warning(&draft, "Luogo di nascita"));

        scan.birth_place_text = guess("Roma (RM)");
        assert_eq!(
            code(&map_scan(&scan, TODAY).birth_comune),
            Some("412058091")
        );

        scan.birth_place_text = guess("TIRANA (ALB)");
        let draft = map_scan(&scan, TODAY);
        assert_eq!(code(&draft.birth_state), Some("100000201"));
        assert!(!draft.fields_to_check.contains(&GuestField::BirthComune));

        scan.nationality_iso3.value = Some("GIB".into());
        let draft = map_scan(&scan, TODAY);
        assert!(draft.citizenship.is_empty() && has_warning(&draft, "GIB"));
    }

    #[test]
    fn born_abroad_from_fiscal_code() {
        let scan = ScannedDocument {
            birth_place_belfiore: Field::new(
                "Z100".into(),
                Confidence::Verified,
                Source::FiscalCode,
            ),
            // Il codice vince sul testo.
            birth_place_text: guess("ROMA (RM)"),
            ..ScannedDocument::default()
        };
        let draft = map_scan(&scan, TODAY);
        assert_eq!(code(&draft.birth_state), Some("100000201"));
        assert!(draft.birth_comune.is_empty());
        assert!(!draft.fields_to_check.contains(&GuestField::BirthState));
        assert!(!draft.fields_to_check.contains(&GuestField::BirthComune));

        let unknown = ScannedDocument {
            birth_place_belfiore: Field::new(
                "Z999".into(),
                Confidence::Verified,
                Source::FiscalCode,
            ),
            ..ScannedDocument::default()
        };
        let draft = map_scan(&unknown, TODAY);
        assert!(draft.birth_state.is_empty() && has_warning(&draft, "Z999"));
    }

    #[test]
    fn comune_confidence_depends_on_birth_date() {
        let scan = ScannedDocument {
            birth_date: Field::new(date(1964, 12, 30), Confidence::Likely, Source::FiscalCode),
            birth_place_belfiore: Field::new(
                "H501".into(),
                Confidence::Verified,
                Source::FiscalCode,
            ),
            ..ScannedDocument::default()
        };
        let draft = map_scan(&scan, TODAY);
        assert_eq!(draft.birth_comune.confidence, Confidence::Likely);
        assert_eq!(draft.birth_state.confidence, Confidence::Verified);
    }

    #[test]
    fn comune_names_need_an_exact_and_unique_match() {
        let find =
            |text: &str| find_comune(Tables::embedded(), text, TODAY).map(|p| (p.name, p.province));
        let some = |name: &str, province: &str| Some((name.to_owned(), province.to_owned()));
        // Omonimi attivi in due province.
        assert_eq!(find("CASTRO"), None);
        assert_eq!(find("Castro (BG)"), some("CASTRO", "BG"));
        assert_eq!(find("CASTRO LE"), some("CASTRO", "LE"));
        assert_eq!(find("ROMA (MI)"), None);
        assert_eq!(find("ROM"), None);
        assert_eq!(find("l'aquila (aq)").map(|p| p.1), Some("AQ".into()));
        assert_eq!(find(""), None);
        // Soppresso nel 1992 a Milano e ricostituito a Lodi.
        assert_eq!(find("ABBADIA CERRETO"), some("ABBADIA CERRETO", "LO"));
    }

    #[test]
    fn issue_place_prefixes_are_removed() {
        let scan = ScannedDocument {
            kind: Some(DocKind::Passport),
            issuing_state_iso3: Field::new("ITA".into(), Confidence::Likely, Source::Mrz),
            issue_place_text: guess("Questura di Roma"),
            ..ScannedDocument::default()
        };
        assert_eq!(
            code(&map_scan(&scan, TODAY).document_issue_place),
            Some("412058091")
        );
    }

    #[test]
    fn empty_scan_marks_everything() {
        let draft = map_scan(&ScannedDocument::default(), TODAY);
        assert_eq!(draft.fields_to_check.len(), 10);
        assert!(draft.warnings.is_empty());
    }
}
