//! Regole di validazione della schedina e del gruppo.

use jiff::civil::Date;
use serde::Serialize;

use crate::guest::{Guest, GuestField, GuestType, PlaceCode};
use crate::record::{RecordError, clean_doc_number, clean_text};
use crate::tables::{PlaceKind, Tables};

/// Età oltre la quale la data di nascita è di certo un errore di battitura
/// (es. anno `0080`). È un controllo di plausibilità, non una regola ufficiale.
const MAX_AGE_YEARS: i16 = 130;

/// Problema in una singola schedina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ValidationError {
    #[error("la data di arrivo deve essere oggi o ieri")]
    ArrivalOutOfRange,
    #[error("i giorni di permanenza devono essere tra 1 e 30")]
    NightsOutOfRange,
    #[error("{field}: campo obbligatorio")]
    Missing { field: GuestField },
    #[error("{field}: da lasciare vuoto per chi è nato all'estero")]
    OnlyIfBornInItaly { field: GuestField },
    #[error(
        "{field}: contiene caratteri non latini, usare la grafia della zona a lettura ottica del documento"
    )]
    UnsupportedCharacters { field: GuestField },
    #[error("{field}: massimo {max} caratteri")]
    TooLong { field: GuestField, max: usize },
    #[error("la data di nascita è nel futuro")]
    BirthInFuture,
    #[error("la data di nascita non è plausibile: controllare l'anno")]
    BirthTooOld,
    #[error("{field}: codice non presente nelle tabelle ufficiali")]
    UnknownCode { field: GuestField },
    #[error("la provincia di nascita non corrisponde al comune")]
    ProvinceMismatch,
    #[error("il documento è obbligatorio per ospite singolo, capo famiglia e capo gruppo")]
    DocumentRequired,
    #[error("il documento non va indicato per familiari e membri di gruppo")]
    DocumentNotAllowed,
    #[error("per un documento rilasciato in Italia indicare il comune di rilascio, non lo stato")]
    IssueComuneRequired,
}

impl ValidationError {
    /// Campo da evidenziare nell'interfaccia.
    pub fn field(&self) -> GuestField {
        match self {
            Self::ArrivalOutOfRange => GuestField::Arrival,
            Self::NightsOutOfRange => GuestField::Nights,
            Self::Missing { field }
            | Self::OnlyIfBornInItaly { field }
            | Self::UnsupportedCharacters { field }
            | Self::TooLong { field, .. }
            | Self::UnknownCode { field } => *field,
            Self::BirthInFuture | Self::BirthTooOld => GuestField::BirthDate,
            Self::ProvinceMismatch => GuestField::BirthProvince,
            Self::DocumentRequired | Self::DocumentNotAllowed => GuestField::DocumentType,
            Self::IssueComuneRequired => GuestField::DocumentIssuePlace,
        }
    }
}

/// Problema nell'elenco di ospiti; `index` parte da 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GroupError {
    #[error("nessun ospite inserito")]
    Empty,
    #[error("ospite {}: {error}", index + 1)]
    Guest {
        index: usize,
        error: ValidationError,
    },
    #[error("ospite {}: {} senza il proprio capo nelle righe precedenti", index + 1, guest_type.label())]
    MemberWithoutHead { index: usize, guest_type: GuestType },
    #[error("ospite {}: {} senza alcun componente", index + 1, guest_type.label())]
    HeadWithoutMembers { index: usize, guest_type: GuestType },
    #[error("ospite {}: la data di arrivo è diversa da quella del capo", index + 1)]
    ArrivalMismatch { index: usize },
    #[error("ospite {}: i giorni di permanenza sono diversi da quelli del capo", index + 1)]
    NightsMismatch { index: usize },
}

fn text_error(error: RecordError, field: GuestField) -> ValidationError {
    match error {
        RecordError::UnsupportedCharacters(field) => {
            ValidationError::UnsupportedCharacters { field }
        }
        RecordError::TooLong { field, max } => ValidationError::TooLong { field, max },
        _ => ValidationError::Missing { field },
    }
}

