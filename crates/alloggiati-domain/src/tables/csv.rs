//! Lettore CSV minimo: una riga per record, virgolette opzionali.

use std::borrow::Cow;

use super::TableError;

pub(super) struct Csv<'a> {
    separator: char,
    header: Vec<Cow<'a, str>>,
    lines: std::iter::Enumerate<std::str::Lines<'a>>,
}

impl<'a> Csv<'a> {
    /// Legge l'intestazione e ne deduce il separatore (`;` o `,`).
    pub(super) fn new(text: &'a str) -> Result<Self, TableError> {
        let mut lines = text.trim_start_matches('\u{feff}').lines().enumerate();
        let header = lines
            .find(|(_, l)| !l.trim().is_empty())
            .ok_or(TableError::Empty)?
            .1;
        let separator = if header.contains(';') { ';' } else { ',' };
        let header = split(header, separator).ok_or(TableError::Row { line: 1 })?;
        Ok(Self {
            separator,
            header,
            lines,
        })
    }

    pub(super) fn column(&self, name: &'static str) -> Result<usize, TableError> {
        self.header
            .iter()
            .position(|h| h.trim().eq_ignore_ascii_case(name))
            .ok_or(TableError::MissingColumn(name))
    }
}

impl<'a> Iterator for Csv<'a> {
    /// Numero di riga (da 1) e campi.
    type Item = Result<(usize, Vec<Cow<'a, str>>), TableError>;

    fn next(&mut self) -> Option<Self::Item> {
        let (index, line) = self.lines.find(|(_, l)| !l.trim().is_empty())?;
        let line_number = index + 1;
        Some(
            split(line, self.separator)
                .filter(|f| f.len() == self.header.len())
                .map(|f| (line_number, f))
                .ok_or(TableError::Row { line: line_number }),
        )
    }
}

/// Divide una riga; `None` se le virgolette non sono bilanciate.
fn split(line: &str, separator: char) -> Option<Vec<Cow<'_, str>>> {
    let mut fields = Vec::new();
    let mut rest = line;
    loop {
        if let Some(quoted) = rest.strip_prefix('"') {
            let mut end = 0;
            let mut escaped = false;
            loop {
                end += quoted.get(end..)?.find('"')?;
                if quoted[end + 1..].starts_with('"') {
                    escaped = true;
                    end += 2;
                } else {
                    break;
                }
            }
            let value = &quoted[..end];
            fields.push(if escaped {
                Cow::Owned(value.replace("\"\"", "\""))
            } else {
                Cow::Borrowed(value)
            });
            rest = &quoted[end + 1..];
            if rest.is_empty() {
                return Some(fields);
            }
            rest = rest.strip_prefix(separator)?;
        } else if let Some((value, tail)) = rest.split_once(separator) {
            fields.push(Cow::Borrowed(value));
            rest = tail;
        } else {
            fields.push(Cow::Borrowed(rest));
            return Some(fields);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_and_plain_fields() {
        assert_eq!(
            split(r#"1,"A, B","","C ""D""",x"#, ',').unwrap(),
            ["1", "A, B", "", "C \"D\"", "x"]
        );
        assert_eq!(split("a;;b;", ';').unwrap(), ["a", "", "b", ""]);
        assert_eq!(split(r#"a,"b"#, ','), None);
        assert_eq!(split(r#""a"b,c"#, ','), None);
    }

    #[test]
    fn reports_the_line_with_wrong_field_count() {
        let mut csv = Csv::new("\u{feff}A;B\r\n1;2\r\n\r\n3\r\n").unwrap();
        assert_eq!(csv.column("b").unwrap(), 1);
        assert_eq!(csv.next().unwrap().unwrap().1, ["1", "2"]);
        assert_eq!(csv.next(), Some(Err(TableError::Row { line: 4 })));
        assert_eq!(csv.next(), None);
    }
}
