//! Parser della MRZ ICAO 9303: TD1 (3x30), TD2 (2x36), TD3 (2x44).

use std::ops::Range;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::confusion::{swap_alphanumeric, to_digit, to_letter, unique_repair};
use crate::types::SexGuess;

/// Formato della MRZ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MrzFormat {
    Td1,
    Td2,
    Td3,
}

/// Esito dei check digit dopo le eventuali riparazioni.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrzChecks {
    pub document_number: bool,
    pub birth_date: bool,
    pub expiry: bool,
    /// Solo TD3: controllo dei dati opzionali.
    pub optional: Option<bool>,
    pub composite: bool,
}

impl MrzChecks {
    pub fn all_valid(&self) -> bool {
        self.document_number
            && self.birth_date
            && self.expiry
            && self.composite
            && self.optional != Some(false)
    }

    fn count(&self) -> usize {
        [
            self.document_number,
            self.birth_date,
            self.expiry,
            self.composite,
        ]
        .iter()
        .filter(|ok| **ok)
        .count()
    }
}

/// Contenuto di una MRZ. I nomi e i codici di stato non sono protetti da check digit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mrz {
    pub format: MrzFormat,
    /// Uno o due caratteri, senza riempitivi (`P`, `C`, `ID`).
    pub document_code: String,
    pub issuing_state: String,
    pub surname: String,
    pub given_names: String,
    /// Il campo nomi è pieno: il nome potrebbe essere troncato.
    pub names_truncated: bool,
    pub document_number: String,
    /// Il numero letto non superava il controllo ed è stato corretto scegliendo tra confusioni
    /// OCR possibili. Il check digit torna, ma una correzione sbagliata può farlo tornare
    /// per caso: il numero va riletto dall'utente.
    pub document_number_inferred: bool,
    pub nationality: String,
    /// `None` se sconosciuta o non valida.
    pub birth_date: Option<Date>,
    pub sex: Option<SexGuess>,
    pub expiry: Option<Date>,
    pub optional_data: String,
    pub checks: MrzChecks,
    /// Almeno un carattere è stato corretto rispetto al testo letto.
    pub repaired: bool,
}

/// La struttura delle righe non è quella di una MRZ. I check digit errati non sono un
/// errore: vedi [`Mrz::checks`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MrzError {
    #[error("numero di righe MRZ non valido: {0} (attese 2 o 3)")]
    LineCount(usize),
    #[error("lunghezza della riga MRZ {line} non valida: {length} caratteri")]
    LineLength { line: usize, length: usize },
    #[error("carattere non ammesso nella MRZ: {0:?}")]
    InvalidCharacter(char),
}

/// Posizioni dei campi nel buffer con le righe concatenate.
struct Layout {
    format: MrzFormat,
    width: usize,
    names: Range<usize>,
    number: Range<usize>,
    birth: Range<usize>,
    sex: usize,
    expiry: Range<usize>,
    nationality: Range<usize>,
    optional: &'static [Range<usize>],
    optional_check: Option<usize>,
    composite: &'static [Range<usize>],
    composite_check: usize,
}

const TD1: Layout = Layout {
    format: MrzFormat::Td1,
    width: 30,
    names: 60..90,
    number: 5..14,
    birth: 30..36,
    sex: 37,
    expiry: 38..44,
    nationality: 45..48,
    optional: &[15..30, 48..59],
    optional_check: None,
    composite: &[5..30, 30..37, 38..45, 48..59],
    composite_check: 59,
};

#[allow(
    clippy::single_range_in_vec_init,
    reason = "è un elenco di intervalli con un solo elemento"
)]
const TD2: Layout = Layout {
    format: MrzFormat::Td2,
    width: 36,
    names: 5..36,
    number: 36..45,
    birth: 49..55,
    sex: 56,
    expiry: 57..63,
    nationality: 46..49,
    optional: &[64..71],
    optional_check: None,
    composite: &[36..46, 49..56, 57..71],
    composite_check: 71,
};

#[allow(
    clippy::single_range_in_vec_init,
    reason = "è un elenco di intervalli con un solo elemento"
)]
const TD3: Layout = Layout {
    format: MrzFormat::Td3,
    width: 44,
    names: 5..44,
    number: 44..53,
    birth: 57..63,
    sex: 64,
    expiry: 65..71,
    nationality: 54..57,
    optional: &[72..86],
    optional_check: Some(86),
    composite: &[44..54, 57..64, 65..87],
    composite_check: 87,
};

impl Layout {
    /// Il check digit segue sempre immediatamente il campo.
    fn number_check(&self) -> usize {
        self.number.end
    }
}

/// Righe concatenate secondo il [`Layout`]: gli accessi fuori limite danno `<`.
#[derive(Clone)]
struct Buffer(Vec<u8>);

impl Buffer {
    fn at(&self, i: usize) -> u8 {
        self.0.get(i).copied().unwrap_or(b'<')
    }

