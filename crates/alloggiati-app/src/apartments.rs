//! Elenco degli appartamenti delle utenze "Gestione Appartamenti".

use alloggiati_api::{ApiError, TableKind};
use serde::{Deserialize, Serialize};

use crate::{app::App, error::Result};

/// Appartamento della tabella `ListaAppartamenti`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Apartment {
    /// `IDAPP`: parte da 0, che è un identificativo valido.
    pub id: i32,
    pub description: String,
    /// Nome del comune, non il codice.
    pub comune: String,
    pub province: String,
    pub address: String,
    pub owner: String,
}

fn cache_key(account_id: i64) -> String {
    format!("apartments:{account_id}")
}

impl App {
    /// Scarica l'elenco degli appartamenti e lo conserva per l'uso offline.
    pub async fn refresh_apartments(&self, account_id: i64) -> Result<Vec<Apartment>> {
        let account = self.load_account(account_id).await?;
        let csv = self
            .with_token(&account, |s| async move {
                self.inner
                    .client
                    .table(&s.username, &s.token, TableKind::Apartments)
                    .await
            })
            .await??;
        let apartments = parse(&csv)?;
        let copy = apartments.clone();
        self.db(move |s| s.set_value(&cache_key(account_id), &copy))
            .await?;
        Ok(apartments)
    }

    /// Ultimo elenco scaricato, vuoto se mai richiesto.
    pub fn apartments(&self, account_id: i64) -> Result<Vec<Apartment>> {
        Ok(self
            .inner
            .store
            .value(&cache_key(account_id))?
            .unwrap_or_default())
    }
}

/// Legge il CSV `IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario`.
fn parse(csv: &str) -> std::result::Result<Vec<Apartment>, ApiError> {
    let malformed = |what: String| ApiError::Malformed(format!("elenco appartamenti: {what}"));
    let mut lines = csv
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let Some((_, header)) = lines.next() else {
        return Ok(Vec::new());
    };
    let header = split(header);
    let column = |name: &str| {
        header
            .iter()
            .position(|h| h.eq_ignore_ascii_case(name))
            .ok_or_else(|| malformed(format!("manca la colonna {name}")))
    };
    let id = column("IDAPP")?;
    let texts = [
        column("Descrizione")?,
        column("COMUNE")?,
        column("PROV")?,
        column("Indirizzo")?,
        column("Proprietario")?,
    ];
    lines
        .map(|(index, line)| {
            let fields = split(line);
            let bad_row = || malformed(format!("riga {} non valida", index + 1));
            // Un `;` in più dentro un campo libero non è distinguibile: meglio un
            // errore che un appartamento con i dati scambiati.
            if fields.len() != header.len() {
                return Err(bad_row());
            }
            let [description, comune, province, address, owner] =
                texts.map(|column| fields[column].clone());
            Ok(Apartment {
                id: fields[id].parse().map_err(|_| bad_row())?,
                description,
                comune,
                province,
                address,
                owner,
            })
        })
        .collect()
}

/// Divide una riga su `;`, accettando campi tra virgolette.
fn split(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            ';' if !quoted => fields.push(std::mem::take(&mut field).trim().to_owned()),
            _ => field.push(c),
        }
    }
    fields.push(field.trim().to_owned());
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manual_example_with_id_zero() {
        let list = parse(
            "IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario\r\n\
             0;VILLA XX INT. 10;LIGNANO-SABBIADORO;UD;VIA CEN N. 5;COGNOME PAOLO\r\n\
             9;\"CASA \"\"A\"\"; PIANO 1\";ROMA;RM;VIA X \"B\";Y\r\n",
        )
        .unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, 0);
        assert_eq!(list[0].comune, "LIGNANO-SABBIADORO");
        assert_eq!(list[1].description, "CASA \"A\"; PIANO 1");
        assert_eq!(list[1].address, "VIA X \"B\"");
    }

    #[test]
    fn rejects_unexpected_content() {
        assert_eq!(parse(" \n").unwrap(), []);
        assert!(parse("Codice;Descrizione\n1;X").is_err());
        let head = "IDAPP;Descrizione;COMUNE;PROV;Indirizzo;Proprietario";
        assert_eq!(parse(head).unwrap(), []);
        for row in ["x;A;B;C;D;E", "1;A;B", "1;A;B;C;D;E;F"] {
            let error = parse(&format!("{head}\n{row}")).unwrap_err();
            assert!(error.to_string().contains("riga 2"), "{error}");
        }
    }
}
