//! Il binario vero, solo con comandi che non toccano rete né portachiavi.

use std::fs;

use assert_cmd::Command;
use predicates::{prelude::*, str::contains};
use tempfile::TempDir;

/// Comando con una cartella dei dati temporanea.
fn alloggiati(dir: &TempDir) -> Command {
    let mut command = Command::cargo_bin("alloggiati").unwrap();
    command
        .env_remove("ALLOGGIATI_PASSWORD")
        .env_remove("ALLOGGIATI_WSKEY")
        .arg("--data-dir")
        .arg(dir.path());
    command
}

fn temp() -> TempDir {
    tempfile::tempdir().unwrap()
}

fn row(kind: &str, document: &str) -> String {
    format!(
        "{kind}29/12/202603{:<50}{:<30}101/05/1980412058091RM100000100100000100{document:<34}",
        "ROSSI", "MARIO"
    )
}

fn family() -> String {
    let document = format!("IDELE{:<20}412058091", "CA00000AA");
    [row("17", &document), row("19", "")].join("\r\n")
}

#[test]
fn help_is_in_italian_and_lists_commands_and_exit_codes() {
    let dir = temp();
    let mut expected = contains("Codici di uscita")
        .and(contains("Uso: alloggiati"))
        .boxed();
    for command in [
        "sync",
        "login-check",
        "accounts",
        "tables",
        "record",
        "scan",
    ] {
        expected = expected.and(contains(command)).boxed();
    }
    alloggiati(&dir)
        .arg("--help")
        .assert()
        .success()
        .stdout(expected);
    alloggiati(&dir)
        .args(["accounts", "add", "--help"])
        .assert()
        .success()
        .stdout(contains("ALLOGGIATI_WSKEY").and(contains("Usage").not()));
    alloggiati(&dir)
        .arg("--version")
        .assert()
        .success()
        .stdout(contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn wrong_arguments_are_not_confused_with_credentials() {
    let dir = temp();
    alloggiati(&dir).arg("inesistente").assert().code(64);
    alloggiati(&dir).assert().code(64);
}

#[test]
fn tables_search() {
    let dir = temp();
    alloggiati(&dir)
        .args(["tables", "search", "roma", "--limit", "1"])
        .assert()
        .success()
        .stdout("412058091  comune  ROMA (RM)\n")
        .stderr(contains("--limit"));
    alloggiati(&dir)
        .args(["tables", "search", "italia", "--kind", "stato"])
        .assert()
        .success()
        .stdout(contains("100000100  stato   ITALIA\n"));
    // Abbadia Alpina è cessata nel 1983.
    alloggiati(&dir)
        .args(["tables", "search", "abbadia", "alpina"])
        .assert()
        .stdout(contains("[cessato il 31/12/1983]"));
    alloggiati(&dir)
        .args([
            "tables",
            "search",
            "abbadia",
            "alpina",
            "--valid-on",
            "1990-01-01",
        ])
        .assert()
        .success()
        .stdout("")
        .stderr(contains("Nessun"));
}

#[test]
fn record_check_on_files() {
    let dir = temp();
    let file = dir.path().join("schedine.txt");
    let check = |text: &str, today: &str| {
        fs::write(&file, text).unwrap();
        alloggiati(&dir)
            .args(["record", "check"])
            .arg(&file)
            .args(["--today", today])
            .assert()
    };
    check(&family(), "2026-12-30")
        .success()
        .stdout("Schedine valide: 2\n")
        .stderr("");
    // Arrivo troppo vecchio; nessun dato personale nell'output.
    check(&family(), "2026-12-31").code(1).stdout(
        contains("riga 1: la data di arrivo")
            .and(contains("riga 2: "))
            .and(contains("da correggere: 2"))
            .and(contains("ROSSI").not()),
    );
    check(&family()[..100], "2026-12-29")
        .code(1)
        .stdout(contains(
            "riga 1: la riga deve essere di 168 caratteri, trovati 100",
        ));
    check("", "2026-12-29")
        .code(1)
        .stderr(contains("non contiene schedine"));
    alloggiati(&dir)
        .args(["record", "check", "manca.txt"])
        .assert()
        .code(1)
        .stderr(contains("manca.txt"));
}

#[test]
fn without_accounts() {
    let dir = temp();
    alloggiati(&dir)
        .args(["accounts", "list"])
        .assert()
        .success()
        .stdout("");
    assert!(dir.path().join("alloggiati.db").is_file());
    for command in ["sync", "login-check"] {
        alloggiati(&dir)
            .arg(command)
            .assert()
            .code(1)
            .stderr(contains("nessun account"));
    }
}

#[test]
fn scan_explains_what_is_missing() {
    let dir = temp();
    alloggiati(&dir)
        .args(["scan", "manca.jpg"])
        .assert()
        .code(1)
        .stderr(contains("manca.jpg"));
    let image = dir.path().join("foto.jpg");
    fs::write(&image, b"finta").unwrap();
    alloggiati(&dir)
        .arg("scan")
        .arg(&image)
        .assert()
        .code(1)
        .stdout("")
        .stderr(contains("--download-models"));
}
