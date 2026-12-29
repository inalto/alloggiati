//! `record check`: controllo locale di un file di schedine.

use std::{collections::BTreeMap, fs, io::Write, path::Path};

use alloggiati_api::MAX_RECORDS;
use alloggiati_app::{AppError, today_in_rome};
use alloggiati_domain::{Guest, parse_record, validate_group};
use jiff::civil::Date;

use crate::{
    error::{CliError, Exit, Result},
    note,
};

/// Esito del controllo: problemi per riga (da 1) e avvisi sul file.
#[derive(Debug, Default, PartialEq, Eq)]
struct Findings {
    rows: usize,
    problems: BTreeMap<usize, Vec<String>>,
    warnings: Vec<String>,
}

pub fn check(file: &Path, today: Option<Date>, out: &mut dyn Write) -> Result<Exit> {
    let bytes = fs::read(file).map_err(|source| CliError::Read {
        path: file.to_owned(),
        source,
    })?;
    let today = match today {
        Some(today) => today,
        None => today_in_rome().map_err(AppError::from)?,
    };
    // I byte non UTF-8 diventano caratteri non ASCII, segnalati riga per riga.
    let findings = inspect(&String::from_utf8_lossy(&bytes), today);
    for warning in &findings.warnings {
        note(&format!("Avviso: {warning}"));
    }
    // I messaggi citano i campi, mai i valori: l'output si può condividere.
    for (row, problems) in &findings.problems {
        for problem in problems {
            writeln!(out, "riga {row}: {problem}")?;
        }
    }
    if findings.rows == 0 {
        return Err(CliError::Invalid("il file non contiene schedine".into()));
    }
    let wrong = findings.problems.len();
    if wrong == 0 && findings.rows <= MAX_RECORDS {
        writeln!(out, "Schedine valide: {}", findings.rows)?;
        return Ok(Exit::Ok);
    }
    writeln!(
        out,
        "Schedine controllate: {}, da correggere: {wrong}",
        findings.rows
    )?;
    if findings.rows > MAX_RECORDS {
        writeln!(out, "Troppe schedine: il massimo è {MAX_RECORDS} per file")?;
    }
    Ok(Exit::Failure)
}

fn inspect(text: &str, today: Date) -> Findings {
    let mut findings = Findings::default();
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => {
            findings
                .warnings
                .push("il file inizia con un BOM UTF-8: salvalo senza".into());
            rest
        }
        None => text,
    };
    // Tracciato ufficiale: CR+LF dopo ogni riga tranne l'ultima.
    let body = match text.strip_suffix('\n') {
        Some(rest) => {
            findings
                .warnings
                .push("l'ultima riga non deve terminare con un a capo".into());
            rest.strip_suffix('\r').unwrap_or(rest)
        }
        None => text,
    };
    if body.is_empty() {
        return findings;
    }
    if body.matches('\n').count() != body.matches("\r\n").count() {
        findings
            .warnings
            .push("le righe devono essere separate da CR+LF, non solo LF".into());
    }

    let parsed: Vec<_> = body.split('\n').map(parse_record).collect();
    findings.rows = parsed.len();
    if parsed.iter().all(|row| row.is_ok()) {
        let guests: Vec<Guest> = parsed.into_iter().flatten().collect();
        for error in validate_group(&guests, today).err().unwrap_or_default() {
            // Ogni messaggio inizia con "ospite N: ", e qui l'ospite N è la riga N.
            let message = error.to_string();
            let located = message
                .strip_prefix("ospite ")
                .and_then(|rest| rest.split_once(": "))
                .and_then(|(row, problem)| Some((row.parse().ok()?, problem.to_owned())));
            let (row, problem) = located.unwrap_or((1, message));
            findings.problems.entry(row).or_default().push(problem);
        }
        return findings;
    }
    // Con righe illeggibili i componenti sembrerebbero senza capo: si controllano
    // solo le singole schedine.
    findings.warnings.push(
        "composizione di famiglie e gruppi non controllata: correggi prima le righe illeggibili"
            .into(),
    );
    for (index, row) in parsed.into_iter().enumerate() {
        let problems: Vec<String> = match row {
            Err(error) => vec![error.to_string()],
            Ok(guest) => guest
                .validate(today)
                .err()
                .unwrap_or_default()
                .iter()
                .map(ToString::to_string)
                .collect(),
        };
        if !problems.is_empty() {
            findings.problems.insert(index + 1, problems);
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const TODAY: Date = date(2026, 12, 29);

    fn row(kind: &str, arrival: &str) -> String {
        let document = if matches!(kind, "19" | "20") {
            String::new()
        } else {
            format!("IDELE{:<20}412058091", "CA00000AA")
        };
        let row = format!(
            "{kind}{arrival}03{:<50}{:<30}101/05/1980412058091RM100000100100000100{document:<34}",
            "ROSSI", "MARIO"
        );
        assert_eq!(row.len(), 168);
        row
    }

    fn problems(text: &str) -> Vec<(usize, String)> {
        let findings = inspect(text, TODAY);
        let flat = findings.problems.into_iter();
        flat.flat_map(|(row, list)| list.into_iter().map(move |p| (row, p)))
            .collect()
    }

    #[test]
    fn valid_family_without_warnings() {
        let text = [row("17", "29/12/2026"), row("19", "29/12/2026")].join("\r\n");
        let findings = inspect(&text, TODAY);
        assert_eq!(
            findings,
            Findings {
                rows: 2,
                ..Findings::default()
            }
        );
    }

    #[test]
    fn line_endings_and_bom_are_only_warnings() {
        let text = format!(
            "\u{feff}{}\n{}\n",
            row("16", "28/12/2026"),
            row("16", "29/12/2026")
        );
        let findings = inspect(&text, TODAY);
        assert_eq!((findings.rows, findings.warnings.len()), (2, 3));
        assert!(findings.problems.is_empty());
    }

    #[test]
    fn composition_problems_point_to_the_row() {
        let text = [row("16", "29/12/2026"), row("19", "29/12/2026")].join("\r\n");
        let found = problems(&text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 2);
        assert!(found[0].1.starts_with("familiare senza il proprio capo"));
    }

    #[test]
    fn unreadable_rows_do_not_hide_the_others() {
        let short = &row("17", "29/12/2026")[..167];
        let text = [short, &row("19", "29/12/2026"), &row("16", "01/12/2026")].join("\r\n");
        let found = problems(&text);
        assert_eq!(
            found.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
            [1, 3]
        );
        assert!(found[0].1.contains("167"));
        assert!(found[1].1.contains("oggi o ieri"));
    }

    #[test]
    fn blank_line_in_the_middle_is_an_error() {
        let one = row("16", "29/12/2026");
        assert_eq!(problems(&format!("{one}\r\n\r\n{one}"))[0].0, 2);
        assert_eq!(inspect("\r\n", TODAY).rows, 0);
    }
}
