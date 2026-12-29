//! Tabelle ufficiali: luoghi, documenti e corrispondenze con altri codici.

mod belfiore;
mod csv;
mod states;

use std::collections::HashMap;
use std::sync::OnceLock;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::ITALY;
use crate::guest::PlaceCode;
use crate::record::parse_italian_date;
use crate::text::{match_key, search_key};
use belfiore::AnprRecord;
use csv::Csv;

const COMUNI_CSV: &str = include_str!("../../data/comuni.csv");
const STATI_CSV: &str = include_str!("../../data/stati.csv");
const DOCUMENTI_CSV: &str = include_str!("../../data/documenti.csv");

/// Valore della colonna Provincia per gli stati.
const STATE_PROVINCE: &str = "ES";
/// Documenti proposti per primi.
const COMMON_DOCUMENTS: [&str; 4] = ["IDELE", "IDENT", "PASOR", "PATEN"];

/// Errore nella lettura di una tabella CSV.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TableError {
    #[error("tabella vuota")]
    Empty,
    #[error("colonna mancante: {0}")]
    MissingColumn(&'static str),
    #[error("riga {line} non valida")]
    Row { line: usize },
    #[error("la tabella degli stati non contiene l'Italia")]
    MissingItaly,
}

/// Comune italiano o stato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceKind {
    Comune,
    State,
}

/// Luogo della tabella ufficiale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub code: PlaceCode,
    pub name: String,
    /// Sigla della provincia; `ES` per gli stati.
    pub province: String,
    /// Data di fine validità, assente se attivo. Per i comuni soppressi da
    /// tempo la tabella ufficiale riporta spesso 31/12/1983.
    pub end_validity: Option<Date>,
    pub kind: PlaceKind,
}

impl Place {
    /// Non ancora cessato alla data. La tabella non riporta la data di inizio.
    pub fn is_valid_on(&self, date: Date) -> bool {
        self.end_validity.is_none_or(|end| date <= end)
    }
}

/// Tipo di documento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocType {
    pub code: String,
    pub description: String,
}

/// Forme precalcolate del nome per la ricerca.
#[derive(Debug)]
struct SearchKeys {
    /// Parole separate da spazi.
    words: String,
    /// Senza spazi, così `laquila` trova `L'AQUILA`.
    compact: String,
}

/// Tabelle con gli indici di ricerca.
#[derive(Debug, Default)]
pub struct Tables {
    places: Vec<Place>,
    /// Parallelo a `places`.
    keys: Vec<SearchKeys>,
    by_code: HashMap<String, usize>,
    /// Comuni per chiave del nome.
    comuni_by_name: HashMap<String, Vec<usize>>,
    documents: Vec<DocType>,
}

