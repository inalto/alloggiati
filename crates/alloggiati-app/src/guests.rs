//! Bozze: ospiti anche incompleti, e il loro controllo.

use std::fmt;

use alloggiati_domain::{
    Document, GroupError, Guest, GuestField, GuestType, PlaceCode, Sex, Tables, ValidationError,
    validate_group,
};
use alloggiati_store::{Arrival, ArrivalStatus};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::{
    app::App,
    error::{AppError, Result},
};

/// Ospite in compilazione: stesso JSON di [`Guest`], ma ogni campo può mancare.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GuestInput {
    pub guest_type: Option<GuestType>,
    /// Se manca vale la data dell'arrivo.
    pub arrival: Option<Date>,
    pub nights: Option<u8>,
    pub surname: String,
    pub name: String,
    pub sex: Option<Sex>,
    pub birth_date: Option<Date>,
    pub birth_comune: Option<PlaceCode>,
    /// Se manca si ricava dal comune.
    pub birth_province: Option<String>,
    pub birth_state: Option<PlaceCode>,
    pub citizenship: Option<PlaceCode>,
    /// Ignorato per familiari e membri di gruppo.
    pub document: Option<DocumentInput>,
}

/// Documento in compilazione.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DocumentInput {
    pub doc_type: String,
    pub number: String,
    pub issue_place: Option<PlaceCode>,
}

/// `Debug` non mostra i dati personali.
impl fmt::Debug for GuestInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GuestInput")
            .field("guest_type", &self.guest_type)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for DocumentInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentInput").finish_non_exhaustive()
    }
}

impl From<Guest> for GuestInput {
    fn from(guest: Guest) -> Self {
        Self {
            guest_type: Some(guest.guest_type),
            arrival: Some(guest.arrival),
            nights: Some(guest.nights),
            surname: guest.surname,
            name: guest.name,
            sex: Some(guest.sex),
            birth_date: Some(guest.birth_date),
            birth_comune: guest.birth_comune,
            birth_province: guest.birth_province,
            birth_state: Some(guest.birth_state),
            citizenship: Some(guest.citizenship),
            document: guest.document.map(|d| DocumentInput {
                doc_type: d.doc_type,
                number: d.number,
                issue_place: Some(d.issue_place),
            }),
        }
    }
}

/// Problema da correggere prima dell'invio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestIssue {
    /// Posizione dell'ospite, da 0; `None` se riguarda l'intero elenco.
    pub index: Option<usize>,
    /// Campo da evidenziare.
    pub field: Option<GuestField>,
    pub message: String,
}

impl From<GroupError> for GuestIssue {
    fn from(error: GroupError) -> Self {
        let (index, field) = match &error {
            GroupError::Empty => (None, None),
            GroupError::Guest { index, error } => return Self::guest(*index, error),
            GroupError::MemberWithoutHead { index, .. }
            | GroupError::HeadWithoutMembers { index, .. } => {
                (Some(*index), Some(GuestField::GuestType))
            }
            GroupError::ArrivalMismatch { index } => (Some(*index), Some(GuestField::Arrival)),
            GroupError::NightsMismatch { index } => (Some(*index), Some(GuestField::Nights)),
        };
        Self {
            index,
            field,
            message: error.to_string(),
        }
    }
}

impl GuestIssue {
    fn guest(index: usize, error: &ValidationError) -> Self {
        Self {
            index: Some(index),
            field: Some(error.field()),
            message: error.to_string(),
        }
    }
}

impl GuestInput {
    /// Schedina completa, o l'elenco dei campi mancanti.
    fn complete(&self, arrival: Date) -> std::result::Result<Guest, Vec<GuestField>> {
        let mut missing = Vec::new();
        let mut check = |present: bool, field| {
            if !present {
                missing.push(field);
            }
        };
        let needs_document = self.guest_type.is_some_and(GuestType::requires_document);
        let document = self.document.as_ref().filter(|_| needs_document);
        check(self.guest_type.is_some(), GuestField::GuestType);
        check(self.nights.is_some(), GuestField::Nights);
        check(!self.surname.trim().is_empty(), GuestField::Surname);
        check(!self.name.trim().is_empty(), GuestField::Name);
        check(self.sex.is_some(), GuestField::Sex);
        check(self.birth_date.is_some(), GuestField::BirthDate);
        check(self.birth_state.is_some(), GuestField::BirthState);
        check(self.citizenship.is_some(), GuestField::Citizenship);
        if needs_document {
            let filled = |text: fn(&DocumentInput) -> &str| {
                document.is_some_and(|d| !text(d).trim().is_empty())
            };
            check(filled(|d| &d.doc_type), GuestField::DocumentType);
            check(filled(|d| &d.number), GuestField::DocumentNumber);
            check(
                document.is_some_and(|d| d.issue_place.is_some()),
                GuestField::DocumentIssuePlace,
            );
        }
        let complete = || {
            let birth_province = self
                .birth_province
                .clone()
                .filter(|p| !p.trim().is_empty())
                .or_else(|| {
                    let comune = self.birth_comune.as_ref()?;
                    Some(Tables::embedded().place(comune.as_str())?.province.clone())
                });
            Some(Guest {
                guest_type: self.guest_type?,
                arrival: self.arrival.unwrap_or(arrival),
                nights: self.nights?,
                surname: self.surname.clone(),
                name: self.name.clone(),
                sex: self.sex?,
                birth_date: self.birth_date?,
                birth_comune: self.birth_comune.clone(),
                birth_province,
                birth_state: self.birth_state.clone()?,
                citizenship: self.citizenship.clone()?,
                document: match document {
                    None => None,
                    Some(d) => Some(Document {
                        doc_type: d.doc_type.trim().to_owned(),
                        number: d.number.clone(),
                        issue_place: d.issue_place.clone()?,
                    }),
                },
            })
        };
        if missing.is_empty()
            && let Some(guest) = complete()
        {
            return Ok(guest);
        }
        Err(missing)
    }
}