    fn slice(&self, r: &Range<usize>) -> &[u8] {
        self.0.get(r.clone()).unwrap_or_default()
    }

    fn map(&mut self, r: Range<usize>, f: impl Fn(u8) -> u8) {
        if let Some(part) = self.0.get_mut(r) {
            part.iter_mut().for_each(|c| *c = f(*c));
        }
    }

    fn write(&mut self, r: &Range<usize>, value: &[u8]) {
        if let Some(part) = self.0.get_mut(r.clone())
            && part.len() == value.len()
        {
            part.copy_from_slice(value);
        }
    }

    fn text(&self, r: &Range<usize>) -> String {
        clean(self.slice(r))
    }

    fn field_ok(&self, r: &Range<usize>) -> bool {
        verifies(self.slice(r), self.at(r.end))
    }

    fn composite_ok(&self, layout: &Layout) -> bool {
        let data: Vec<u8> = layout
            .composite
            .iter()
            .flat_map(|r| self.slice(r).iter().copied())
            .collect();
        verifies(&data, self.at(layout.composite_check))
    }
}

/// Testo di un campo: i riempitivi interni diventano spazi singoli.
fn clean(bytes: &[u8]) -> String {
    bytes
        .split(|c| *c == b'<')
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check digit ICAO 9303 (pesi 7-3-1, modulo 10).
fn check_digit(data: &[u8]) -> u8 {
    let sum: u32 = data
        .iter()
        .zip([7u32, 3, 1].into_iter().cycle())
        .map(|(&c, weight)| {
            let value = match c {
                b'0'..=b'9' => u32::from(c - b'0'),
                b'A'..=b'Z' => u32::from(c - b'A') + 10,
                _ => 0,
            };
            value * weight
        })
        .sum();
    // Il resto è < 10, la conversione non può fallire.
    b'0' + u8::try_from(sum % 10).unwrap_or(0)
}

fn verifies(data: &[u8], check: u8) -> bool {
    check == check_digit(data)
}

/// Analizza le righe di una MRZ già isolate. Il secolo è dedotto rispetto a oggi.
pub fn parse(lines: &[&str]) -> Result<Mrz, MrzError> {
    parse_at(lines, today())
}

/// Come [`parse`], con la data di riferimento esplicita.
pub fn parse_at(lines: &[&str], today: Date) -> Result<Mrz, MrzError> {
    let lines = lines
        .iter()
        .map(|line| {
            let line = normalize(line, b"<<");
            match line.chars().find(|c| !is_mrz_char(*c)) {
                Some(c) => Err(MrzError::InvalidCharacter(c)),
                None => Ok(line.into_bytes()),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let layout = match lines.as_slice() {
        [_, _, _] => &TD1,
        [first, _] if first.len() == TD2.width => &TD2,
        [_, _] => &TD3,
        other => return Err(MrzError::LineCount(other.len())),
    };
    for (i, line) in lines.iter().enumerate() {
        if line.len() != layout.width {
            return Err(MrzError::LineLength {
                line: i + 1,
                length: line.len(),
            });
        }
    }
    Ok(decode(layout, lines.concat(), today))
}

/// Cerca una MRZ in un testo OCR qualsiasi, tollerando spazi, righe estranee, riempitivi
/// persi o in eccesso e virgolette angolari al posto di `<`.
///
/// Restituisce il candidato migliore, solo se almeno due check digit lo confermano.
pub fn find_in_text(text: &str) -> Option<Mrz> {
    find_in_text_at(text, today())
}

/// Come [`find_in_text`], con la data di riferimento esplicita.
pub fn find_in_text_at(text: &str, today: Date) -> Option<Mrz> {
    let mut best: Option<(Score, Mrz)> = None;
    // `«` è di solito `<<`, ma tra i riempitivi l'OCR la usa anche per un solo `<`.
    let has_double = text.contains(['«', '《', '≪']);
    let variants: &[&[u8]] = if has_double { &[b"<<", b"<"] } else { &[b"<<"] };
    for double in variants {
        let lines = candidate_lines(text, double);
        for index in 0..lines.len() {
            search_td1(&lines, index, today, &mut best);
            search_two_lines(&TD2, &lines, index, today, &mut best);
            search_two_lines(&TD3, &lines, index, today, &mut best);
        }
    }
    best.map(|(_, mrz)| mrz)
}

/// Oggi in Italia; senza database dei fusi vale il fuso di sistema.
pub(crate) fn today() -> Date {
    jiff::Timestamp::now()
        .in_tz("Europe/Rome")
        .unwrap_or_else(|_| jiff::ZonedDateTime::now())
        .date()
}

fn is_mrz_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '<'
}

/// Maiuscole, niente spazi, sostituti di `<` uniformati.
fn normalize(line: &str, double: &[u8]) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            c if c.is_whitespace() => {}
            '«' | '《' | '≪' => out.extend(double.iter().map(|b| char::from(*b))),
            '‹' | '〈' | '⟨' | '＜' | '≤' | '{' | '(' | '[' => out.push('<'),
            c => out.push(c.to_ascii_uppercase()),
        }
    }
    out
}