impl Tables {
    /// Tabelle ufficiali incorporate nell'eseguibile, lette al primo uso.
    pub fn embedded() -> &'static Tables {
        static TABLES: OnceLock<Tables> = OnceLock::new();
        // I CSV sono incorporati e verificati dai test: l'errore non può verificarsi.
        TABLES.get_or_init(|| {
            Tables::from_csv(COMUNI_CSV, STATI_CSV, DOCUMENTI_CSV).unwrap_or_default()
        })
    }

    /// Legge le tabelle dal portale (separatore `,`) o dal web service (`;`).
    ///
    /// Il tipo di luogo si ricava dalla provincia (`ES` = stato): la tabella
    /// unica `Luoghi` del web service si può passare per entrambi gli argomenti,
    /// perché i codici ripetuti sono ignorati.
    pub fn from_csv(comuni: &str, stati: &str, documenti: &str) -> Result<Tables, TableError> {
        let mut tables = Tables::default();
        tables.load_places(comuni)?;
        tables.load_places(stati)?;
        if tables.place(ITALY).is_none() {
            return Err(TableError::MissingItaly);
        }
        // Uno scaricamento troncato non deve sostituire la tabella dei comuni.
        if tables.comuni_by_name.is_empty() {
            return Err(TableError::Empty);
        }

        let csv = Csv::new(documenti)?;
        let (code, description) = (csv.column("Codice")?, csv.column("Descrizione")?);
        for row in csv {
            let (_, fields) = row?;
            tables.documents.push(DocType {
                code: fields[code].trim().to_owned(),
                description: fields[description].trim().to_owned(),
            });
        }
        if tables.documents.is_empty() {
            return Err(TableError::Empty);
        }
        // Ordinamento stabile: gli altri restano nell'ordine ufficiale.
        tables.documents.sort_by_key(|d| {
            COMMON_DOCUMENTS
                .iter()
                .position(|c| *c == d.code)
                .unwrap_or(COMMON_DOCUMENTS.len())
        });
        Ok(tables)
    }

    fn load_places(&mut self, text: &str) -> Result<(), TableError> {
        let csv = Csv::new(text)?;
        let code_col = csv.column("Codice")?;
        let name_col = csv.column("Descrizione")?;
        let province_col = csv.column("Provincia")?;
        let end_col = csv.column("DataFineVal")?;
        for row in csv {
            let (line, fields) = row?;
            let code =
                PlaceCode::new(fields[code_col].trim()).map_err(|_| TableError::Row { line })?;
            if self.by_code.contains_key(code.as_str()) {
                continue;
            }
            let name = fields[name_col].trim().to_owned();
            let province = fields[province_col].trim().to_owned();
            let end_validity = match fields[end_col].split_whitespace().next() {
                None => None,
                Some(day) => Some(
                    parse_italian_date(day)
                        .or_else(|| day.get(..10)?.parse().ok())
                        .ok_or(TableError::Row { line })?,
                ),
            };
            let kind = if province == STATE_PROVINCE {
                PlaceKind::State
            } else {
                PlaceKind::Comune
            };

            let index = self.places.len();
            self.by_code.insert(code.as_str().to_owned(), index);
            if kind == PlaceKind::Comune {
                self.comuni_by_name
                    .entry(match_key(&name))
                    .or_default()
                    .push(index);
            }
            let words = search_key(&name);
            self.keys.push(SearchKeys {
                compact: words.replace(' ', ""),
                words,
            });
            self.places.push(Place {
                code,
                name,
                province,
                end_validity,
                kind,
            });
        }
        Ok(())
    }

    /// Cerca per nome ignorando maiuscole, accenti, apostrofi e spazi.
    ///
    /// Ordine: nome esatto, inizio del nome, inizio di una parola, sottostringa;
    /// a parità, prima gli attivi e poi in ordine alfabetico. Con `valid_on` sono
    /// esclusi i luoghi cessati prima di quella data.
    pub fn search_places(
        &self,
        query: &str,
        kind: Option<PlaceKind>,
        valid_on: Option<Date>,
        limit: usize,
    ) -> Vec<&Place> {
        let query = search_key(query);
        if query.is_empty() {
            return Vec::new();
        }
        let compact = query.replace(' ', "");
        let mut hits: Vec<_> = self
            .places
            .iter()
            .zip(&self.keys)
            .filter(|(p, _)| {
                kind.is_none_or(|k| p.kind == k) && valid_on.is_none_or(|d| p.is_valid_on(d))
            })
            .filter_map(|(place, key)| {
                let rank = match key.compact.find(&compact) {
                    Some(0) if key.compact.len() == compact.len() => 0,
                    Some(0) => 1,
                    Some(_) if starts_a_word(&key.words, &query) => 2,
                    Some(_) => 3,
                    None => return None,
                };
                Some((
                    (rank, place.end_validity.is_some(), &key.words, &place.code),
                    place,
                ))
            })
            .collect();
        hits.sort_unstable_by_key(|(sort_key, _)| *sort_key);
        hits.into_iter()
            .take(limit)
            .map(|(_, place)| place)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn all_places(&self) -> &[Place] {
        &self.places
    }

    /// Luogo con il codice dato.
    pub fn place(&self, code: &str) -> Option<&Place> {
        self.by_code.get(code).map(|&i| &self.places[i])
    }

    /// Tipi di documento, i più comuni per primi.
    pub fn document_types(&self) -> &[DocType] {
        &self.documents
    }

    /// Comune Alloggiati per il codice Belfiore di chi è nato in `birth`.
    ///
    /// Parte dalla denominazione ANPR valida alla data; se Alloggiati non la
    /// conosce in quella provincia prova le altre denominazioni storiche dello
    /// stesso codice, poi il codice ISTAT. `None` se il codice è ignoto, già
    /// cessato alla nascita o senza corrispondenza certa.
    pub fn comune_by_belfiore(&self, belfiore: &str, birth: Date) -> Option<&Place> {
        let records = belfiore::records_for(&belfiore.trim().to_ascii_uppercase(), birth);
        let valid = |p: &Place| p.is_valid_on(birth);
        records
            .iter()
            .find_map(|r| self.comune_by_name(r, birth, valid))
            .or_else(|| {
                records
                    .iter()
                    .find_map(|r| self.comune_by_istat(r).filter(|p| valid(p)))
            })
            // Le date di cessazione delle due fonti possono differire.
            .or_else(|| {
                records
                    .iter()
                    .find_map(|r| self.comune_by_name(r, birth, |_| true))
            })
            .or_else(|| records.iter().find_map(|r| self.comune_by_istat(r)))
    }

    /// Comune con stesso nome e provincia. Fra gli omonimi (comune soppresso e
    /// poi ricostituito) preferisce lo stesso codice ISTAT, poi il primo a cessare.
    fn comune_by_name(
        &self,
        record: &AnprRecord,
        birth: Date,
        accept: impl Fn(&Place) -> bool,
    ) -> Option<&Place> {
        self.comuni_by_name
            .get(&match_key(&record.name))?
            .iter()
            .map(|&i| &self.places[i])
            .filter(|p| p.province == record.province && accept(p))
            .min_by_key(|p| {
                (
                    !p.is_valid_on(birth),
                    p.code.as_str()[3..] != record.istat,
                    p.end_validity.unwrap_or(Date::MAX),
                )
            })
    }

    /// Il codice Alloggiati è `4` + regione (2) + ISTAT (6). Serve per le grafie
    /// diverse (`REGGIO DI CALABRIA` / `REGGIO CALABRIA`); poiché i codici cessati
    /// possono essere stati riassegnati, la prima parola deve coincidere.
    fn comune_by_istat(&self, record: &AnprRecord) -> Option<&Place> {
        let name = search_key(&record.name);
        let first_word = name.split(' ').next();
        self.places.iter().zip(&self.keys).find_map(|(place, key)| {
            (place.kind == PlaceKind::Comune
                && place.code.as_str()[3..] == record.istat
                && place.province == record.province
                && key.words.split(' ').next() == first_word)
                .then_some(place)
        })
    }

    /// Stato per codice alpha-3 ISO 3166 o MRZ ICAO 9303 (`D`, `GBN`, `RKS`…).
    /// Il riempitivo `<` è ignorato. `XXA` corrisponde ad APOLIDE; rifugiati
    /// (`XXB`, `XXC`) e organizzazioni non hanno corrispondenza.
    pub fn state_by_iso3(&self, iso3: &str) -> Option<&Place> {
        let code = iso3
            .trim_matches(|c: char| c == '<' || c.is_whitespace())
            .to_ascii_uppercase();
        if code == states::STATELESS.0 {
            return self.place(states::STATELESS.1);
        }
        let iso = states::MRZ_ALIASES
            .iter()
            .find_map(|(alias, iso)| (*alias == code).then_some(*iso))
            .unwrap_or(&code);
        let row = states::ISO3
            .binary_search_by_key(&iso, |(key, ..)| *key)
            .ok()?;
        self.place(states::ISO3[row].1)
    }

    /// Stato per codice Belfiore `Z###` del codice fiscale.
    pub fn state_by_belfiore(&self, z_code: &str) -> Option<&Place> {
        let code = z_code.trim().to_ascii_uppercase();
        let row = states::BELFIORE
            .binary_search_by_key(&code.as_str(), |(z, _)| *z)
            .ok()?;
        self.state_by_iso3(states::BELFIORE[row].1)
    }
}

