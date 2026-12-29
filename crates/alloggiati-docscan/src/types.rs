use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Tipo di documento riconosciuto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DocKind {
    /// Carta d'identità elettronica italiana.
    ItalianEId,
    Passport,
    IdCard,
    DrivingLicence,
    /// C'è un documento, ma il tipo non è determinabile.
    Unknown,
}

/// Sesso letto dal documento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SexGuess {
    Male,
    Female,
}

/// Affidabilità di un valore. L'ordine è crescente: `Guess < Likely < Verified`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    /// Euristica o modello generativo: da controllare.
    #[default]
    Guess,
    /// Fonte strutturata ma senza un controllo aritmetico completo.
    Likely,
    /// Confermato da un carattere di controllo o da due fonti indipendenti.
    Verified,
}

/// Provenienza di un valore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Mrz,
    FiscalCode,
    #[default]
    Ocr,
    Vlm,
}

/// Valore estratto con affidabilità e provenienza (significative solo se `value` è `Some`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field<T> {
    pub value: Option<T>,
    pub confidence: Confidence,
    pub source: Source,
}

impl<T> Default for Field<T> {
    fn default() -> Self {
        Self {
            value: None,
            confidence: Confidence::default(),
            source: Source::default(),
        }
    }
}

impl<T> Field<T> {
    pub fn new(value: T, confidence: Confidence, source: Source) -> Self {
        Self {
            value: Some(value),
            confidence,
            source,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_none()
    }

    /// Assegna il valore solo se il campo è vuoto.
    pub(crate) fn fill(&mut self, value: Option<T>, confidence: Confidence, source: Source) {
        if self.value.is_none()
            && let Some(value) = value
        {
            *self = Self::new(value, confidence, source);
        }
    }
}

/// Dati grezzi estratti da un documento; la mappatura sui codici ufficiali spetta al chiamante.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedDocument {
    pub kind: Option<DocKind>,
    pub surname: Field<String>,
    pub given_names: Field<String>,
    pub sex: Field<SexGuess>,
    pub birth_date: Field<Date>,
    /// Codice della MRZ senza riempitivi (la Germania è `D`).
    pub nationality_iso3: Field<String>,
    /// Codice della MRZ senza riempitivi (la Germania è `D`).
    pub issuing_state_iso3: Field<String>,
    pub document_number: Field<String>,
    pub expiry: Field<Date>,
    pub fiscal_code: Field<String>,
    /// Codice catastale dal codice fiscale (`H501`, `Z404`).
    pub birth_place_belfiore: Field<String>,
    pub birth_place_text: Field<String>,
    pub issue_place_text: Field<String>,
    /// Avvisi per l'utente, in italiano.
    pub warnings: Vec<String>,
}

impl ScannedDocument {
    /// Numero di campi valorizzati.
    pub(crate) fn filled(&self) -> usize {
        [
            self.surname.is_empty(),
            self.given_names.is_empty(),
            self.sex.is_empty(),
            self.birth_date.is_empty(),
            self.nationality_iso3.is_empty(),
            self.issuing_state_iso3.is_empty(),
            self.document_number.is_empty(),
            self.expiry.is_empty(),
            self.fiscal_code.is_empty(),
            self.birth_place_belfiore.is_empty(),
            self.birth_place_text.is_empty(),
            self.issue_place_text.is_empty(),
        ]
        .iter()
        .filter(|empty| !**empty)
        .count()
    }
}
