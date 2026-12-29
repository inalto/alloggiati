//! `scan`: lettura locale di un documento.

use std::{fs, io::Write, path::Path, sync::Arc};

use alloggiati_api::Client;
use alloggiati_app::{App, AppError, NullNotifier, today_in_rome};
use alloggiati_docscan::{MODELS_ATTRIBUTION, OcrsEngine, OllamaVlm, ensure_models, scan};
use alloggiati_store::secrets::MemoryStore;

use crate::{
    cli::ScanArgs,
    error::{CliError, Exit, Result},
    note, open_store,
};

pub async fn run(data_dir: &Path, args: ScanArgs, out: &mut dyn Write) -> Result<Exit> {
    let image = fs::read(&args.image).map_err(|source| CliError::Read {
        path: args.image.clone(),
        source,
    })?;
    // Nessuna credenziale serve qui: il portachiavi di sistema non viene aperto.
    let app = App::new(
        open_store(data_dir)?,
        Box::new(MemoryStore::new()),
        Client::new().map_err(AppError::from)?,
        Arc::new(NullNotifier),
        data_dir,
    );
    let settings = app.store().settings().map_err(AppError::from)?;
    let models = args.models_dir.unwrap_or_else(|| app.ocr_models_dir());
    if args.download_models {
        let mut current = None;
        ensure_models(&models, |p| {
            if current.replace(p.index) != Some(p.index) {
                note(&format!(
                    "Scarico {} ({} di {})",
                    p.file,
                    p.index + 1,
                    p.count
                ));
            }
        })
        .await?;
        note(MODELS_ATTRIBUTION);
    }
    if !alloggiati_docscan::models_present(&models) {
        return Err(CliError::ModelsMissing(models));
    }
    // Bloccante, ma in questo processo non c'è altro da portare avanti.
    let engine = OcrsEngine::load(&models)?;
    let vlm = (args.ollama || settings.ollama_enabled)
        .then(|| OllamaVlm::new(settings.ollama_url, settings.ollama_model));
    let today = today_in_rome().map_err(AppError::from)?;
    let document = scan(&image, &engine, vlm.as_ref(), today).await?;
    let json = if args.guest {
        serde_json::to_string_pretty(&app.map_scan(&document, today))?
    } else {
        serde_json::to_string_pretty(&document)?
    };
    writeln!(out, "{json}")?;
    Ok(Exit::Ok)
}
