//! Foto lasciate su disco dalla WebView di Android.
//!
//! `RustWebChromeClient` di wry fa scrivere lo scatto in `JPEG_<data>_*.jpg`, nella
//! cartella Pictures privata dell'app, e non lo elimina.

use tauri::{AppHandle, Runtime};

use crate::error::UiResult;

/// Elimina gli scatti rimasti. Bloccante: non chiamarla dal thread principale.
#[cfg(target_os = "android")]
pub fn discard<R: Runtime>(handle: &AppHandle<R>) -> UiResult<()> {
    use tauri::Manager;

    use crate::error::UiError;

    handle
        .path()
        .picture_dir()
        .map_err(|_| ())
        .and_then(|dir| remove_captures(&dir).map_err(|_| ()))
        .map_err(|()| UiError::new("io", "Foto temporanea non eliminata"))
}

#[cfg(not(target_os = "android"))]
#[allow(clippy::unnecessary_wraps)] // Stessa firma di Android.
pub fn discard<R: Runtime>(_handle: &AppHandle<R>) -> UiResult<()> {
    Ok(())
}

/// Prova con tutti i file anche se uno non si elimina, poi riporta il primo errore.
#[cfg(any(test, target_os = "android"))]
fn remove_captures(dir: &std::path::Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let mut result = Ok(());
    for entry in entries {
        let removed = entry.and_then(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("JPEG_") && name.ends_with(".jpg") {
                std::fs::remove_file(entry.path())
            } else {
                Ok(())
            }
        });
        result = result.and(removed);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_camera_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["JPEG_20261229_101500_123.jpg", "JPEG_x.jpg", "altro.jpg"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        remove_captures(dir.path()).unwrap();
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["altro.jpg"]);
        remove_captures(&dir.path().join("assente")).unwrap();
    }
}
