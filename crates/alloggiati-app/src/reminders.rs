//! Promemoria: arrivi da inviare e ricevute mancanti.

use std::collections::BTreeMap;

use alloggiati_store::{Account, ArrivalFilter, ArrivalStatus, ReceiptState, Store};
use jiff::{SignedDuration, ToSpan, ZonedDateTime, civil::Date};
use serde::Serialize;

use crate::{
    app::App,
    clock::{TIME_ZONE, italian},
    error::Result,
    notify::{Notification, NotificationKind},
    sync::{WINDOW_DAYS, submission_days},
};

/// Età, in giorni, da cui una ricevuta mancante diventa urgente.
const EXPIRING_AFTER_DAYS: i32 = 25;
/// Una bozza appena creata è probabilmente ancora in compilazione.
const DRAFT_GRACE: SignedDuration = SignedDuration::from_hours(1);
const NOTIFIED_KEY: &str = "notifiedReminders";

/// Tipo di promemoria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReminderKind {
    /// Arrivo di oggi o ieri non ancora inviato.
    DraftNotSent,
    /// Invio con esito incerto, da controllare sul portale.
    UncertainSubmission,
    /// Ricevuta che sta per uscire dai 30 giorni disponibili.
    ReceiptExpiring,
    /// Giorno con invii ma senza ricevuta.
    ReceiptMissing,
}

impl From<ReminderKind> for NotificationKind {
    fn from(kind: ReminderKind) -> Self {
        match kind {
            ReminderKind::DraftNotSent => Self::DraftNotSent,
            ReminderKind::UncertainSubmission => Self::UncertainSubmission,
            ReminderKind::ReceiptExpiring => Self::ReceiptExpiring,
            ReminderKind::ReceiptMissing => Self::ReceiptMissing,
        }
    }
}

/// Cosa resta da fare. Il testo non contiene dati degli ospiti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    /// Identificativo stabile tra una chiamata e l'altra.
    pub key: String,
    pub kind: ReminderKind,
    pub account_id: i64,
    pub arrival_id: Option<i64>,
    /// Data di arrivo, o giorno della ricevuta.
    pub date: Date,
    pub message: String,
}

impl App {
    /// Promemoria attivi, dai più urgenti.
    pub fn pending_reminders(&self, now: ZonedDateTime) -> Vec<Reminder> {
        self.try_pending_reminders(&now).unwrap_or_else(|error| {
            tracing::warn!(%error, "promemoria non calcolati");
            Vec::new()
        })
    }

    fn try_pending_reminders(&self, now: &ZonedDateTime) -> Result<Vec<Reminder>> {
        let store = &self.inner.store;
        let today = now.in_tz(TIME_ZONE)?.date();
        let mut reminders = arrival_reminders(store, today)?;
        for account in store.accounts()? {
            receipt_reminders(store, &account, today, &mut reminders)?;
        }
        reminders.sort_by_key(|r| (r.kind, r.date));
        Ok(reminders)
    }

    /// Notifica i promemoria attivi, ciascuno al massimo una volta al giorno e
    /// raggruppati per tipo. Restituisce quelli notificati ora.
    pub async fn notify_reminders(&self, now: ZonedDateTime) -> Result<Vec<Reminder>> {
        let fresh = self.blocking(move |app| app.take_unnotified(&now)).await?;
        let mut groups: BTreeMap<ReminderKind, Vec<&Reminder>> = BTreeMap::new();
        for reminder in &fresh {
            groups.entry(reminder.kind).or_default().push(reminder);
        }
        for (kind, group) in groups {
            let body = match group.as_slice() {
                [only] => only.message.clone(),
                many => summary(kind, many.len()),
            };
            self.notify(Notification::new(kind.into(), "Alloggiati", body))
                .await;
        }
        Ok(fresh)
    }

    /// Promemoria non ancora notificati oggi, segnati subito come notificati.
    fn take_unnotified(&self, now: &ZonedDateTime) -> Result<Vec<Reminder>> {
        let store = &self.inner.store;
        if !store.settings()?.notify_reminders {
            return Ok(Vec::new());
        }
        let today = now.in_tz(TIME_ZONE)?.date();
        let mut notified: BTreeMap<String, Date> = store.value(NOTIFIED_KEY)?.unwrap_or_default();
        notified.retain(|_, day| *day == today);
        let mut fresh = Vec::new();
        for reminder in self.try_pending_reminders(now)? {
            if notified.contains_key(&reminder.key) || is_being_edited(store, &reminder, now)? {
                continue;
            }
            notified.insert(reminder.key.clone(), today);
            fresh.push(reminder);
        }
        if !fresh.is_empty() {
            store.set_value(NOTIFIED_KEY, &notified)?;
        }
        Ok(fresh)
    }
}

