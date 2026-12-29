//! Archivio storico dei comuni ANPR, indicizzato per codice Belfiore.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use jiff::civil::Date;

use super::TableError;
use super::csv::Csv;

const ANPR_CSV: &str = include_str!("../../data/anpr_comuni.csv");

/// Denominazione e provincia di un comune in un intervallo di date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AnprRecord {
    pub(super) from: Date,
    /// Ultimo giorno di validità; 9999-12-31 se ancora attivo.
    pub(super) to: Date,
    pub(super) istat: Cow<'static, str>,
    pub(super) name: Cow<'static, str>,
    pub(super) province: Cow<'static, str>,
}

pub(super) type AnprIndex = HashMap<Cow<'static, str>, Vec<AnprRecord>>;

/// Indice incorporato, costruito al primo uso.
pub(super) fn index() -> &'static AnprIndex {
    static INDEX: OnceLock<AnprIndex> = OnceLock::new();
    // Il CSV è incorporato e verificato dai test: l'errore non può verificarsi.
    INDEX.get_or_init(|| parse(ANPR_CSV).unwrap_or_default())
}

pub(super) fn is_belfiore(code: &str) -> bool {
    let b = code.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_digit)
}

fn parse(text: &'static str) -> Result<AnprIndex, TableError> {
    let csv = Csv::new(text)?;
    let from = csv.column("DATAISTITUZIONE")?;
    let to = csv.column("DATACESSAZIONE")?;
    let istat = csv.column("CODISTAT")?;
    let belfiore = csv.column("CODCATASTALE")?;
    let name = csv.column("DENOMINAZIONE_IT")?;
    let province = csv.column("SIGLAPROVINCIA")?;
    let mut index = AnprIndex::with_capacity(12_000);
    for row in csv {
        let (line, mut fields) = row?;
        // Alcuni comuni soppressi hanno codice "ND" (non disponibile).
        if !is_belfiore(&fields[belfiore]) {
            continue;
        }
        let date = |s: &str| s.parse::<Date>().map_err(|_| TableError::Row { line });
        let record = AnprRecord {
            from: date(&fields[from])?,
            to: date(&fields[to])?,
            istat: std::mem::take(&mut fields[istat]),
            name: std::mem::take(&mut fields[name]),
            province: std::mem::take(&mut fields[province]),
        };
        index
            .entry(std::mem::take(&mut fields[belfiore]))
            .or_default()
            .push(record);
    }
    for records in index.values_mut() {
        records.sort_by_key(|r| (r.from, r.to));
    }
    Ok(index)
}

/// Record del codice in ordine di pertinenza per la data di nascita: quello
/// valido alla data, poi gli altri dal più vicino nel tempo. Se il codice non è
/// ancora istituito (o è sospeso) alla data vale il primo successivo; vuoto se
/// il codice era già definitivamente cessato.
pub(super) fn records_for(code: &str, birth: Date) -> Vec<&'static AnprRecord> {
    let Some(records) = index().get(code) else {
        return Vec::new();
    };
    let Some(primary) = records
        .iter()
        .rev()
        .find(|r| r.from <= birth && birth <= r.to)
        .or_else(|| records.iter().find(|r| r.from > birth))
    else {
        return Vec::new();
    };
    let distance = |r: &AnprRecord| {
        let days = |a: Date, b: Date| a.duration_since(b).as_hours().max(0);
        days(r.from, birth).max(days(birth, r.to))
    };
    let mut others: Vec<_> = records
        .iter()
        .filter(|r| !std::ptr::eq(*r, primary))
        .collect();
    others.sort_by_key(|r| distance(r));
    let mut result = vec![primary];
    result.extend(others);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn embedded_archive_parses_completely() {
        let index = parse(ANPR_CSV).unwrap();
        assert_eq!(index.len(), 9864);
        assert_eq!(index.values().map(Vec::len).sum::<usize>(), 19713);
        assert!(!index.contains_key("ND"));
    }

    #[test]
    fn picks_the_name_valid_at_birth() {
        assert_eq!(records_for("A001", date(1900, 1, 1))[0].name, "ABANO");
        assert_eq!(records_for("A001", date(1924, 11, 13))[0].name, "ABANO");
        assert_eq!(
            records_for("A001", date(1924, 11, 14))[0].name,
            "ABANO TERME"
        );
    }

    #[test]
    fn code_already_ceased_at_birth_is_rejected() {
        // Abbadia Alpina, cessata il 05/12/1928.
        assert_eq!(records_for("A003", date(1928, 12, 5)).len(), 1);
        assert!(records_for("A003", date(1928, 12, 6)).is_empty());
        assert!(records_for("X999", date(1980, 1, 1)).is_empty());
    }
}
