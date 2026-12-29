//! Combina MRZ, codice fiscale ed etichette in un unico risultato.

use jiff::civil::Date;

use crate::fiscal_code::{self, FiscalCode};
use crate::labels;
use crate::mrz::{self, Mrz, MrzFormat};
use crate::types::{Confidence, DocKind, Field, ScannedDocument, Source};

const NO_MRZ: &str =
    "Zona a lettura ottica (MRZ) non trovata: controlla tutti i dati con il documento.";

/// Estrae i dati dal testo OCR di uno o più lati del documento.
///
/// I valori confermati dalla MRZ non vengono mai sostituiti da altre fonti.
pub fn extract_from_text(text: &str, today: Date) -> ScannedDocument {
    let mut doc = ScannedDocument::default();
    let mrz = mrz::find_in_text_at(text, today);
    if let Some(mrz) = &mrz {
        apply_mrz(&mut doc, mrz);
    }
    if let Some(cf) = fiscal_code::find_in_text_at(text, today) {
        apply_fiscal_code(&mut doc, &cf);
    }
    apply_labels(&mut doc, text, today);
    if mrz.is_none() {
        doc.warnings.push(NO_MRZ.to_string());
    }
    if let Some(expiry) = doc.expiry.value.filter(|e| *e < today) {
        doc.warnings.push(format!(
            "Il documento risulta scaduto il {}.",
            italian_date(expiry)
        ));
    }
    doc
}