fn candidate_lines(text: &str, double: &[u8]) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let line: Vec<u8> = normalize(raw, double)
            .chars()
            .filter(|c| is_mrz_char(*c))
            .map(|c| c as u8)
            .collect();
        if line.len() < 5 || line.iter().all(|c| *c == b'<') {
            continue;
        }
        // Righe della MRZ incollate dall'OCR in una sola.
        match line.len() {
            90 => lines.extend(line.chunks(TD1.width).map(<[u8]>::to_vec)),
            88 => lines.extend(line.chunks(TD3.width).map(<[u8]>::to_vec)),
            72 => lines.extend(line.chunks(TD2.width).map(<[u8]>::to_vec)),
            _ => lines.push(line),
        }
    }
    lines
}

/// Criteri di scelta in ordine di importanza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    checks: usize,
    plausible_code: bool,
    /// Negativo: scarto tra lunghezza letta e attesa della riga con i check digit.
    length_gap: isize,
    number_as_read: bool,
    unrepaired: bool,
    names: usize,
}

fn consider(
    layout: &Layout,
    buffer: Vec<u8>,
    gap: usize,
    today: Date,
    best: &mut Option<(Score, Mrz)>,
) {
    let mrz = decode(layout, buffer, today);
    let first = mrz.document_code.bytes().next();
    let score = Score {
        checks: mrz.checks.count(),
        plausible_code: match layout.format {
            MrzFormat::Td3 => first == Some(b'P'),
            MrzFormat::Td1 | MrzFormat::Td2 => matches!(first, Some(b'A' | b'C' | b'I')),
        },
        length_gap: -isize::try_from(gap).unwrap_or(isize::MAX),
        number_as_read: !mrz.document_number_inferred,
        unrepaired: !mrz.repaired,
        names: usize::from(!mrz.surname.is_empty()) + usize::from(!mrz.given_names.is_empty()),
    };
    let enough = score.checks >= 3 || (score.checks == 2 && score.names > 0);
    if enough && best.as_ref().is_none_or(|(current, _)| score > *current) {
        *best = Some((score, mrz));
    }
}

fn digit_like(c: &u8) -> bool {
    to_digit(*c).is_ascii_digit()
}

/// Date e relativi check digit devono sembrare numerici.
fn looks_like_data(line: &[u8], numeric: [Range<usize>; 2]) -> bool {
    numeric.into_iter().all(|r| {
        line.get(r)
            .is_some_and(|part| part.iter().all(|c| digit_like(c) || *c == b'<'))
    })
}

fn search_td1(lines: &[Vec<u8>], index: usize, today: Date, best: &mut Option<(Score, Mrz)>) {
    let Some(line) = lines.get(index) else { return };
    for offset in 0..=2 {
        let Some(second) = line.get(offset..) else {
            continue;
        };
        if second.len() < 18 || !looks_like_data(second, [0..7, 8..15]) {
            continue;
        }
        let gap = second.len().abs_diff(TD1.width) + offset;
        let second = fit(second, 18, TD1.width);
        for first in neighbours_before(lines, index) {
            for first in td1_first_line_variants(first) {
                let names = lines
                    .iter()
                    .skip(index + 1)
                    .take(3)
                    .filter(|l| l.contains(&b'<'))
                    .map(Vec::as_slice)
                    .chain([b"".as_slice()]);
                for third in names {
                    let mut buffer = first.clone();
                    buffer.extend_from_slice(&second);
                    buffer.extend(pad(third, TD1.width));
                    consider(&TD1, buffer, gap, today, best);
                }
            }
        }
    }
}

fn search_two_lines(
    layout: &Layout,
    lines: &[Vec<u8>],
    index: usize,
    today: Date,
    best: &mut Option<(Score, Mrz)>,
) {
    let Some(line) = lines.get(index) else { return };
    for offset in 0..=2 {
        let Some(second) = line.get(offset..) else {
            continue;
        };
        if second.len() < 28 || !looks_like_data(second, [13..20, 21..28]) {
            continue;
        }
        let gap = second.len().abs_diff(layout.width) + offset;
        let second = fit(second, 28, layout.width);
        let nationality: Vec<u8> = second
            .iter()
            .skip(10)
            .take(3)
            .map(|c| to_letter(*c))
            .collect();
        let firsts = neighbours_before(lines, index)
            .filter(|l| l.contains(&b'<'))
            .map(|l| align_state(l, &nationality))
            .chain([Vec::new()]);
        for first in firsts {
            let mut buffer = pad(&first, layout.width);
            buffer.extend_from_slice(&second);
            consider(layout, buffer, gap, today, best);
        }
    }
}

