//! Tabelle ufficiali incorporate.

use alloggiati_domain::{DocType, Place, PlaceKind, Tables};
use jiff::civil::Date;

use crate::{backend::blocking, error::UiResult};

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 200;

/// Con `valid_on` esclude i luoghi cessati prima di quella data: per il comune
/// di nascita va passata la data di nascita.
#[tauri::command]
pub async fn search_places(
    query: String,
    kind: Option<PlaceKind>,
    valid_on: Option<Date>,
    limit: Option<usize>,
) -> UiResult<Vec<Place>> {
    let limit = limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    blocking(move || {
        let places = Tables::embedded().search_places(&query, kind, valid_on, limit);
        Ok(places.into_iter().cloned().collect())
    })
    .await
}

#[tauri::command]
pub async fn get_place(code: String) -> UiResult<Option<Place>> {
    blocking(move || Ok(Tables::embedded().place(&code).cloned())).await
}

#[tauri::command]
pub async fn document_types() -> UiResult<Vec<DocType>> {
    blocking(|| Ok(Tables::embedded().document_types().to_vec())).await
}
