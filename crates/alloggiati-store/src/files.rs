//! Archivio su disco dei PDF delle ricevute.

use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

use jiff::civil::Date;

const MAX_COMPONENT_LEN: usize = 64;

/// Percorso della ricevuta: `<dir>/<utente>/<aaaa>/<utente>_<aaaa-mm-gg>.pdf`.
///
/// Il nome utente è reso sicuro come nome di file su tutte le piattaforme.
#[must_use]
pub fn receipt_path(dir: &Path, username: &str, date: Date) -> PathBuf {
    let user = sanitize_username(username);
    dir.join(&user)
        .join(format!("{:04}", date.year()))
        .join(format!("{user}_{date}.pdf"))
}

/// Tiene solo `[A-Za-z0-9_-]`. Se il nome cambia aggiunge un'impronta, così due
/// utenti diversi non finiscono mai sullo stesso file.
fn sanitize_username(username: &str) -> String {
    let clean: String = username
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(MAX_COMPONENT_LEN)
        .collect();
    if clean == username && !clean.is_empty() && !is_windows_reserved(&clean) {
        clean
    } else {
        format!("{clean}_{:08x}", fnv1a(username.as_bytes()))
    }
}

fn is_windows_reserved(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.ends_with(|c: char| c.is_ascii_digit()))
}

/// FNV-1a a 32 bit: stabile tra versioni, a differenza dell'hasher standard.
fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

/// Scrive il file in modo atomico: temporaneo nella stessa cartella, sync, rename.
///
/// Crea le cartelle mancanti e sostituisce un eventuale file esistente. In caso
/// di errore il file precedente resta intatto e il temporaneo viene rimosso.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "percorso senza nome di file")
    })?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)?;

    let mut tmp_name = OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(
        ".{}-{}.tmp",
        process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = parent.join(tmp_name);

    let result = write_synced(&tmp, bytes).and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        // L'errore utile è quello originale; il temporaneo può anche non esistere.
        let _ = fs::remove_file(&tmp);
        return result;
    }
    sync_dir(parent);
    Ok(())
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Rende durevole il rename dove le cartelle si possono sincronizzare.
#[cfg(unix)]
fn sync_dir(dir: &Path) {
    // Non tutti i filesystem lo permettono: il file è comunque già completo.
    let _ = fs::File::open(dir).and_then(|d| d.sync_all());
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use std::path::Component;

    const DAY: Date = date(2026, 3, 7);

    #[test]
    fn receipt_path_layout() {
        let expected: PathBuf = ["base", "BA000123", "2026", "BA000123_2026-03-07.pdf"]
            .iter()
            .collect();
        assert_eq!(receipt_path(Path::new("base"), "BA000123", DAY), expected);
    }

    #[test]
    fn receipt_path_never_escapes_dir() {
        for user in [
            "../../etc",
            r"..\..\x",
            "C:\\x",
            "/abs",
            "..",
            ".",
            "",
            "a\0b",
            "nome. ",
            "è|<>*?\"",
        ] {
            let path = receipt_path(Path::new("base"), user, DAY);
            let parts: Vec<_> = path.components().collect();
            assert_eq!(parts.len(), 4, "{user:?} -> {path:?}");
            assert!(parts.iter().all(|c| matches!(c, Component::Normal(_))));
            let folder = parts[1].as_os_str().to_str().unwrap();
            assert!(!folder.is_empty());
            assert!(
                folder
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
            );
        }
    }

    #[test]
    fn sanitized_names_do_not_collide() {
        let names = ["a.b", "a_b", "a/b", "a b"].map(sanitize_username);
        for (i, name) in names.iter().enumerate() {
            assert!(!names[i + 1..].contains(name), "{names:?}");
        }
        let long = "x".repeat(300);
        assert_ne!(
            sanitize_username(&long),
            sanitize_username(&format!("{long}y"))
        );
        assert!(sanitize_username(&long).len() < 100);
    }

    #[test]
    fn windows_device_names_are_avoided() {
        for name in ["con", "NUL", "Com1", "LPT9"] {
            assert_ne!(sanitize_username(name), name);
        }
        assert_eq!(sanitize_username("COMO"), "COMO");
        assert_eq!(sanitize_username("CONTE"), "CONTE");
    }

    #[test]
    fn write_atomic_creates_dirs_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = receipt_path(dir.path(), "BA000123", DAY);
        write_atomic(&path, b"%PDF-1 primo, piu lungo").unwrap();
        write_atomic(&path, b"%PDF-2").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"%PDF-2");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn write_atomic_failure_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("occupato");
        fs::create_dir_all(target.join("figlio")).unwrap();
        write_atomic(&target, b"x").unwrap_err();
        assert!(target.join("figlio").is_dir());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(
            write_atomic(Path::new(".."), b"x").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
}