/// Fino a tre righe precedenti, dalla più vicina.
fn neighbours_before(lines: &[Vec<u8>], index: usize) -> impl Iterator<Item = &Vec<u8>> {
    lines.iter().take(index).rev().take(3)
}

/// La prima riga TD1 può aver perso o guadagnato un carattere nel codice documento.
fn td1_first_line_variants(line: &[u8]) -> Vec<Vec<u8>> {
    let mut inserted = line.to_vec();
    inserted.insert(1.min(line.len()), b'<');
    let mut removed = line.to_vec();
    if removed.len() > 1 {
        removed.remove(1);
    }
    let dropped = line.get(1..).unwrap_or_default().to_vec();
    [line.to_vec(), inserted, removed, dropped]
        .into_iter()
        .filter(|l| l.len() >= 15)
        .map(|l| fit(&l, 15, TD1.width))
        .collect()
}

/// Riallinea la riga dei nomi sfruttando che di norma lo stato emittente coincide con la
/// cittadinanza letta nella seconda riga.
fn align_state(line: &[u8], state: &[u8]) -> Vec<u8> {
    let found = (1..=4).find(|p| {
        line.get(*p..*p + state.len())
            .is_some_and(|part| part.iter().map(|c| to_letter(*c)).eq(state.iter().copied()))
    });
    match (found, line) {
        (Some(position), [code, second, ..]) if position != 2 => {
            let second = if position > 2 { *second } else { b'<' };
            let mut aligned = vec![*code, second];
            aligned.extend_from_slice(line.get(position..).unwrap_or_default());
            aligned
        }
        _ => line.to_vec(),
    }
}

fn pad(line: &[u8], width: usize) -> Vec<u8> {
    let mut out = line.to_vec();
    out.resize(width, b'<');
    out
}

/// Porta la riga a `width` allungando o accorciando la sequenza di `<` più lunga dopo i
/// primi `fixed` caratteri: è lì che l'OCR sbaglia il conteggio.
fn fit(line: &[u8], fixed: usize, width: usize) -> Vec<u8> {
    let mut out = line.to_vec();
    if out.len() == width {
        return out;
    }
    let (mut run_start, mut run_len) = (None, 0);
    let mut i = fixed;
    while i < out.len() {
        let len = out.iter().skip(i).take_while(|c| **c == b'<').count();
        if len > run_len {
            (run_start, run_len) = (Some(i), len);
        }
        i += len.max(1);
    }
    if out.len() < width {
        let missing = width - out.len();
        // Senza riempitivi superstiti si inserisce prima del check digit finale.
        let at = run_start.unwrap_or(if out.len() > fixed {
            out.len() - 1
        } else {
            out.len()
        });
        out.splice(at..at, std::iter::repeat_n(b'<', missing));
    } else {
        let excess = (out.len() - width).min(run_len);
        if let Some(start) = run_start {
            out.drain(start..start + excess);
        }
        out.truncate(width);
    }
    out
}

fn decode(layout: &Layout, bytes: Vec<u8>, today: Date) -> Mrz {
    let mut buf = Buffer(bytes);
    let original = buf.0.clone();

    // Campi solo numerici o solo alfabetici: la correzione è obbligata.
    let digits = |c: u8| to_digit(c);
    let letters = |c: u8| to_letter(c);
    buf.map(layout.birth.start..layout.birth.end + 1, digits);
    buf.map(layout.expiry.start..layout.expiry.end + 1, digits);
    buf.map(layout.number_check()..layout.number_check() + 1, digits);
    buf.map(layout.composite_check..layout.composite_check + 1, digits);
    if let Some(i) = layout.optional_check {
        buf.map(i..i + 1, digits);
    }
    buf.map(0..5, letters);
    buf.map(layout.nationality.clone(), letters);
    buf.map(layout.names.clone(), letters);

    let mut long_number = long_document_number(layout, &buf);
    let mut number_ok = long_number.is_some() || buf.field_ok(&layout.number);
    let mut document_number_inferred = false;
    if !number_ok && let Some((repaired, inferred)) = repair_number(layout, &buf) {
        buf = repaired;
        document_number_inferred = inferred;
        number_ok = true;
    }
    if number_ok && !buf.composite_ok(layout) {
        let denoised = denoise_optional(layout, &buf);
        if denoised.composite_ok(layout) {
            buf = denoised;
            long_number = long_document_number(layout, &buf).or(long_number);
        }
    }

    let optional_ok = layout.optional_check.map(|i| {
        layout.optional.iter().all(|r| {
            let data = buf.slice(r);
            verifies(data, buf.at(i)) || (buf.at(i) == b'<' && data.iter().all(|c| *c == b'<'))
        })
    });
    let expiry = read_date(buf.slice(&layout.expiry)).and_then(|d| expiry_century(d, today));
    // Nessuno nasce dopo la scadenza del proprio documento: aiuta a scegliere il secolo.
    let latest_birth = expiry
        .filter(|_| buf.field_ok(&layout.expiry))
        .map_or(today, |e| e.min(today));
    let birth_date =
        read_date(buf.slice(&layout.birth)).and_then(|d| birth_century(d, latest_birth));
    let checks = MrzChecks {
        document_number: number_ok,
        birth_date: birth_date.is_some() && buf.field_ok(&layout.birth),
        expiry: expiry.is_some() && buf.field_ok(&layout.expiry),
        optional: optional_ok,
        composite: buf.composite_ok(layout),
    };
    let (surname, given_names) = split_names(buf.slice(&layout.names));
    let document_number = long_number.unwrap_or_else(|| {
        buf.slice(&layout.number)
            .iter()
            .filter(|c| **c != b'<')
            .map(|c| char::from(*c))
            .collect()
    });
    let optional_data = layout
        .optional
        .iter()
        .map(|r| buf.text(r))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Mrz {
        format: layout.format,
        document_code: buf.text(&(0..2)),
        issuing_state: buf.text(&(2..5)),
        surname,
        given_names,
        names_truncated: buf.at(layout.names.end - 1) != b'<',
        document_number,
        document_number_inferred,
        nationality: buf.text(&layout.nationality),
        birth_date,
        sex: match buf.at(layout.sex) {
            b'M' => Some(SexGuess::Male),
            b'F' => Some(SexGuess::Female),
            _ => None,
        },
        expiry,
        optional_data,
        checks,
        repaired: buf.0 != original,
    }
}