impl Guest {
    /// Verifica la schedina con le tabelle incorporate. `today` va calcolato
    /// nel fuso `Europe/Rome`. Riporta tutti i problemi trovati.
    pub fn validate(&self, today: Date) -> Result<(), Vec<ValidationError>> {
        let tables = Tables::embedded();
        let mut errors = Vec::new();
        let is_kind = |code: &PlaceCode, kind: PlaceKind| {
            tables.place(code.as_str()).is_some_and(|p| p.kind == kind)
        };

        if self.arrival != today && today.yesterday().ok() != Some(self.arrival) {
            errors.push(ValidationError::ArrivalOutOfRange);
        }
        if !(1..=30).contains(&self.nights) {
            errors.push(ValidationError::NightsOutOfRange);
        }
        for (value, field) in [
            (&self.surname, GuestField::Surname),
            (&self.name, GuestField::Name),
        ] {
            if let Err(e) = clean_text(value, field) {
                errors.push(text_error(e, field));
            }
        }
        if self.birth_date > today {
            errors.push(ValidationError::BirthInFuture);
        } else if today.year() - self.birth_date.year() > MAX_AGE_YEARS {
            errors.push(ValidationError::BirthTooOld);
        }

        for (code, field) in [
            (&self.birth_state, GuestField::BirthState),
            (&self.citizenship, GuestField::Citizenship),
        ] {
            if !is_kind(code, PlaceKind::State) {
                errors.push(ValidationError::UnknownCode { field });
            }
        }
        self.validate_birth_comune(tables, &mut errors);

        match (&self.document, self.guest_type.requires_document()) {
            (None, true) => errors.push(ValidationError::DocumentRequired),
            (Some(_), false) => errors.push(ValidationError::DocumentNotAllowed),
            (None, false) => {}
            (Some(doc), true) => {
                let doc_type = doc.doc_type.trim();
                if !tables
                    .document_types()
                    .iter()
                    .any(|d| d.code.eq_ignore_ascii_case(doc_type))
                {
                    errors.push(ValidationError::UnknownCode {
                        field: GuestField::DocumentType,
                    });
                }
                if let Err(e) = clean_doc_number(&doc.number) {
                    errors.push(text_error(e, GuestField::DocumentNumber));
                }
                if doc.issue_place.is_italy() {
                    errors.push(ValidationError::IssueComuneRequired);
                } else if tables.place(doc.issue_place.as_str()).is_none() {
                    errors.push(ValidationError::UnknownCode {
                        field: GuestField::DocumentIssuePlace,
                    });
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn validate_birth_comune(&self, tables: &Tables, errors: &mut Vec<ValidationError>) {
        if !self.birth_state.is_italy() {
            if self.birth_comune.is_some() {
                errors.push(ValidationError::OnlyIfBornInItaly {
                    field: GuestField::BirthComune,
                });
            }
            if self.birth_province.is_some() {
                errors.push(ValidationError::OnlyIfBornInItaly {
                    field: GuestField::BirthProvince,
                });
            }
            return;
        }
        let province = self
            .birth_province
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if province.is_none() {
            errors.push(ValidationError::Missing {
                field: GuestField::BirthProvince,
            });
        }
        let Some(code) = &self.birth_comune else {
            errors.push(ValidationError::Missing {
                field: GuestField::BirthComune,
            });
            return;
        };
        match tables
            .place(code.as_str())
            .filter(|p| p.kind == PlaceKind::Comune)
        {
            None => errors.push(ValidationError::UnknownCode {
                field: GuestField::BirthComune,
            }),
            Some(place) => {
                if province.is_some_and(|p| !p.eq_ignore_ascii_case(&place.province)) {
                    errors.push(ValidationError::ProvinceMismatch);
                }
            }
        }
    }
}

/// Verifica un elenco di schedine: ogni ospite, poi la composizione. L'elenco
/// può contenere più nuclei di seguito (es. un singolo e due famiglie).
pub fn validate_group(guests: &[Guest], today: Date) -> Result<(), Vec<GroupError>> {
    if guests.is_empty() {
        return Err(vec![GroupError::Empty]);
    }
    let mut errors = Vec::new();
    let mut head: Option<&Guest> = None;
    for (index, guest) in guests.iter().enumerate() {
        if let Err(list) = guest.validate(today) {
            errors.extend(
                list.into_iter()
                    .map(|error| GroupError::Guest { index, error }),
            );
        }
        let guest_type = guest.guest_type;
        if guest_type.requires_document() {
            // Ospite singolo o capo: chiude il nucleo precedente.
            head = guest_type.member_type().map(|_| guest);
            if let Some(member) = guest_type.member_type()
                && guests.get(index + 1).map(|g| g.guest_type) != Some(member)
            {
                errors.push(GroupError::HeadWithoutMembers { index, guest_type });
            }
            continue;
        }
        match head.filter(|h| h.guest_type.member_type() == Some(guest_type)) {
            None => errors.push(GroupError::MemberWithoutHead { index, guest_type }),
            Some(h) => {
                if h.arrival != guest.arrival {
                    errors.push(GroupError::ArrivalMismatch { index });
                }
                if h.nights != guest.nights {
                    errors.push(GroupError::NightsMismatch { index });
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guest::Document;
    use crate::record::tests::{code, foreign_member, italian};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);

    fn errors(edit: impl FnOnce(&mut Guest)) -> Vec<ValidationError> {
        let mut g = italian();
        edit(&mut g);
        g.validate(TODAY).err().unwrap_or_default()
    }

    fn typed(mut g: Guest, guest_type: GuestType) -> Guest {
        g.guest_type = guest_type;
        g
    }

    #[test]
    fn valid_guests() {
        assert_eq!(errors(|_| {}), vec![]);
        assert_eq!(foreign_member().validate(TODAY), Ok(()));
        assert_eq!(errors(|g| g.birth_date = TODAY), vec![]);
        assert_eq!(errors(|g| g.birth_province = Some("rm".into())), vec![]);
    }

    #[test]
    fn arrival_only_today_or_yesterday() {
        assert_eq!(errors(|g| g.arrival = date(2026, 12, 28)), vec![]);
        for day in [date(2026, 12, 27), date(2026, 12, 30)] {
            assert_eq!(
                errors(|g| g.arrival = day),
                vec![ValidationError::ArrivalOutOfRange]
            );
        }
        let mut g = italian();
        g.arrival = date(2026, 12, 31);
        assert_eq!(g.validate(date(2027, 1, 1)), Ok(()));
    }

    #[test]
    fn single_field_errors() {
        use GuestField as F;
        use ValidationError as E;
        assert_eq!(errors(|g| g.nights = 0), vec![E::NightsOutOfRange]);
        assert_eq!(errors(|g| g.nights = 31), vec![E::NightsOutOfRange]);
        assert_eq!(
            errors(|g| g.birth_date = date(2026, 12, 30)),
            vec![E::BirthInFuture]
        );
        assert_eq!(
            errors(|g| g.name.clear()),
            vec![E::Missing { field: F::Name }]
        );
        assert_eq!(
            errors(|g| g.surname = "Иванов".into()),
            vec![E::UnsupportedCharacters { field: F::Surname }]
        );
        assert_eq!(
            errors(|g| g.birth_province = Some("MI".into())),
            vec![E::ProvinceMismatch]
        );
        assert_eq!(
            errors(|g| g.birth_comune = Some(code("499999999"))),
            vec![E::UnknownCode {
                field: F::BirthComune
            }]
        );
        // Un comune non è una cittadinanza, uno stato non è un comune.
        assert_eq!(
            errors(|g| g.citizenship = code("412058091")),
            vec![E::UnknownCode {
                field: F::Citizenship
            }]
        );
        assert_eq!(
            errors(|g| g.birth_comune = Some(code("100000216"))),
            vec![E::UnknownCode {
                field: F::BirthComune
            }]
        );
    }

    #[test]
    fn implausible_birth_year() {
        for year in [-5, 0, 80, 198, 1895] {
            assert_eq!(
                errors(|g| g.birth_date = date(year, 1, 1)),
                vec![ValidationError::BirthTooOld],
                "{year}"
            );
        }
        assert_eq!(errors(|g| g.birth_date = date(1896, 1, 1)), vec![]);
    }

    /// Ciò che passa la validazione deve sempre produrre una riga corretta.
    #[test]
    fn every_official_place_yields_a_valid_round_trip() {
        let tables = Tables::embedded();
        let mut checked = 0;
        for place in tables.all_places() {
            let mut g = italian();
            (g.surname, g.name) = ("ROSSI".into(), "NICOLO'".into());
            if let Some(doc) = g.document.as_mut()
                && !place.code.is_italy()
            {
                doc.issue_place = place.code.clone();
            }
            if place.kind == PlaceKind::Comune {
                g.birth_comune = Some(place.code.clone());
                g.birth_province = Some(place.province.clone());
            } else {
                g.citizenship = place.code.clone();
                if !place.code.is_italy() {
                    g.birth_state = place.code.clone();
                    (g.birth_comune, g.birth_province) = (None, None);
                }
            }
            assert_eq!(g.validate(TODAY), Ok(()), "{place:?}");
            let line = g.to_record().unwrap();
            assert_eq!(line.len(), 168);
            assert_eq!(crate::parse_record(&line), Ok(g), "{place:?}");
            checked += 1;
        }
        assert_eq!(checked, 11294 + 236);
    }

    #[test]
    fn every_document_type_is_accepted() {
        for doc_type in Tables::embedded().document_types() {
            let mut g = italian();
            g.document.as_mut().unwrap().doc_type = doc_type.code.clone();
            assert_eq!(g.validate(TODAY), Ok(()), "{doc_type:?}");
            assert_eq!(g.to_record().unwrap()[134..139], doc_type.code);
        }
    }

    #[test]
    fn birthplace_consistency() {
        use GuestField as F;
        use ValidationError as E;
        assert_eq!(
            errors(|g| (g.birth_comune, g.birth_province) = (None, None)),
            vec![
                E::Missing {
                    field: F::BirthProvince
                },
                E::Missing {
                    field: F::BirthComune
                }
            ]
        );
        assert_eq!(
            errors(|g| g.birth_state = code("100000215")),
            vec![
                E::OnlyIfBornInItaly {
                    field: F::BirthComune
                },
                E::OnlyIfBornInItaly {
                    field: F::BirthProvince
                }
            ]
        );
    }

    #[test]
    fn document_rules() {
        use GuestField as F;
        use ValidationError as E;
        let doc = |edit: fn(&mut Document)| errors(|g| edit(g.document.as_mut().unwrap()));
        assert_eq!(errors(|g| g.document = None), vec![E::DocumentRequired]);
        assert_eq!(
            errors(|g| g.guest_type = GuestType::GroupMember),
            vec![E::DocumentNotAllowed]
        );
        assert_eq!(
            doc(|d| d.doc_type = "PRESN".into()),
            vec![E::UnknownCode {
                field: F::DocumentType
            }]
        );
        assert_eq!(
            doc(|d| d.number = " ".into()),
            vec![E::Missing {
                field: F::DocumentNumber
            }]
        );
        assert_eq!(
            doc(|d| d.number = "1".repeat(21)),
            vec![E::TooLong {
                field: F::DocumentNumber,
                max: 20
            }]
        );
        assert_eq!(
            doc(|d| d.issue_place = PlaceCode::italy()),
            vec![E::IssueComuneRequired]
        );
        assert_eq!(doc(|d| d.issue_place = code("100000216")), vec![]);
    }

    #[test]
    fn all_errors_are_reported_together() {
        let list = errors(|g| {
            g.nights = 0;
            g.name.clear();
            g.document = None;
        });
        assert_eq!(list.len(), 3);
        assert_eq!(list[2].field(), GuestField::DocumentType);
    }

    #[test]
    fn valid_groups() {
        let head = typed(italian(), GuestType::FamilyHead);
        let group_head = typed(italian(), GuestType::GroupHead);
        let member = typed(foreign_member(), GuestType::GroupMember);
        let list = [
            italian(),
            head,
            foreign_member(),
            foreign_member(),
            group_head,
            member,
            italian(),
        ];
        assert_eq!(validate_group(&list, TODAY), Ok(()));
        assert_eq!(validate_group(&[italian()], TODAY), Ok(()));
    }

    #[test]
    fn group_structure_errors() {
        let head = typed(italian(), GuestType::FamilyHead);
        let family = GuestType::FamilyMember;
        assert_eq!(validate_group(&[], TODAY), Err(vec![GroupError::Empty]));
        assert_eq!(
            validate_group(&[foreign_member()], TODAY),
            Err(vec![GroupError::MemberWithoutHead {
                index: 0,
                guest_type: family
            }])
        );
        // Un singolo interrompe il nucleo.
        assert_eq!(
            validate_group(
                &[head.clone(), foreign_member(), italian(), foreign_member()],
                TODAY
            ),
            Err(vec![GroupError::MemberWithoutHead {
                index: 3,
                guest_type: family
            }])
        );
        assert_eq!(
            validate_group(&[head.clone(), italian()], TODAY),
            Err(vec![GroupError::HeadWithoutMembers {
                index: 0,
                guest_type: GuestType::FamilyHead
            }])
        );
        // Membro di gruppo (20) dopo un capo famiglia (17).
        let wrong = typed(foreign_member(), GuestType::GroupMember);
        assert_eq!(
            validate_group(&[head, wrong], TODAY),
            Err(vec![
                GroupError::HeadWithoutMembers {
                    index: 0,
                    guest_type: GuestType::FamilyHead
                },
                GroupError::MemberWithoutHead {
                    index: 1,
                    guest_type: GuestType::GroupMember
                },
            ])
        );
    }

    #[test]
    fn members_share_arrival_and_nights_with_head() {
        let head = typed(italian(), GuestType::FamilyHead);
        let mut member = foreign_member();
        member.arrival = date(2026, 12, 28);
        member.nights = 4;
        let errors = validate_group(&[head, member], TODAY).unwrap_err();
        assert_eq!(
            errors,
            vec![
                GroupError::ArrivalMismatch { index: 1 },
                GroupError::NightsMismatch { index: 1 }
            ]
        );
        assert!(errors[0].to_string().starts_with("ospite 2:"));
    }

    #[test]
    fn group_reports_guest_errors_as_json() {
        let mut bad = italian();
        bad.name.clear();
        let errors = validate_group(&[italian(), bad], TODAY).unwrap_err();
        let json = serde_json::to_value(&errors).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"kind": "guest", "index": 1, "error": {"kind": "missing", "field": "name"}}
            ])
        );
    }
}
