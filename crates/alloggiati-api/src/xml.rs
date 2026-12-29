//! Albero XML minimo, indifferente ai prefissi di namespace.

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;

use crate::error::ApiError;

/// Le risposte del servizio hanno meno di dieci livelli.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct Element {
    /// Nome locale, senza prefisso.
    pub(crate) name: String,
    /// Testo diretto, con entità risolte e senza trim.
    pub(crate) text: String,
    pub(crate) children: Vec<Element>,
}

impl Element {
    pub(crate) fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub(crate) fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).map(|c| c.text.as_str())
    }

    pub(crate) fn required(&self, name: &str) -> Result<&Element, ApiError> {
        self.child(name).ok_or_else(|| self.missing(name))
    }

    /// Come [`Element::required`], ma cede il figlio senza copiarlo.
    pub(crate) fn take(mut self, name: &str) -> Result<Element, ApiError> {
        match self.children.iter().position(|c| c.name == name) {
            Some(index) => Ok(self.children.swap_remove(index)),
            None => Err(self.missing(name)),
        }
    }

    fn missing(&self, name: &str) -> ApiError {
        ApiError::Malformed(format!("manca l'elemento {name} in {}", self.name))
    }
}

/// Analizza un documento completo e ne restituisce la radice.
pub(crate) fn parse(xml: &str) -> Result<Element, ApiError> {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{FEFF}'));
    // Radice fittizia: raccoglie l'elemento di primo livello.
    let mut stack = vec![Element::default()];

    loop {
        match reader.read_event().map_err(invalid)? {
            Event::Start(tag) => {
                if stack.len() > MAX_DEPTH {
                    return Err(invalid("troppi livelli annidati"));
                }
                stack.push(element(tag.local_name().as_ref()));
            }
            Event::Empty(tag) => append(&mut stack, element(tag.local_name().as_ref()))?,
            Event::End(_) => {
                let closed = stack.pop().ok_or_else(|| invalid("chiusura inattesa"))?;
                append(&mut stack, closed)?;
            }
            Event::Text(text) => push_text(&mut stack, &text.xml10_content()),
            Event::CData(data) => push_text(&mut stack, &data.xml10_content()),
            Event::GeneralRef(entity) => {
                if let Some(c) = entity.resolve_char_ref().map_err(invalid)? {
                    push_text(&mut stack, c.encode_utf8(&mut [0; 4]));
                } else {
                    let name = entity.xml10_content();
                    let value = resolve_predefined_entity(&name)
                        .ok_or_else(|| invalid(format!("entità sconosciuta &{name};")))?;
                    push_text(&mut stack, value);
                }
            }
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::Comment(_) => {}
        }
    }

    // quick-xml non segnala gli elementi rimasti aperti a fine documento.
    match (stack.pop(), stack.is_empty()) {
        (Some(mut document), true) if document.children.len() == 1 => {
            Ok(document.children.remove(0))
        }
        _ => Err(invalid("documento incompleto")),
    }
}

fn element(name: &str) -> Element {
    Element {
        name: name.to_owned(),
        ..Element::default()
    }
}

fn append(stack: &mut [Element], child: Element) -> Result<(), ApiError> {
    let parent = stack
        .last_mut()
        .ok_or_else(|| invalid("chiusura inattesa"))?;
    parent.children.push(child);
    Ok(())
}

fn push_text(stack: &mut [Element], text: &str) {
    if let Some(current) = stack.last_mut() {
        current.text.push_str(text);
    }
}

fn invalid(reason: impl std::fmt::Display) -> ApiError {
    ApiError::Malformed(format!("XML non leggibile ({reason})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_prefixes_and_resolves_entities() {
        let root = parse(
            "\u{FEFF}<?xml version=\"1.0\"?><s:A xmlns:s=\"x\"><q:b> D&apos;A &amp; &#x42;&#67; </q:b><c/>\
             <d><![CDATA[<x>&]]></d></s:A>",
        )
        .unwrap();
        assert_eq!(root.name, "A");
        assert_eq!(root.child_text("b"), Some(" D'A & BC "));
        assert_eq!(root.child_text("c"), Some(""));
        assert_eq!(root.child_text("d"), Some("<x>&"));
        assert!(root.child("e").is_none());
    }

    #[test]
    fn rejects_broken_documents() {
        let deep = "<a>".repeat(200) + &"</a>".repeat(200);
        for xml in [
            "",
            "testo",
            "<a><b></b>",
            "<a></b>",
            "<a>&boh;</a>",
            "<a/><b/>",
            &deep,
        ] {
            assert!(
                matches!(parse(xml), Err(ApiError::Malformed(_))),
                "accettato: {xml:.20}"
            );
        }
    }
}