/// TD1/TD2 con numero oltre 9 caratteri: `<` al posto del check digit, il resto del numero
/// e il suo check digit aprono i dati opzionali.
fn long_document_number(layout: &Layout, buf: &Buffer) -> Option<String> {
    let number = buf.slice(&layout.number);
    if layout.format == MrzFormat::Td3
        || buf.at(layout.number_check()) != b'<'
        || number.contains(&b'<')
    {
        return None;
    }
    let rest: Vec<u8> = buf
        .slice(layout.optional.first()?)
        .iter()
        .copied()
        .take_while(|c| *c != b'<')
        .collect();
    let (check, continuation) = rest.split_last()?;
    if continuation.is_empty() {
        return None;
    }
    let mut full = number.to_vec();
    full.extend_from_slice(continuation);
    verifies(&full, to_digit(*check)).then(|| String::from_utf8_lossy(&full).into_owned())
}

/// Corregge il numero documento solo se check digit del campo e check digit composito
/// confermano entrambi la correzione. Il flag è vero se la correzione è una scelta tra più
/// possibili e non è imposta dalla forma dei numeri italiani.
fn repair_number(layout: &Layout, buf: &Buffer) -> Option<(Buffer, bool)> {
    let number = buf.slice(&layout.number);
    let check = buf.at(layout.number_check());
    let with = |base: &Buffer, value: &[u8]| {
        let mut changed = base.clone();
        changed.write(&layout.number, value);
        changed
    };
    for base in [buf.clone(), denoise_optional(layout, buf)] {
        let accept =
            |value: &[u8]| verifies(value, check) && with(&base, value).composite_ok(layout);
        // I numeri italiani hanno una forma fissa: CIE `CA00000AA`, passaporto `YA0000000`.
        if buf.slice(&(2..5)) == b"ITA" {
            let shape = match layout.format {
                MrzFormat::Td1 => b"LLDDDDDLL",
                MrzFormat::Td2 | MrzFormat::Td3 => b"LLDDDDDDD",
            };
            let coerced: Vec<u8> = number
                .iter()
                .zip(shape)
                .map(|(c, s)| {
                    if *s == b'L' {
                        to_letter(*c)
                    } else {
                        to_digit(*c)
                    }
                })
                .collect();
            if accept(&coerced) {
                return Some((with(&base, &coerced), false));
            }
        }
        if let Some(value) = unique_repair(number, |_, c| swap_alphanumeric(c), 2, accept) {
            return Some((with(&base, &value), true));
        }
    }
    None
}

/// Toglie dai dati opzionali le lettere isolate con cui l'OCR scambia i riempitivi.
/// Il chiamante accetta il risultato solo se il check digit composito torna.
fn denoise_optional(layout: &Layout, buf: &Buffer) -> Buffer {
    let mut out = buf.clone();
    for r in layout.optional {
        let part = buf.slice(r);
        let fillers = part.iter().filter(|c| **c == b'<').count();
        let noise = part
            .iter()
            .all(|c| matches!(c, b'<' | b'K' | b'C' | b'L' | b'S' | b'E' | b'X'));
        if noise && fillers * 2 > part.len() {
            out.map(r.clone(), |_| b'<');
        }
    }
    out
}