fn starts_a_word(words: &str, query: &str) -> bool {
    words
        .match_indices(query)
        .any(|(i, _)| i == 0 || words.as_bytes()[i - 1] == b' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn t() -> &'static Tables {
        Tables::embedded()
    }

    fn belfiore(code: &str, birth: Date) -> Option<(&'static str, &'static str, &'static str)> {
        t().comune_by_belfiore(code, birth)
            .map(|p| (p.code.as_str(), p.name.as_str(), p.province.as_str()))
    }

    fn names(places: &[&Place]) -> Vec<String> {
        places
            .iter()
            .map(|p| format!("{} {}", p.name, p.province))
            .collect()
    }

    #[test]
    fn embedded_tables_are_complete() {
        let parsed = Tables::from_csv(COMUNI_CSV, STATI_CSV, DOCUMENTI_CSV).unwrap();
        let count = |kind| parsed.places.iter().filter(|p| p.kind == kind).count();
        assert_eq!(count(PlaceKind::Comune), 11294);
        assert_eq!(count(PlaceKind::State), 236);
        assert_eq!(parsed.documents.len(), 95);
        assert_eq!(
            parsed
                .places
                .iter()
                .filter(|p| p.end_validity.is_some())
                .count(),
            3400
        );
        let cerreto = t().place("403015699").unwrap();
        assert_eq!(cerreto.end_validity, Some(date(1992, 3, 5)));
        assert!(cerreto.is_valid_on(date(1992, 3, 5)) && !cerreto.is_valid_on(date(1992, 3, 6)));
    }

    #[test]
    fn guest_types_match_the_official_table() {
        let csv = include_str!("../../data/tipi_alloggiato.csv");
        for line in csv.lines().skip(1) {
            let (code, label) = line.split_once(',').unwrap();
            let guest_type = crate::GuestType::from_code(code.parse().unwrap()).unwrap();
            assert_eq!(guest_type.label().to_uppercase(), label);
        }
        assert_eq!(csv.lines().count(), 6);
    }

    #[test]
    fn common_documents_come_first() {
        let codes: Vec<_> = t()
            .document_types()
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        assert_eq!(codes[..5], ["IDELE", "IDENT", "PASOR", "PATEN", "CIDIP"]);
        assert!(codes.iter().all(|c| c.len() == 5));
    }

    #[test]
    fn from_csv_accepts_web_service_format() {
        let luoghi = "Codice;Descrizione;Provincia;DataFineVal\r\n\
                      100000100;ITALIA;ES;\r\n\
                      412058091;ROMA;RM;\r\n\
                      403015699;ABBADIA CERRETO;MI;05/03/1992 00:00:00\r\n";
        let tables = Tables::from_csv(luoghi, luoghi, "Codice;Descrizione\nIDENT;CARTA\n").unwrap();
        assert_eq!(tables.places.len(), 3);
        assert_eq!(tables.place("100000100").unwrap().kind, PlaceKind::State);
        assert_eq!(
            tables.place("403015699").unwrap().end_validity,
            Some(date(1992, 3, 5))
        );
    }

    #[test]
    fn from_csv_errors() {
        let docs = "Codice,Descrizione\nIDENT,X\n";
        let err = |comuni: &str| Tables::from_csv(comuni, STATI_CSV, docs).unwrap_err();
        assert_eq!(err(""), TableError::Empty);
        assert_eq!(
            err("Codice,Descrizione\n"),
            TableError::MissingColumn("Provincia")
        );
        let head = "Codice,Descrizione,Provincia,DataFineVal\n";
        assert_eq!(
            err(&format!("{head}12,ROMA,RM,\n")),
            TableError::Row { line: 2 }
        );
        assert_eq!(
            err(&format!("{head}412058091,ROMA,RM,ieri\n")),
            TableError::Row { line: 2 }
        );
        assert_eq!(
            Tables::from_csv(head, head, docs).unwrap_err(),
            TableError::MissingItaly
        );
        assert_eq!(err(head), TableError::Empty);
    }

    #[test]
    fn search_ignores_accents_apostrophes_and_case() {
        for query in ["cantù", "CANTU'", " cantu "] {
            assert_eq!(
                names(&t().search_places(query, None, None, 1)),
                ["CANTU' CO"],
                "{query}"
            );
        }
        for query in ["l'aquila", "laquila", "L AQUILA", "l’aquila"] {
            assert_eq!(
                names(&t().search_places(query, None, None, 1)),
                ["L'AQUILA AQ"],
                "{query}"
            );
        }
        assert!(t().search_places(" ' ", None, None, 10).is_empty());
        assert!(t().search_places("zzzz", None, None, 10).is_empty());
    }

    #[test]
    fn search_ranking_and_filters() {
        let comune = Some(PlaceKind::Comune);
        let roma = t().search_places("roma", None, None, 500);
        assert_eq!(roma[0].code.as_str(), "412058091");
        let first_inner = roma
            .iter()
            .position(|p| !p.name.starts_with("ROMA"))
            .unwrap();
        assert!(
            roma[first_inner..]
                .iter()
                .all(|p| !p.name.starts_with("ROMA"))
        );
        assert!(roma.iter().any(|p| p.name == "ROMANIA"));
        assert!(
            t().search_places("roma", comune, None, 500)
                .iter()
                .all(|p| p.name != "ROMANIA")
        );

        // Omonimi attivi in province diverse.
        let castro = t().search_places("castro", comune, Some(date(2026, 1, 1)), 2);
        assert_eq!(names(&castro), ["CASTRO BG", "CASTRO LE"]);
        // Attivi prima dei cessati; i cessati spariscono con la data.
        let cerreto = t().search_places("abbadia cerreto", None, None, 5);
        assert_eq!(
            names(&cerreto),
            ["ABBADIA CERRETO LO", "ABBADIA CERRETO MI"]
        );
        let now = t().search_places("abbadia cerreto", None, Some(date(2000, 1, 1)), 5);
        assert_eq!(names(&now), ["ABBADIA CERRETO LO"]);
    }

    #[test]
    fn search_is_fast_enough_for_autocomplete() {
        t();
        let start = std::time::Instant::now();
        for query in ["r", "san", "san gio", "milano", "x"]
            .iter()
            .cycle()
            .take(100)
        {
            t().search_places(query, None, None, 20);
        }
        let average = start.elapsed() / 100;
        println!("ricerca media: {average:?}");
        assert!(average.as_millis() < 50, "{average:?}");
    }

    #[test]
    fn belfiore_of_large_cities() {
        let birth = date(1980, 6, 15);
        assert_eq!(belfiore("H501", birth), Some(("412058091", "ROMA", "RM")));
        assert_eq!(belfiore("f205", birth), Some(("403015146", "MILANO", "MI")));
        assert_eq!(belfiore("F839", birth), Some(("415063049", "NAPOLI", "NA")));
        assert_eq!(belfiore("Z404", birth), None);
        assert_eq!(belfiore("", birth), None);
    }

    #[test]
    fn belfiore_follows_history() {
        // Cambio di provincia (MI → LO).
        assert_eq!(belfiore("A004", date(1980, 1, 1)).unwrap().0, "403015699");
        assert_eq!(belfiore("A004", date(2000, 1, 1)).unwrap().0, "403098001");
        // Fra le date di passaggio delle due fonti (05/03 e 15/04/1992).
        assert_eq!(belfiore("A004", date(1992, 3, 20)).unwrap().0, "403098001");
        // Comune soppresso: Abbadia Alpina.
        assert_eq!(belfiore("A003", date(1920, 1, 1)).unwrap().0, "401001501");
        assert_eq!(belfiore("A003", date(1980, 1, 1)), None);
        // Fusione con stesso nome: Montalcino.
        assert_eq!(belfiore("F402", date(1980, 1, 1)).unwrap().0, "409052014");
        assert_eq!(belfiore("M378", date(2018, 1, 1)).unwrap().0, "409052037");
        // Province sarde: nella tabella Alloggiati restano quelle precedenti.
        assert_eq!(
            belfiore("G015", date(2010, 1, 1)),
            Some(("420090047", "OLBIA", "SS"))
        );
        assert_eq!(
            belfiore("G015", date(2026, 3, 1)),
            Some(("420090047", "OLBIA", "SS"))
        );
        // Omonimo: San Teodoro in Sardegna, non a Messina.
        assert_eq!(belfiore("I329", date(2026, 3, 1)).unwrap().2, "NU");
    }

    #[test]
    fn belfiore_spelling_differences() {
        let birth = date(1980, 1, 1);
        assert_eq!(belfiore("H224", birth).unwrap().1, "REGGIO CALABRIA");
        assert_eq!(belfiore("H223", birth).unwrap().1, "REGGIO EMILIA");
        assert_eq!(belfiore("L262", birth).unwrap().1, "TORRE DEI NEGRI");
        assert_eq!(belfiore("D383", birth).unwrap().2, "TS");
        // Codice ISTAT riassegnato (Versciaco / Savignano): nessuna risposta errata.
        assert_eq!(belfiore("L790", date(1925, 1, 1)), None);
    }

    /// Copertura del passaggio Belfiore → Alloggiati sull'intero archivio ANPR.
    #[test]
    fn belfiore_coverage() {
        let forever = date(9999, 12, 31);
        let today = date(2026, 12, 29);
        let (mut active, mut mapped, mut istat_equal) = (0, 0, 0);
        let (mut historical, mut historical_mapped) = (0, 0);
        let mut missing = Vec::new();
        let mut renamed = Vec::new();
        for (code, records) in belfiore::index() {
            for r in records {
                let is_active = r.to == forever;
                let place = t().comune_by_belfiore(code, if is_active { today } else { r.to });
                if is_active {
                    active += 1;
                    match place {
                        Some(p) => {
                            mapped += 1;
                            assert!(p.is_valid_on(today), "{code} {}", r.name);
                            if match_key(&p.name) != match_key(&r.name)
                                && p.code.as_str()[3..] != r.istat
                            {
                                renamed.push(format!("{code} {} -> {}", r.name, p.name));
                            }
                            istat_equal += usize::from(p.code.as_str()[3..] == r.istat);
                        }
                        None => missing.push(format!("{code} {}", r.name)),
                    }
                } else {
                    historical += 1;
                    historical_mapped += usize::from(place.is_some());
                }
            }
        }
        let percent = |a: usize, b: usize| 100.0 * a as f64 / b as f64;
        println!(
            "attivi: {mapped}/{active} = {:.2}% (stesso ISTAT {istat_equal}); \
             periodi storici: {historical_mapped}/{historical} = {:.2}%; senza codice: {missing:?}",
            percent(mapped, active),
            percent(historical_mapped, historical),
        );
        println!("nome e ISTAT diversi: {renamed:?}");
        assert!(active > 7_800);
        assert!(percent(mapped, active) > 99.0);
        assert!(percent(historical_mapped, historical) > 95.0);
    }

    #[test]
    fn iso3_table_is_sorted_and_matches_official_names() {
        assert!(states::ISO3.is_sorted_by(|a, b| a.0 < b.0));
        for (iso, code, name) in states::ISO3 {
            let place = t().state_by_iso3(iso).unwrap_or_else(|| panic!("{iso}"));
            assert_eq!(
                (place.code.as_str(), place.name.as_str()),
                (*code, *name),
                "{iso}"
            );
            assert_eq!(place.kind, PlaceKind::State);
            assert!(place.end_validity.is_none(), "{iso} cessato");
        }
        // Coperti tutti gli stati attivi.
        let mut covered: Vec<_> = states::ISO3.iter().map(|r| r.1).collect();
        covered.push(states::STATELESS.1);
        covered.sort_unstable();
        assert!(
            covered.is_sorted_by(|a, b| a < b),
            "codice Alloggiati ripetuto"
        );
        let uncovered: Vec<_> = t()
            .places
            .iter()
            .filter(|p| p.kind == PlaceKind::State && p.end_validity.is_none())
            .filter(|p| covered.binary_search(&p.code.as_str()).is_err())
            .collect();
        assert!(uncovered.is_empty(), "{uncovered:?}");
    }

    #[test]
    fn iso3_required_countries_and_mrz_codes() {
        let required = "AUT BEL BGR HRV CYP CZE DNK EST FIN FRA DEU GRC HUN IRL ITA LVA LTU LUX \
                        MLT NLD POL PRT ROU SVK SVN ESP SWE ISL LIE NOR CHE GBR USA CAN CHN JPN \
                        IND BRA ARG AUS RUS UKR TUR MAR EGY ALB";
        for iso in required.split_whitespace() {
            assert!(t().state_by_iso3(iso).is_some(), "{iso}");
        }
        let name = |iso: &str| t().state_by_iso3(iso).map(|p| p.name.as_str());
        assert_eq!(name("ITA"), Some("ITALIA"));
        assert_eq!(name("D"), Some("GERMANIA"));
        assert_eq!(name("D<<"), Some("GERMANIA"));
        assert_eq!(name("gbn"), Some("REGNO UNITO"));
        assert_eq!(name("RKS"), Some("KOSOVO"));
        assert_eq!(name("XXA"), Some("APOLIDE"));
        assert_eq!(name("MKD"), Some("MACEDONIA DEL NORD"));
        assert_eq!(name("COG"), Some("CONGO"));
        assert_eq!(name("COD"), Some("REPUBBLICA DEMOCRATICA DEL CONGO"));
        assert_eq!(name("XXB"), None);
        assert_eq!(name(""), None);
        for (alias, _) in states::MRZ_ALIASES {
            assert!(name(alias).is_some(), "{alias}");
        }
    }

    #[test]
    fn foreign_belfiore_codes() {
        assert!(states::BELFIORE.is_sorted_by(|a, b| a.0 < b.0));
        for (z, iso) in states::BELFIORE {
            assert!(z.starts_with('Z') && belfiore::is_belfiore(z));
            assert_eq!(t().state_by_belfiore(z), t().state_by_iso3(iso), "{z}");
            assert!(t().state_by_belfiore(z).is_some(), "{z}");
        }
        let name = |z: &str| t().state_by_belfiore(z).map(|p| p.name.as_str());
        assert_eq!(name("Z404"), Some("STATI UNITI D'AMERICA"));
        assert_eq!(name("z112"), Some("GERMANIA"));
        assert_eq!(name("Z100"), Some("ALBANIA"));
        assert_eq!(name("Z330"), Some("MAROCCO"));
        assert_eq!(name("Z129"), Some("ROMANIA"));
        assert_eq!(name("Z999"), None);
        assert_eq!(name("H501"), None);
    }
}