fn italian_date(date: Date) -> String {
    format!("{:02}/{:02}/{}", date.day(), date.month(), date.year())
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

fn document_kind(mrz: &Mrz) -> DocKind {
    let italian = mrz.issuing_state == "ITA";
    match (mrz.format, mrz.document_code.bytes().next()) {
        (_, Some(b'P')) if mrz.format != MrzFormat::Td1 => DocKind::Passport,
        (MrzFormat::Td1, Some(b'C')) if italian => DocKind::ItalianEId,
        // Altri documenti italiani con MRZ non sono per forza carte d'identità.
        (MrzFormat::Td1 | MrzFormat::Td2, Some(b'A' | b'C' | b'I')) if !italian => DocKind::IdCard,
        _ => DocKind::Unknown,
    }
}

fn apply_mrz(doc: &mut ScannedDocument, mrz: &Mrz) {
    let kind = document_kind(mrz);
    doc.kind = Some(kind);
    if kind == DocKind::Unknown {
        doc.warnings
            .push("Tipo di documento non riconosciuto: selezionalo a mano.".to_string());
    }
    // Un check digit isolato torna per caso una volta su dieci: serve anche il composito.
    let confidence = |ok: bool| match (ok, mrz.checks.composite) {
        (true, true) => Confidence::Verified,
        (true, false) => Confidence::Likely,
        (false, _) => Confidence::Guess,
    };
    let source = Source::Mrz;
    doc.surname
        .fill(non_empty(&mrz.surname), Confidence::Likely, source);
    doc.given_names
        .fill(non_empty(&mrz.given_names), Confidence::Likely, source);
    doc.sex.fill(mrz.sex, Confidence::Likely, source);
    doc.nationality_iso3
        .fill(non_empty(&mrz.nationality), Confidence::Likely, source);
    doc.issuing_state_iso3
        .fill(non_empty(&mrz.issuing_state), Confidence::Likely, source);
    doc.birth_date
        .fill(mrz.birth_date, confidence(mrz.checks.birth_date), source);
    doc.expiry
        .fill(mrz.expiry, confidence(mrz.checks.expiry), source);
    doc.document_number.fill(
        non_empty(&mrz.document_number),
        if mrz.document_number_inferred {
            Confidence::Likely
        } else {
            confidence(mrz.checks.document_number)
        },
        source,
    );

    let mut warn = |condition: bool, text: &str| {
        if condition {
            doc.warnings.push(text.to_string());
        }
    };
    warn(
        !mrz.checks.document_number,
        "Il numero del documento non supera il controllo della MRZ: verificalo.",
    );
    warn(
        mrz.document_number_inferred,
        "Il numero del documento è stato corretto automaticamente: confrontalo con l'originale.",
    );
    warn(
        !mrz.checks.birth_date,
        "La data di nascita non supera il controllo della MRZ: verificala.",
    );
    warn(
        !mrz.checks.expiry,
        "La data di scadenza non supera il controllo della MRZ: verificala.",
    );
    warn(
        mrz.checks.document_number
            && mrz.checks.birth_date
            && mrz.checks.expiry
            && !mrz.checks.composite,
        "Il controllo complessivo della MRZ non torna: verifica i dati letti.",
    );
    warn(
        mrz.surname.is_empty(),
        "Cognome e nome non letti dalla MRZ: inseriscili a mano.",
    );
    // Può essere una persona senza nome, ma di solito l'OCR ha perso un `<` del separatore.
    warn(
        !mrz.surname.is_empty() && mrz.given_names.is_empty(),
        "Nome non distinto dal cognome nella MRZ: controlla entrambi.",
    );
    warn(
        mrz.names_truncated,
        "Cognome o nome potrebbero essere troncati nella MRZ: confrontali con il documento.",
    );
}

fn apply_fiscal_code(doc: &mut ScannedDocument, cf: &FiscalCode) {
    let strength = if cf.repaired {
        Confidence::Likely
    } else {
        Confidence::Verified
    };
    let source = Source::FiscalCode;
    let trusted_birth = doc
        .birth_date
        .value
        .filter(|_| doc.birth_date.confidence > Confidence::Guess);
    let birth_mismatch = trusted_birth.is_some_and(|d| !cf.matches_birth_date(d));
    let surname_mismatch = doc
        .surname
        .value
        .as_deref()
        .is_some_and(|s| !cf.matches_surname(s));
    if birth_mismatch && surname_mismatch {
        doc.warnings.push(format!(
            "Il codice fiscale {} sembra di un'altra persona ed è stato ignorato.",
            cf.code
        ));
        return;
    }

    doc.fiscal_code = Field::new(cf.code.clone(), strength, source);
    doc.birth_place_belfiore = Field::new(cf.belfiore.clone(), strength, source);
    if birth_mismatch {
        doc.warnings.push(
            "La data di nascita della MRZ non coincide con il codice fiscale: verificala."
                .to_string(),
        );
        // Il valore della MRZ resta, ma va ricontrollato.
        doc.birth_date.confidence = Confidence::Likely;
        doc.birth_place_belfiore.confidence = Confidence::Likely;
    } else if trusted_birth.is_none() {
        // Il codice fiscale non dice il secolo: mai "verificata".
        doc.birth_date = Field::new(cf.birth_date, Confidence::Likely, source);
    }

    match doc.sex.value {
        Some(sex) if sex == cf.sex => doc.sex.confidence = Confidence::Verified,
        Some(_) => {
            // Il sesso nella MRZ non ha check digit, quello nel codice fiscale sì.
            doc.sex = Field::new(cf.sex, Confidence::Likely, source);
            doc.warnings.push(
                "Il sesso della MRZ non coincide con il codice fiscale: verificalo.".to_string(),
            );
        }
        None => doc.sex = Field::new(cf.sex, strength, source),
    }
    if surname_mismatch {
        doc.warnings.push(
            "Il cognome non corrisponde al codice fiscale: verifica come è scritto.".to_string(),
        );
    }
    if doc
        .given_names
        .value
        .as_deref()
        .is_some_and(|n| !cf.matches_given_names(n))
    {
        doc.warnings.push(
            "Il nome non corrisponde al codice fiscale: verifica come è scritto.".to_string(),
        );
    }
}

fn apply_labels(doc: &mut ScannedDocument, text: &str, today: Date) {
    let found = labels::read(text, today);
    let (guess, ocr) = (Confidence::Guess, Source::Ocr);
    if doc.kind.is_none() {
        doc.kind = found.kind;
    }
    doc.surname.fill(found.surname, guess, ocr);
    doc.given_names.fill(found.given_names, guess, ocr);
    doc.sex.fill(found.sex, guess, ocr);
    if let (Some(known), Some(printed)) = (doc.birth_date.value, found.birth_date) {
        check_printed_birth_date(doc, known, printed);
    }
    doc.birth_date.fill(found.birth_date, guess, ocr);
    doc.nationality_iso3.fill(found.nationality, guess, ocr);
    doc.document_number.fill(found.document_number, guess, ocr);
    doc.expiry.fill(found.expiry, guess, ocr);
    doc.birth_place_text.fill(found.birth_place, guess, ocr);
    doc.issue_place_text.fill(found.issue_place, guess, ocr);
}

/// Né la MRZ né il codice fiscale contengono il secolo: la data stampata può smentirlo.
fn check_printed_birth_date(doc: &mut ScannedDocument, known: Date, printed: Date) {
    let same_but_century = known.year() % 100 == printed.year() % 100
        && (known.month(), known.day()) == (printed.month(), printed.day());
    let from_fiscal_code = doc.birth_date.source == Source::FiscalCode;
    if known == printed || !(same_but_century || from_fiscal_code) {
        return;
    }
    if same_but_century && from_fiscal_code {
        doc.birth_date.value = Some(printed);
        return;
    }
    doc.warnings.push(format!(
        "La data di nascita stampata sembra {}: verifica quella proposta.",
        italian_date(printed)
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SexGuess;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);
    const MRZ: &str = "C<ITACA00000AA4<<<<<<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<<<<<<<<<<<<";
    /// Completa i primi 15 caratteri con il carattere di controllo valido.
    fn cf(prefix: &str) -> String {
        ('A'..='Z')
            .map(|c| format!("{prefix}{c}"))
            .find(|c| fiscal_code::parse_at(c, TODAY).is_ok())
            .unwrap()
    }

    fn has_warning(doc: &ScannedDocument, part: &str) -> bool {
        doc.warnings.iter().any(|w| w.contains(part))
    }

    #[test]
    fn cie_back_with_matching_fiscal_code() {
        let code = cf("RSSBNC64T70H501");
        let doc = extract_from_text(&format!("CODICE FISCALE\n{code}\n{MRZ}"), TODAY);
        assert_eq!(doc.kind, Some(DocKind::ItalianEId));
        assert_eq!(
            doc.surname,
            Field::new("ROSSI".into(), Confidence::Likely, Source::Mrz)
        );
        assert_eq!(
            doc.document_number,
            Field::new("CA00000AA".into(), Confidence::Verified, Source::Mrz)
        );
        assert_eq!(
            doc.birth_date,
            Field::new(date(1964, 12, 30), Confidence::Verified, Source::Mrz)
        );
        assert_eq!(
            doc.sex,
            Field::new(SexGuess::Female, Confidence::Verified, Source::Mrz)
        );
        assert_eq!(
            doc.birth_place_belfiore,
            Field::new("H501".into(), Confidence::Verified, Source::FiscalCode)
        );
        assert_eq!(doc.fiscal_code.value, Some(code));
        assert_eq!(
            doc.warnings,
            vec!["Il documento risulta scaduto il 30/12/2022."]
        );
    }

    #[test]
    fn mismatching_birth_date_keeps_mrz_value_and_warns() {
        let doc = extract_from_text(&format!("{}\n{MRZ}", cf("RSSBNC64T69H501")), TODAY);
        assert_eq!(doc.birth_date.value, Some(date(1964, 12, 30)));
        assert_eq!(doc.birth_date.source, Source::Mrz);
        assert_eq!(doc.birth_date.confidence, Confidence::Likely);
        assert!(has_warning(&doc, "non coincide con il codice fiscale"));
    }

    #[test]
    fn mismatching_sex_and_name_warn() {
        let doc = extract_from_text(&format!("{}\n{MRZ}", cf("RSSMRA64T30H501")), TODAY);
        assert_eq!(
            doc.sex,
            Field::new(SexGuess::Male, Confidence::Likely, Source::FiscalCode)
        );
        assert!(has_warning(&doc, "sesso") && has_warning(&doc, "Il nome"));
        assert!(!has_warning(&doc, "Il cognome"));
    }

    #[test]
    fn unrelated_fiscal_code_is_ignored() {
        let doc = extract_from_text(&format!("{}\n{MRZ}", cf("VRDLGU50A01F205")), TODAY);
        assert!(doc.fiscal_code.is_empty() && doc.birth_place_belfiore.is_empty());
        assert!(has_warning(&doc, "altra persona"));
        assert_eq!(doc.sex.value, Some(SexGuess::Female));
    }

    #[test]
    fn fiscal_code_replaces_unverified_birth_date() {
        let broken = MRZ.replace("6412308", "6412208");
        let doc = extract_from_text(&format!("{}\n{broken}", cf("RSSBNC64T70H501")), TODAY);
        assert_eq!(
            doc.birth_date,
            Field::new(date(1964, 12, 30), Confidence::Likely, Source::FiscalCode)
        );
        assert_eq!(doc.document_number.confidence, Confidence::Likely);
        assert!(has_warning(&doc, "data di nascita non supera"));
    }

    #[test]
    fn labels_fill_only_what_is_missing() {
        let text = format!(
            "COGNOME\nVERDI\nLUOGO DI NASCITA\nROMA (RM)\nCOMUNE DI\nTIVOLI\nSCADENZA 01.01.2030\n{MRZ}"
        );
        let doc = extract_from_text(&text, TODAY);
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
        assert_eq!(doc.expiry.value, Some(date(2022, 12, 30)));
        assert_eq!(
            doc.birth_place_text,
            Field::new("ROMA (RM)".into(), Confidence::Guess, Source::Ocr)
        );
        assert_eq!(doc.issue_place_text.value.as_deref(), Some("TIVOLI"));
    }

    #[test]
    fn foreign_passport_and_missing_mrz() {
        let doc = extract_from_text(
            "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<\nL898902C36UTO7408122F1204159ZE184226B<<<<<10",
            TODAY,
        );
        assert_eq!(doc.kind, Some(DocKind::Passport));
        assert_eq!(doc.issuing_state_iso3.value.as_deref(), Some("UTO"));
        assert_eq!(doc.given_names.value.as_deref(), Some("ANNA MARIA"));

        let doc = extract_from_text("", TODAY);
        assert_eq!(doc.kind, None);
        assert_eq!(doc.filled(), 0);
        assert_eq!(doc.warnings, vec![NO_MRZ]);
    }

    #[test]
    fn inferred_document_number_is_never_verified() {
        let doc = extract_from_text(
            "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<\nL8989O2C36UTO7408122F1204159ZE184226B<<<<<10",
            TODAY,
        );
        assert_eq!(doc.document_number.value.as_deref(), Some("L898902C3"));
        assert_eq!(doc.document_number.confidence, Confidence::Likely);
        assert!(has_warning(&doc, "corretto automaticamente"));
        assert_eq!(doc.birth_date.confidence, Confidence::Verified);
    }

    #[test]
    fn printed_birth_date_settles_the_century() {
        let code = cf("RSSBNC20T70H501");
        let doc = extract_from_text(&format!("DATA DI NASCITA\n30/12/1920\n{code}"), TODAY);
        assert_eq!(
            doc.birth_date,
            Field::new(date(1920, 12, 30), Confidence::Likely, Source::FiscalCode)
        );
        let doc = extract_from_text(&format!("DATA DI NASCITA\n29/12/2020\n{code}"), TODAY);
        assert_eq!(doc.birth_date.value, Some(date(2020, 12, 30)));
        assert!(has_warning(&doc, "29/12/2020"));
        // La MRZ verificata non viene sovrascritta.
        let doc = extract_from_text(&format!("DATA DI NASCITA\n30/12/1864\n{MRZ}"), TODAY);
        assert_eq!(doc.birth_date.value, Some(date(1964, 12, 30)));
        assert!(has_warning(&doc, "30/12/1864"));
    }

    #[test]
    fn lost_name_separator_warns() {
        let doc = extract_from_text(&MRZ.replace("ROSSI<<", "ROSSI<"), TODAY);
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI BIANCA"));
        assert!(doc.given_names.is_empty());
        assert!(has_warning(&doc, "Nome non distinto"));
    }

    #[test]
    fn arbitrary_text_never_panics() {
        let alphabet: Vec<char> = "<<<<<<0123456789OIZSBACPIT\n\n ./-(«‹àßŉ1234BCDF"
            .chars()
            .collect();
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let base: Vec<char> = format!(
            "{MRZ}\nPATENTE DI GUIDA\n1. ROSSI\n3. 01/01/80 ROMA\n4b. 01/01/30\nSCADENZA 1.1.2030\nSESSO F\n{}",
            cf("RSSBNC64T70H501")
        )
        .chars()
        .collect();
        for _ in 0..400 {
            let mut text = base.clone();
            for _ in 0..next(40) {
                let at = next(text.len());
                match next(3) {
                    0 => text[at] = alphabet[next(alphabet.len())],
                    1 => text.insert(at, alphabet[next(alphabet.len())]),
                    _ => {
                        text.remove(at);
                    }
                }
            }
            extract_from_text(&text.iter().collect::<String>(), TODAY);
        }
    }

    #[test]
    fn serializes_in_camel_case() {
        let json = serde_json::to_value(extract_from_text(MRZ, TODAY)).unwrap();
        assert_eq!(json["kind"], "italianEId");
        assert_eq!(json["birthDate"]["value"], "1964-12-30");
        assert_eq!(json["birthDate"]["confidence"], "verified");
        assert_eq!(json["sex"]["value"], "female");
    }
}