/// Controlla gli ospiti di un arrivo e li converte in schedine complete.
///
/// `today` va calcolato nel fuso italiano ([`crate::today_in_rome`]).
pub fn check_guests(
    guests: &[GuestInput],
    arrival: Date,
    today: Date,
) -> std::result::Result<Vec<Guest>, Vec<GuestIssue>> {
    let results: Vec<_> = guests.iter().map(|g| g.complete(arrival)).collect();
    if results.iter().all(std::result::Result::is_ok) {
        let guests: Vec<Guest> = results.into_iter().flatten().collect();
        return match validate_group(&guests, today) {
            Ok(()) => Ok(guests),
            Err(errors) => Err(errors.into_iter().map(GuestIssue::from).collect()),
        };
    }
    // La composizione si controlla solo a schedine complete; intanto si riportano
    // tutti i problemi dei singoli ospiti.
    Err(results
        .into_iter()
        .enumerate()
        .flat_map(|(index, result)| {
            let errors = match result {
                Ok(guest) => guest.validate(today).err().unwrap_or_default(),
                Err(fields) => fields
                    .into_iter()
                    .map(|field| ValidationError::Missing { field })
                    .collect(),
            };
            errors
                .into_iter()
                .map(move |error| GuestIssue::guest(index, &error))
        })
        .collect())
}

/// Arrivo da salvare come bozza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivalDraft {
    /// `None` crea un nuovo arrivo.
    pub id: Option<i64>,
    pub account_id: i64,
    pub apartment_id: Option<i32>,
    pub arrival_date: Date,
    pub guests: Vec<GuestInput>,
}

impl App {
    /// Salva una bozza, anche incompleta, e ne restituisce l'id.
    ///
    /// Un arrivo già inviato o con esito incerto non si può modificare. Tutti
    /// gli ospiti prendono la data dell'arrivo.
    pub async fn save_draft(&self, draft: ArrivalDraft) -> Result<i64> {
        let ArrivalDraft {
            id,
            account_id,
            apartment_id,
            arrival_date,
            mut guests,
        } = draft;
        for guest in &mut guests {
            guest.arrival = Some(arrival_date);
        }
        let guests_json = to_json(&guests)?;
        let locked = match id {
            Some(id) => self.load_arrival(id).await?.account_id,
            None => account_id,
        };
        let state = self.account_state(locked);
        let _guard = state.arrivals.lock().await;
        let created_at = match id {
            Some(id) => {
                // Riletto con il lock preso: un invio può essere finito nel frattempo.
                let current = self.load_arrival(id).await?;
                ensure_same_account(&current, locked)?;
                ensure_sendable(&current)?;
                current.created_at
            }
            None => Timestamp::now(),
        };
        self.db(move |s| {
            s.save_arrival(&Arrival {
                id,
                account_id,
                apartment_id,
                guests_json,
                arrival_date,
                status: ArrivalStatus::Draft,
                created_at,
                sent_at: None,
                outcome_json: None,
            })
        })
        .await
    }

    /// Elimina una bozza o un arrivo rifiutato; `false` se non esisteva.
    ///
    /// Attende l'eventuale invio in corso: se intanto l'arrivo è partito, anche in
    /// parte o con esito incerto, resta nello storico.
    pub async fn delete_arrival(&self, arrival_id: i64) -> Result<bool> {
        let Some(arrival) = self.db(move |s| s.arrival(arrival_id)).await? else {
            return Ok(false);
        };
        let state = self.account_state(arrival.account_id);
        let _guard = state.arrivals.lock().await;
        // Riletto con il lock preso, come in `save_draft`.
        let Some(current) = self.db(move |s| s.arrival(arrival_id)).await? else {
            return Ok(false);
        };
        ensure_same_account(&current, arrival.account_id)?;
        ensure_sendable(&current)?;
        self.db(move |s| s.delete_arrival(arrival_id)).await
    }
}

