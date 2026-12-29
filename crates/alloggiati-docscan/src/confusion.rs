//! Confusioni tipiche dell'OCR tra lettere e cifre.

/// Cifra che l'OCR ha probabilmente letto come lettera.
pub(crate) fn to_digit(c: u8) -> u8 {
    match c {
        b'O' | b'Q' | b'D' => b'0',
        b'I' | b'L' => b'1',
        b'Z' => b'2',
        b'A' => b'4',
        b'S' => b'5',
        b'G' => b'6',
        b'T' => b'7',
        b'B' => b'8',
        other => other,
    }
}

/// Lettera che l'OCR ha probabilmente letto come cifra.
pub(crate) fn to_letter(c: u8) -> u8 {
    match c {
        b'0' => b'O',
        b'1' => b'I',
        b'2' => b'Z',
        b'4' => b'A',
        b'5' => b'S',
        b'6' => b'G',
        b'7' => b'T',
        b'8' => b'B',
        other => other,
    }
}

/// Carattere scambiabile in un campo alfanumerico verificato da un check digit ICAO.
///
/// `G`/`6` manca di proposito: hanno lo stesso valore modulo 10, quindi il controllo
/// non può distinguerli.
pub(crate) fn swap_alphanumeric(c: u8) -> Option<u8> {
    Some(match c {
        b'O' => b'0',
        b'0' => b'O',
        b'I' => b'1',
        b'1' => b'I',
        b'B' => b'8',
        b'8' => b'B',
        b'S' => b'5',
        b'5' => b'S',
        b'Z' => b'2',
        b'2' => b'Z',
        _ => return None,
    })
}

/// Cerca la correzione con meno sostituzioni (al massimo `max_changes`) accettata da `accept`.
///
/// Restituisce `None` anche se a parità di sostituzioni ce n'è più d'una: in quel caso il
/// controllo non basta a scegliere.
pub(crate) fn unique_repair(
    original: &[u8],
    swap: impl Fn(usize, u8) -> Option<u8>,
    max_changes: usize,
    accept: impl Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let options: Vec<(usize, u8)> = original
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| swap(i, c).map(|s| (i, s)))
        .collect();
    // Ogni elemento è un candidato con l'indice della prossima opzione applicabile.
    let mut level: Vec<(Vec<u8>, usize)> = vec![(original.to_vec(), 0)];
    for _ in 0..max_changes {
        let mut next = Vec::new();
        for (candidate, start) in &level {
            for (k, &(i, s)) in options.iter().enumerate().skip(*start) {
                let mut changed = candidate.clone();
                if let Some(slot) = changed.get_mut(i) {
                    *slot = s;
                }
                next.push((changed, k + 1));
            }
        }
        let mut accepted = next.iter().filter(|(c, _)| accept(c));
        if let Some((found, _)) = accepted.next() {
            return accepted.next().is_none().then(|| found.clone());
        }
        level = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_is_minimal_and_rejects_ambiguity() {
        let swap = |_: usize, c: u8| swap_alphanumeric(c);
        assert_eq!(
            unique_repair(b"A0B", swap, 2, |c| c == b"AOB"),
            Some(b"AOB".to_vec())
        );
        assert_eq!(
            unique_repair(b"0X8", swap, 2, |c| c == b"OXB"),
            Some(b"OXB".to_vec())
        );
        assert_eq!(unique_repair(b"0X8", swap, 1, |c| c == b"OXB"), None);
        assert_eq!(
            unique_repair(b"0X8", swap, 2, |c| c == b"OX8" || c == b"0XB"),
            None
        );
    }
}