/// `COGNOME<<NOMI`. Dopo i nomi restano solo riempitivi: ciò che segue una sequenza di `<`
/// è rumore, salvo una parola vera dopo esattamente due (un `<` raddoppiato dall'OCR).
fn split_names(field: &[u8]) -> (String, String) {
    let start = field.iter().position(|c| *c != b'<').unwrap_or(field.len());
    let field = field.get(start..).unwrap_or_default();
    let Some(split) = field.windows(2).position(|w| w == b"<<") else {
        return (clean(field), String::new());
    };
    let (surname, rest) = field.split_at(split);
    let start = rest.iter().position(|c| *c != b'<').unwrap_or(rest.len());
    let rest = rest.get(start..).unwrap_or_default();
    let mut end = 0;
    let mut gap = 0;
    for word in rest.split(|c| *c == b'<') {
        if word.is_empty() {
            gap += 1;
            continue;
        }
        let noise = word
            .iter()
            .all(|c| matches!(c, b'K' | b'C' | b'L' | b'S' | b'E'));
        if gap > 1 || (gap == 1 && (noise || word.len() < 2)) {
            break;
        }
        end += gap + word.len() + 1;
        gap = 0;
    }
    let given = rest.get(..end.min(rest.len())).unwrap_or_default();
    (clean(surname), clean(given))
}

/// Anno a due cifre, mese, giorno.
fn read_date(field: &[u8]) -> Option<(i16, i8, i8)> {
    let digits: Vec<i8> = field
        .iter()
        .map(|c| c.is_ascii_digit().then(|| (*c - b'0') as i8))
        .collect::<Option<_>>()?;
    match digits.as_slice() {
        [y1, y2, m1, m2, d1, d2] => Some((i16::from(y1 * 10 + y2), m1 * 10 + m2, d1 * 10 + d2)),
        _ => None,
    }
}

/// La data più recente non successiva a `latest`: il secolo non è scritto nella MRZ.
pub(crate) fn birth_century((yy, month, day): (i16, i8, i8), latest: Date) -> Option<Date> {
    let century = latest.year() / 100 * 100;
    [century, century - 100]
        .into_iter()
        .filter_map(|c| Date::new(c + yy, month, day).ok())
        .find(|d| *d <= latest)
}