/// Un arrivo può essere spostato di account mentre si attende il lock.
pub(crate) fn ensure_same_account(arrival: &Arrival, account_id: i64) -> Result<()> {
    if arrival.account_id == account_id {
        Ok(())
    } else {
        Err(AppError::Invalid(
            "L'arrivo è stato modificato nel frattempo: riprova".into(),
        ))
    }
}

/// Solo bozze e invii rifiutati per intero si possono modificare o inviare.
pub(crate) fn ensure_sendable(arrival: &Arrival) -> Result<()> {
    match arrival.status {
        ArrivalStatus::Draft | ArrivalStatus::Failed => Ok(()),
        status => Err(AppError::NotSendable { status }),
    }
}

/// Ospiti salvati in un arrivo.
pub(crate) fn stored_guests(arrival: &Arrival) -> Result<Vec<GuestInput>> {
    if arrival.is_anonymized() {
        return Err(AppError::Invalid(
            "I dati degli ospiti sono già stati cancellati".into(),
        ));
    }
    // L'errore di serde può citare il contenuto: non va propagato.
    serde_json::from_str(&arrival.guests_json)
        .map_err(|_| AppError::Invalid("I dati salvati degli ospiti non sono leggibili".into()))
}

pub(crate) fn to_json<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    serde_json::to_string(value)
        .map_err(|_| AppError::Invalid("Dati non convertibili in JSON".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use serde_json::json;

    const TODAY: Date = date(2026, 12, 29);

    fn head() -> GuestInput {
        serde_json::from_value(json!({
            "guestType": "familyHead", "nights": 3, "surname": "Rossi", "name": "Mario",
            "sex": "male", "birthDate": "1980-05-01", "birthComune": "412058091",
            "birthState": "100000100", "citizenship": "100000100",
            "document": {"docType": "IDELE", "number": "CA00000AA", "issuePlace": "412058091"}
        }))
        .unwrap()
    }

    fn fields(issues: &[GuestIssue]) -> Vec<(Option<usize>, Option<GuestField>)> {
        issues.iter().map(|i| (i.index, i.field)).collect()
    }

    #[test]
    fn completes_province_and_arrival_and_drops_member_document() {
        let mut member = head();
        member.guest_type = Some(GuestType::FamilyMember);
        let guests = check_guests(&[head(), member], TODAY, TODAY).unwrap();
        assert_eq!(guests[0].birth_province.as_deref(), Some("RM"));
        assert_eq!(guests[0].arrival, TODAY);
        assert!(guests[0].document.is_some() && guests[1].document.is_none());
        // Il JSON di una schedina completa è anche una bozza valida.
        let back: GuestInput =
            serde_json::from_str(&serde_json::to_string(&guests[0]).unwrap()).unwrap();
        assert!(back == GuestInput::from(guests[0].clone()));
    }

    #[test]
    fn reports_every_missing_field_with_its_guest() {
        let mut second = head();
        second.birth_date = Some(date(2030, 1, 1));
        let issues =
            check_guests(&[GuestInput::default(), second.clone()], TODAY, TODAY).unwrap_err();
        let expected = [
            GuestField::GuestType,
            GuestField::Nights,
            GuestField::Surname,
            GuestField::Name,
            GuestField::Sex,
            GuestField::BirthDate,
            GuestField::BirthState,
            GuestField::Citizenship,
        ]
        .map(|f| (Some(0), Some(f)));
        assert_eq!(fields(&issues)[..8], expected);
        assert_eq!(
            fields(&issues)[8..],
            [(Some(1), Some(GuestField::BirthDate))]
        );

        second.document = Some(DocumentInput::default());
        let issues = check_guests(&[second], TODAY, TODAY).unwrap_err();
        assert_eq!(
            fields(&issues),
            [
                (Some(0), Some(GuestField::DocumentType)),
                (Some(0), Some(GuestField::DocumentNumber)),
                (Some(0), Some(GuestField::DocumentIssuePlace)),
            ]
        );
    }

    #[test]
    fn reports_group_problems() {
        let issues = check_guests(&[head()], TODAY, TODAY).unwrap_err();
        assert_eq!(fields(&issues), [(Some(0), Some(GuestField::GuestType))]);
        assert_eq!(
            fields(&check_guests(&[], TODAY, TODAY).unwrap_err()),
            [(None, None)]
        );
    }

    #[test]
    fn debug_hides_personal_data() {
        let text = format!("{:?}", head());
        assert!(!text.contains("Rossi") && !text.contains("CA00000AA"));
    }
}
