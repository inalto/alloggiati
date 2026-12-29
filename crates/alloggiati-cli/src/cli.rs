//! Argomenti della riga di comando.

use std::path::PathBuf;

use alloggiati_domain::PlaceKind;
use alloggiati_store::AccountKind;
use clap::{Arg, ArgAction, Args, Command, CommandFactory, Parser, Subcommand, ValueEnum};
use jiff::civil::Date;

const EXIT_CODES: &str = "\
Codici di uscita:
  0   tutto a posto
  1   operazione non riuscita o incompleta (rete, servizio, dati non validi): si può riprovare
  2   credenziali mancanti o rifiutate: vanno corrette prima di riprovare
  64  argomenti non validi";

/// Strumenti per Alloggiati Web (Polizia di Stato): ricevute, account, tabelle, controlli.
#[derive(Debug, Parser)]
#[command(name = "alloggiati", version, after_help = EXIT_CODES)]
pub struct Cli {
    /// Cartella dei dati [predefinita: la stessa dell'app desktop]
    #[arg(long, global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Action,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Scarica le ricevute mancanti degli ultimi 30 giorni, per tutti gli account
    Sync(SyncArgs),
    /// Verifica che il servizio accetti le credenziali salvate
    LoginCheck {
        /// Nome utente o id [predefinito: tutti gli account]
        account: Option<String>,
    },
    /// Gestisce gli account
    #[command(subcommand)]
    Accounts(AccountsAction),
    /// Consulta le tabelle ufficiali di comuni e stati
    #[command(subcommand)]
    Tables(TablesAction),
    /// Controlla file di schedine
    #[command(subcommand)]
    Record(RecordAction),
    /// Legge un documento da una foto e stampa i dati in JSON, senza usare il cloud
    Scan(ScanArgs),
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Mostra anche le notifiche del sistema operativo
    #[cfg(feature = "desktop-notifications")]
    #[arg(long)]
    pub notify: bool,
}

#[derive(Debug, Subcommand)]
pub enum AccountsAction {
    /// Elenca gli account
    List,
    /// Aggiunge un account o, se il nome utente esiste già, ne aggiorna le credenziali
    ///
    /// Password e WSKEY si leggono dalle variabili ALLOGGIATI_PASSWORD e
    /// ALLOGGIATI_WSKEY; quelle non impostate vengono chieste senza mostrarle.
    /// Finiscono nel portachiavi del sistema operativo.
    Add(AddArgs),
    /// Elimina un account con i suoi arrivi e le credenziali; i PDF restano
    Remove {
        /// Nome utente o id
        account: String,
        /// Non chiede conferma
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// Nome utente di Alloggiati Web
    pub username: String,
    /// Nome da mostrare [predefinito: il nome utente]
    #[arg(long, value_name = "NOME")]
    pub label: Option<String>,
    /// Tipo di utenza [predefinito: singola]
    #[arg(long, value_enum, value_name = "TIPO")]
    pub kind: Option<KindArg>,
    /// Id dell'appartamento predefinito, solo per utenze "appartamenti"
    #[arg(long, value_name = "ID")]
    pub apartment: Option<i32>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum KindArg {
    /// Una sola struttura
    Singola,
    /// Gestione appartamenti
    Appartamenti,
}

impl From<KindArg> for AccountKind {
    fn from(kind: KindArg) -> Self {
        match kind {
            KindArg::Singola => Self::Single,
            KindArg::Appartamenti => Self::Apartments,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum TablesAction {
    /// Cerca comuni e stati per nome, ignorando accenti e maiuscole
    Search(SearchArgs),
}

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Testo da cercare
    #[arg(required = true, value_name = "TESTO")]
    pub text: Vec<String>,
    /// Solo comuni o solo stati
    #[arg(long, value_enum, value_name = "TIPO")]
    pub kind: Option<PlaceKindArg>,
    /// Esclude i luoghi già cessati a questa data (es. quella di nascita)
    #[arg(long, value_name = "AAAA-MM-GG")]
    pub valid_on: Option<Date>,
    /// Numero massimo di risultati
    #[arg(
        long,
        default_value_t = 20,
        value_name = "N",
        hide_default_value = true
    )]
    pub limit: usize,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PlaceKindArg {
    Comune,
    Stato,
}

impl From<PlaceKindArg> for PlaceKind {
    fn from(kind: PlaceKindArg) -> Self {
        match kind {
            PlaceKindArg::Comune => Self::Comune,
            PlaceKindArg::Stato => Self::State,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum RecordAction {
    /// Controlla un file di schedine da 168 caratteri, senza inviare nulla
    Check {
        /// File di testo con una schedina per riga
        file: PathBuf,
        /// Data rispetto a cui l'arrivo deve essere oggi o ieri [predefinita: oggi in Italia]
        #[arg(long, value_name = "AAAA-MM-GG")]
        today: Option<Date>,
    },
}

#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Foto JPEG, PNG o WebP
    pub image: PathBuf,
    /// Stampa i dati già convertiti nei codici ufficiali della schedina
    #[arg(long)]
    pub guest: bool,
    /// Scarica i modelli OCR se mancano (circa 12 MB)
    #[arg(long)]
    pub download_models: bool,
    /// Cartella dei modelli OCR [predefinita: quella dell'app]
    #[arg(long, value_name = "DIR")]
    pub models_dir: Option<PathBuf>,
    /// Usa anche il modello Ollama delle impostazioni per i campi mancanti
    #[arg(long)]
    pub ollama: bool,
}

/// Comando completo con l'aiuto in italiano.
pub fn command() -> Command {
    localize(
        Cli::command().arg(
            Arg::new("versione")
                .short('V')
                .long("version")
                .action(ArgAction::Version)
                .help("Mostra la versione"),
        ),
    )
    .disable_version_flag(true)
}

/// clap non traduce titoli e voci predefinite: si sostituiscono in ogni sottocomando.
fn localize(command: Command) -> Command {
    let mut template = String::from("{about-with-newline}\nUso: {usage}\n");
    if command.has_subcommands() {
        template.push_str("\nComandi:\n{subcommands}\n");
    }
    if command.get_positionals().next().is_some() {
        template.push_str("\nArgomenti:\n{positionals}\n");
    }
    template.push_str("\nOpzioni:\n{options}{after-help}");
    command
        .help_template(template)
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .arg(
            Arg::new("aiuto")
                .short('h')
                .long("help")
                .action(ArgAction::Help)
                .help("Mostra questo aiuto"),
        )
        .mut_subcommands(localize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_is_consistent() {
        command().debug_assert();
    }
}
