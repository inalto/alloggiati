//! Tipi della schedina.

use std::fmt;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::ITALY;

/// Tipo di alloggiato (tabella ufficiale `TIPO_ALLOGGIATO`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum GuestType {
    /// Ospite singolo.
    Single = 16,
    /// Capo famiglia.
    FamilyHead = 17,
    /// Capo gruppo.
    GroupHead = 18,
    /// Familiare.
    FamilyMember = 19,
    /// Membro di un gruppo.
    GroupMember = 20,
}

impl GuestType {
    /// Codice numerico ufficiale (16-20).
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Tipo corrispondente al codice ufficiale.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            16 => Some(Self::Single),
            17 => Some(Self::FamilyHead),
            18 => Some(Self::GroupHead),
            19 => Some(Self::FamilyMember),
            20 => Some(Self::GroupMember),
            _ => None,
        }
    }

    /// Descrizione in italiano.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Single => "ospite singolo",
            Self::FamilyHead => "capo famiglia",
            Self::GroupHead => "capo gruppo",
            Self::FamilyMember => "familiare",
            Self::GroupMember => "membro gruppo",
        }
    }

    /// Il documento va indicato solo per ospite singolo e capi.
    pub const fn requires_document(self) -> bool {
        matches!(self, Self::Single | Self::FamilyHead | Self::GroupHead)
    }

    /// Tipo dei componenti che possono seguire questo capo.
    pub const fn member_type(self) -> Option<Self> {
        match self {
            Self::FamilyHead => Some(Self::FamilyMember),
            Self::GroupHead => Some(Self::GroupMember),
            _ => None,
        }
    }
}

/// Sesso (1 = M, 2 = F).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum Sex {
    Male = 1,
    Female = 2,
}

impl Sex {
    /// Codice numerico ufficiale.
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// Codice di luogo non composto da 9 cifre.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("codice luogo non valido: servono esattamente 9 cifre")]
pub struct InvalidPlaceCode;

/// Codice a 9 cifre di un comune o di uno stato.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlaceCode(String);

impl PlaceCode {
    /// Costruisce il codice verificando che sia di 9 cifre ASCII.
    pub fn new(code: impl Into<String>) -> Result<Self, InvalidPlaceCode> {
        let code = code.into();
        if code.len() == 9 && code.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Self(code))
        } else {
            Err(InvalidPlaceCode)
        }
    }

    /// Il codice dell'Italia.
    pub fn italy() -> Self {
        Self(ITALY.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_italy(&self) -> bool {
        self.0 == ITALY
    }
}

impl TryFrom<String> for PlaceCode {
    type Error = InvalidPlaceCode;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl std::str::FromStr for PlaceCode {
    type Err = InvalidPlaceCode;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl From<PlaceCode> for String {
    fn from(value: PlaceCode) -> Self {
        value.0
    }
}

impl AsRef<str> for PlaceCode {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlaceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Documento d'identità dell'ospite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Codice di 5 caratteri della tabella documenti (es. `IDELE`).
    pub doc_type: String,
    /// Numero, al massimo 20 caratteri.
    pub number: String,
    /// Comune se rilasciato in Italia, altrimenti stato.
    pub issue_place: PlaceCode,
}

/// Dati di un ospite, corrispondenti a una riga del tracciato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guest {
    pub guest_type: GuestType,
    pub arrival: Date,
    /// Notti di permanenza, 1..=30.
    pub nights: u8,
    pub surname: String,
    pub name: String,
    pub sex: Sex,
    pub birth_date: Date,
    /// Presente solo se nato in Italia.
    pub birth_comune: Option<PlaceCode>,
    /// Sigla di 2 lettere, presente solo se nato in Italia.
    pub birth_province: Option<String>,
    pub birth_state: PlaceCode,
    pub citizenship: PlaceCode,
    /// Obbligatorio per 16/17/18, assente per 19/20.
    pub document: Option<Document>,
}

/// Campo della schedina a cui si riferisce un errore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GuestField {
    GuestType,
    Arrival,
    Nights,
    Surname,
    Name,
    Sex,
    BirthDate,
    BirthComune,
    BirthProvince,
    BirthState,
    Citizenship,
    DocumentType,
    DocumentNumber,
    DocumentIssuePlace,
}

impl fmt::Display for GuestField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::GuestType => "tipo alloggiato",
            Self::Arrival => "data di arrivo",
            Self::Nights => "giorni di permanenza",
            Self::Surname => "cognome",
            Self::Name => "nome",
            Self::Sex => "sesso",
            Self::BirthDate => "data di nascita",
            Self::BirthComune => "comune di nascita",
            Self::BirthProvince => "provincia di nascita",
            Self::BirthState => "stato di nascita",
            Self::Citizenship => "cittadinanza",
            Self::DocumentType => "tipo documento",
            Self::DocumentNumber => "numero documento",
            Self::DocumentIssuePlace => "luogo di rilascio del documento",
        })
    }
}
