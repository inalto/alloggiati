//! `tables search`.

use std::io::Write;

use alloggiati_domain::{PlaceKind, Tables};

use crate::{
    cli::SearchArgs,
    error::{Exit, Result},
    note,
};

/// Una riga per luogo: codice, tipo, nome con provincia, eventuale cessazione.
pub fn search(args: &SearchArgs, out: &mut dyn Write) -> Result<Exit> {
    let query = args.text.join(" ");
    // Uno in più, per sapere se l'elenco è stato tagliato.
    let mut places = Tables::embedded().search_places(
        &query,
        args.kind.map(Into::into),
        args.valid_on,
        args.limit.saturating_add(1),
    );
    let truncated = places.len() > args.limit;
    places.truncate(args.limit);
    for place in &places {
        let kind = match place.kind {
            PlaceKind::Comune => "comune",
            PlaceKind::State => "stato",
        };
        write!(out, "{}  {kind:<6}  {}", place.code, place.name)?;
        // Per gli stati la colonna provincia vale sempre "ES" (estero).
        if place.kind == PlaceKind::Comune {
            write!(out, " ({})", place.province)?;
        }
        if let Some(end) = place.end_validity {
            write!(out, "  [cessato il {}]", end.strftime("%d/%m/%Y"))?;
        }
        writeln!(out)?;
    }
    if truncated {
        note(&format!(
            "Mostrati i primi {}: precisa la ricerca o aumenta --limit.",
            args.limit
        ));
    } else if places.is_empty() {
        note(&format!("Nessun comune o stato trovato per \"{query}\"."));
    }
    Ok(Exit::Ok)
}