fn is_being_edited(store: &Store, reminder: &Reminder, now: &ZonedDateTime) -> Result<bool> {
    let (ReminderKind::DraftNotSent, Some(id)) = (reminder.kind, reminder.arrival_id) else {
        return Ok(false);
    };
    Ok(store
        .arrival(id)?
        .is_some_and(|a| now.timestamp().duration_since(a.created_at) < DRAFT_GRACE))
}

fn summary(kind: ReminderKind, count: usize) -> String {
    match kind {
        ReminderKind::DraftNotSent => format!("{count} arrivi non ancora inviati."),
        ReminderKind::UncertainSubmission => {
            format!("{count} invii con esito incerto: controlla sul portale.")
        }
        ReminderKind::ReceiptExpiring => {
            format!("{count} ricevute stanno per non essere più scaricabili.")
        }
        ReminderKind::ReceiptMissing => format!("Mancano {count} ricevute di giorni con invii."),
    }
}

fn arrival_reminders(store: &Store, today: Date) -> Result<Vec<Reminder>> {
    let yesterday = today.yesterday()?;
    let drafts = ArrivalFilter {
        statuses: vec![ArrivalStatus::Draft, ArrivalStatus::Failed],
        arrival_from: Some(yesterday),
        arrival_to: Some(today),
        ..ArrivalFilter::default()
    };
    let uncertain = ArrivalFilter {
        statuses: vec![ArrivalStatus::Uncertain],
        ..ArrivalFilter::default()
    };
    let mut reminders = Vec::new();
    for (kind, filter) in [
        (ReminderKind::DraftNotSent, drafts),
        (ReminderKind::UncertainSubmission, uncertain),
    ] {
        for arrival in store.arrivals(&filter)? {
            let Some(id) = arrival.id else { continue };
            let day = italian(arrival.arrival_date);
            let message = match kind {
                ReminderKind::UncertainSubmission => format!(
                    "L'invio dell'arrivo del {day} ha esito incerto: controlla sul portale."
                ),
                _ if arrival.arrival_date == yesterday => {
                    format!(
                        "L'arrivo di ieri ({day}) non è stato inviato: è l'ultimo giorno utile."
                    )
                }
                _ => format!("L'arrivo di oggi ({day}) non è ancora stato inviato."),
            };
            reminders.push(Reminder {
                key: format!("arrival:{id}"),
                kind,
                account_id: arrival.account_id,
                arrival_id: Some(id),
                date: arrival.arrival_date,
                message,
            });
        }
    }
    Ok(reminders)
}

fn receipt_reminders(
    store: &Store,
    account: &Account,
    today: Date,
    reminders: &mut Vec<Reminder>,
) -> Result<()> {
    let from = today.checked_sub(WINDOW_DAYS.days())?;
    let submissions = submission_days(
        store,
        account.id,
        from,
        &[ArrivalStatus::Sent, ArrivalStatus::PartiallySent],
    )?;
    let receipts = store.receipts(account.id)?;
    // La ricevuta di ieri può essere emessa in giornata: si parte dall'altro ieri.
    for age in 2..=WINDOW_DAYS {
        let date = today.checked_sub(age.days())?;
        let state = receipts.iter().find(|r| r.date == date).map(|r| r.state);
        let expiring = age >= EXPIRING_AFTER_DAYS;
        let submitted = submissions.contains(&date) && state != Some(ReceiptState::Downloaded);
        // Senza invii noti conta un errore di download; il trentesimo giorno però
        // può essere rifiutato perché già fuori dalla finestra.
        let failed = expiring && age < WINDOW_DAYS && state == Some(ReceiptState::Error);
        if !submitted && !failed {
            continue;
        }
        let day = italian(date);
        let (kind, message) = if expiring {
            let left = WINDOW_DAYS - age;
            let text = match left {
                0 => format!("La ricevuta del {day} si può scaricare solo fino a oggi."),
                1 => format!("La ricevuta del {day} si può scaricare ancora per un giorno."),
                _ => format!("La ricevuta del {day} si può scaricare ancora per {left} giorni."),
            };
            (ReminderKind::ReceiptExpiring, text)
        } else {
            (
                ReminderKind::ReceiptMissing,
                format!("Manca la ricevuta degli invii del {day}."),
            )
        };
        reminders.push(Reminder {
            key: format!("receipt:{}:{date}", account.id),
            kind,
            account_id: account.id,
            arrival_id: None,
            date,
            message,
        });
    }
    Ok(())
}
