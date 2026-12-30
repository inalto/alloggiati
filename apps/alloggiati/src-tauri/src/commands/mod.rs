//! Comandi chiamati dall'interfaccia. I tipi TypeScript sono in `src/lib/api.ts`.

mod accounts;
mod arrivals;
mod receipts;
mod scan;
mod settings;
mod system;
mod tables;
#[cfg(test)]
mod tests;
mod updates;

use tauri::{Runtime, ipc::Invoke};

pub fn handler<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        accounts::list_accounts,
        accounts::save_account,
        accounts::delete_account,
        accounts::login_check,
        accounts::list_apartments,
        accounts::refresh_apartments,
        settings::get_settings,
        settings::save_settings,
        settings::pick_receipts_dir,
        settings::reset_receipts_dir,
        settings::get_autostart,
        settings::set_autostart,
        tables::search_places,
        tables::get_place,
        tables::document_types,
        arrivals::save_draft,
        arrivals::get_arrival,
        arrivals::list_arrivals,
        arrivals::delete_arrival,
        arrivals::check_guests,
        arrivals::submit_arrival,
        arrivals::resolve_uncertain,
        arrivals::draft_from_rejected,
        receipts::list_receipts,
        receipts::sync_now,
        receipts::sync_status,
        receipts::open_receipt,
        receipts::read_receipt,
        receipts::open_receipts_dir,
        scan::scan_document,
        scan::discard_captures,
        scan::ocr_status,
        scan::download_ocr_models,
        scan::delete_ocr_models,
        scan::ollama_available,
        system::app_info,
        system::open_portal,
        system::list_reminders,
        system::list_events,
        system::run_due_tasks,
        system::notifications_permitted,
        system::request_notifications,
        updates::update_check,
        updates::update_install,
        updates::open_downloads,
    ]
}