/// Secolo corrente, salvo scadenze che risulterebbero a più di 50 anni da oggi.
fn expiry_century((yy, month, day): (i16, i8, i8), today: Date) -> Option<Date> {
    let year = today.year() / 100 * 100 + yy;
    let year = if year > today.year() + 50 {
        year - 100
    } else {
        year
    };
    Date::new(year, month, day).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);
    const CIE: [&str; 3] = [
        "C<ITACA00000AA4<<<<<<<<<<<<<<<",
        "6412308F2212304ITA<<<<<<<<<<<0",
        "ROSSI<<BIANCA<<<<<<<<<<<<<<<<<",
    ];
    const ICAO_TD1: [&str; 3] = [
        "I<UTOD231458907<<<<<<<<<<<<<<<",
        "7408122F1204159UTO<<<<<<<<<<<6",
        "ERIKSSON<<ANNA<MARIA<<<<<<<<<<",
    ];
    const ICAO_TD2: [&str; 2] = [
        "I<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<",
        "D231458907UTO7408122F1204159<<<<<<<6",
    ];
    const ICAO_TD3: [&str; 2] = [
        "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<",
        "L898902C36UTO7408122F1204159ZE184226B<<<<<10",
    ];

    fn find(text: &str) -> Mrz {
        find_in_text_at(text, TODAY).expect("MRZ non trovata")
    }

    fn assert_cie(mrz: &Mrz) {
        assert_eq!(mrz.format, MrzFormat::Td1);
        assert!(mrz.checks.all_valid(), "{:?}", mrz.checks);
        assert_eq!(mrz.document_code, "C");
        assert_eq!(mrz.issuing_state, "ITA");
        assert_eq!(mrz.document_number, "CA00000AA");
        assert_eq!(mrz.birth_date, Some(date(1964, 12, 30)));
        assert_eq!(mrz.expiry, Some(date(2022, 12, 30)));
        assert_eq!(mrz.sex, Some(SexGuess::Female));
        assert_eq!(mrz.nationality, "ITA");
        assert_eq!(
            (mrz.surname.as_str(), mrz.given_names.as_str()),
            ("ROSSI", "BIANCA")
        );
    }

    fn assert_eriksson(mrz: &Mrz, format: MrzFormat, number: &str) {
        assert_eq!(mrz.format, format);
        assert!(mrz.checks.all_valid(), "{:?}", mrz.checks);
        assert_eq!(mrz.issuing_state, "UTO");
        assert_eq!(mrz.document_number, number);
        assert_eq!(mrz.birth_date, Some(date(1974, 8, 12)));
        assert_eq!(mrz.expiry, Some(date(2012, 4, 15)));
        assert_eq!(mrz.sex, Some(SexGuess::Female));
        assert_eq!(mrz.surname, "ERIKSSON");
        assert_eq!(mrz.given_names, "ANNA MARIA");
    }

    #[test]
    fn parses_reference_samples() {
        let cie = parse_at(&CIE, TODAY).unwrap();
        assert_cie(&cie);
        assert!(!cie.repaired && !cie.names_truncated);
        assert_eriksson(
            &parse_at(&ICAO_TD1, TODAY).unwrap(),
            MrzFormat::Td1,
            "D23145890",
        );
        assert_eriksson(
            &parse_at(&ICAO_TD2, TODAY).unwrap(),
            MrzFormat::Td2,
            "D23145890",
        );
        let td3 = parse_at(&ICAO_TD3, TODAY).unwrap();
        assert_eriksson(&td3, MrzFormat::Td3, "L898902C3");
        assert_eq!(td3.document_code, "P");
        assert_eq!(td3.optional_data, "ZE184226B");
        assert_eq!(td3.checks.optional, Some(true));
    }

    #[test]
    fn finds_reference_samples_in_text() {
        assert_cie(&find(&CIE.join("\n")));
        assert_eriksson(&find(&ICAO_TD1.join("\n")), MrzFormat::Td1, "D23145890");
        assert_eriksson(&find(&ICAO_TD2.join("\n")), MrzFormat::Td2, "D23145890");
        assert_eriksson(&find(&ICAO_TD3.join("\r\n")), MrzFormat::Td3, "L898902C3");
        // Tutto su una riga.
        assert_cie(&find(&CIE.concat()));
        assert_eriksson(&find(&ICAO_TD3.join(" ")), MrzFormat::Td3, "L898902C3");
    }

    #[test]
    fn structural_errors() {
        assert_eq!(parse_at(&["ABC"], TODAY), Err(MrzError::LineCount(1)));
        assert_eq!(
            parse_at(&[CIE[0], "6412308F", CIE[2]], TODAY),
            Err(MrzError::LineLength { line: 2, length: 8 })
        );
        assert_eq!(
            parse_at(&[&CIE[0].replace("C<", "C!"), CIE[1], CIE[2]], TODAY),
            Err(MrzError::InvalidCharacter('!'))
        );
    }

    #[test]
    fn wrong_check_digit_is_reported_not_hidden() {
        // Giorno di nascita 30 -> 20.
        let mrz = parse_at(&[CIE[0], "6412208F2212304ITA<<<<<<<<<<<0", CIE[2]], TODAY).unwrap();
        assert!(!mrz.checks.birth_date && !mrz.checks.composite);
        assert!(mrz.checks.document_number && mrz.checks.expiry);
    }

    #[test]
    fn repairs_letter_digit_confusions() {
        let mrz = find(
            "C<1TACAOO0O0AA4<<<<<<<<<<<<<<<\n64I23O8F22I23O4ITA<<<<<<<<<<<O\nR0SSI<<B1ANCA<<<<<<<<<<<<<<<<<",
        );
        assert_cie(&mrz);
        assert!(mrz.repaired && !mrz.document_number_inferred);
    }

    #[test]
    fn repairs_foreign_number_only_when_unambiguous() {
        let mrz = find(&ICAO_TD3.join("\n").replace("L898902C3", "L8989O2C3"));
        assert_eriksson(&mrz, MrzFormat::Td3, "L898902C3");
        assert!(mrz.repaired);
        assert!(mrz.document_number_inferred);
        // Una cifra davvero sbagliata non deve mai passare per letta e verificata.
        for wrong in ["L898907C3", "L898912C3", "L798902C3", "L898902C4"] {
            let mrz = find(&ICAO_TD3.join("\n").replace("L898902C3", wrong));
            assert!(
                !mrz.checks.document_number || mrz.document_number_inferred,
                "{wrong}: {mrz:?}"
            );
        }
    }

    #[test]
    fn tolerates_dirty_text() {
        let text = "\
CODICE FISCALE RSSBNC64T70H501X
C ‹ ITA CA00000AA4 ‹‹‹‹‹‹‹‹
~~ . ~~
6412308F2212304 ITA <<<<<<<< 0
---
rossi«bianca«««««««
fine";
        assert_cie(&find(text));
    }

    #[test]
    fn realigns_missing_fillers() {
        // `<` del codice documento perso in entrambe le famiglie di formati.
        assert_cie(&find(
            "CITACA00000AA4<<<<\n6412308F2212304ITA0\nROSSI<<BIANCA",
        ));
        assert_eriksson(
            &find("PUTOERIKSSON<<ANNA<MARIA<<<<\nL898902C36UTO7408122F1204159ZE184226B<<10"),
            MrzFormat::Td3,
            "L898902C3",
        );
        // Riempitivi in eccesso.
        assert_cie(&find(
            "C<ITACA00000AA4<<<<<<<<<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<<<<<<<<<<<<<<<<",
        ));
    }

    #[test]
    fn filler_noise_is_ignored() {
        let mrz = find(
            "C<ITACA00000AA4<<<<C<<<<<<<<<<\n6412308F2212304ITA<<<<<<<<<<<0\nROSSI<<BIANCA<<<<<<KK<<<C<<<<<",
        );
        assert_cie(&mrz);
    }

    #[test]
    fn names_with_particles_and_doubled_separator() {
        assert_eq!(
            split_names(b"DE<LA<CRUZ<<JUAN<CARLOS<<<<<<<"),
            ("DE LA CRUZ".into(), "JUAN CARLOS".into())
        );
        assert_eq!(
            split_names(b"ERIKSSON<<ANNA<<MARIA<<<<<K<<<"),
            ("ERIKSSON".into(), "ANNA MARIA".into())
        );
        assert_eq!(
            split_names(b"SUKARNO<<<<<<<"),
            ("SUKARNO".into(), String::new())
        );
        assert_eq!(split_names(b"<<<<"), (String::new(), String::new()));
    }

    #[test]
    fn long_document_number_in_optional_data() {
        // Costruita secondo la regola ICAO per numeri oltre 9 caratteri.
        let full = b"D23145890734";
        let mut first = b"I<UTOD23145890<734".to_vec();
        first.push(check_digit(full));
        let first = pad(&first, 30);
        let mut data = first[5..30].to_vec();
        data.extend_from_slice(b"7408122");
        data.extend_from_slice(b"1204159");
        data.extend_from_slice(b"<<<<<<<<<<<");
        let second = format!(
            "7408122F1204159UTO<<<<<<<<<<<{}",
            check_digit(&data) as char
        );
        let mrz = parse_at(
            &[std::str::from_utf8(&first).unwrap(), &second, ICAO_TD1[2]],
            TODAY,
        )
        .unwrap();
        assert_eriksson(&mrz, MrzFormat::Td1, "D23145890734");
    }

    #[test]
    fn german_state_code_loses_fillers() {
        let text = ICAO_TD3
            .join("\n")
            .replace("P<UTO", "P<D<<")
            .replace("UTO7408122", "D<<7408122");
        let mrz = find(&text);
        assert_eq!(
            (mrz.issuing_state.as_str(), mrz.nationality.as_str()),
            ("D", "D")
        );
        assert_eq!(mrz.surname, "ERIKSSON");
        assert!(mrz.checks.all_valid());
    }

    #[test]
    fn century_is_never_in_the_future() {
        assert_eq!(birth_century((26, 12, 29), TODAY), Some(date(2026, 12, 29)));
        assert_eq!(birth_century((26, 12, 30), TODAY), Some(date(1926, 12, 30)));
        assert_eq!(birth_century((0, 2, 29), TODAY), Some(date(2000, 2, 29)));
        assert_eq!(birth_century((99, 13, 1), TODAY), None);
        assert_eq!(expiry_century((36, 1, 1), TODAY), Some(date(2036, 1, 1)));
        assert_eq!(expiry_century((94, 1, 1), TODAY), Some(date(1994, 1, 1)));
    }

    #[test]
    fn birth_century_uses_the_expiry() {
        // Nata nel 1920, documento scaduto nel 2012: il 2020 è impossibile.
        let data = |birth: &str| {
            let birth = format!("{birth}{}", check_digit(birth.as_bytes()) as char);
            let composite = format!("{}{birth}1204159<<<<<<<<<<<", &ICAO_TD1[0][5..]);
            format!(
                "{birth}F1204159UTO<<<<<<<<<<<{}",
                check_digit(composite.as_bytes()) as char
            )
        };
        let mrz = parse_at(&[ICAO_TD1[0], &data("200812"), ICAO_TD1[2]], TODAY).unwrap();
        assert!(mrz.checks.all_valid());
        assert_eq!(mrz.birth_date, Some(date(1920, 8, 12)));
        let mrz = parse_at(&[ICAO_TD1[0], &data("100812"), ICAO_TD1[2]], TODAY).unwrap();
        assert_eq!(mrz.birth_date, Some(date(2010, 8, 12)));
    }

    #[test]
    fn ordinary_text_is_not_an_mrz() {
        assert_eq!(find_in_text_at("", TODAY), None);
        assert_eq!(
            find_in_text_at(
                "REPUBBLICA ITALIANA\nMINISTERO DELL'INTERNO\nNumero 1234567890123456789012345678901234\nROMA (RM) 30.12.1964",
                TODAY
            ),
            None
        );
        // Una sola riga plausibile senza la prima non basta per una TD1.
        assert_eq!(find_in_text_at(CIE[1], TODAY), None);
    }
}
