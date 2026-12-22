// SPDX-License-Identifier: GPL-3.0-or-later

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::Error;

// An XML element as the GPX reader needs it: its name without the
// namespace, its attributes, the text before its first child and its
// children.
#[derive(Debug, Default)]
pub(crate) struct Element {
    pub(crate) name: String,
    attributes: Vec<(String, String)>,
    pub(crate) text: String,
    pub(crate) children: Vec<Element>,
}

impl Element {
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    // The element and everything in it, parents before their children.
    pub(crate) fn with_descendants(&self) -> Vec<&Element> {
        let mut found = vec![self];
        let mut next = 0;
        while next < found.len() {
            let at = found[next];
            found.splice(next + 1..next + 1, at.children.iter());
            next += 1;
        }
        found
    }
}

// The root element of a document.
pub(crate) fn parse(document: &str) -> Result<Element, Error> {
    let damaged = |reason: String| Error::DamagedXml { reason };
    let mut reader = Reader::from_str(document);
    // The element being read and those around it, the outermost first; the
    // first is a stand-in that holds the root.
    let mut open = vec![Element::default()];
    loop {
        let event = reader
            .read_event()
            .map_err(|error| damaged(error.to_string()))?;
        let innermost = open.last_mut().expect("the stand-in is never closed");
        match event {
            Event::Start(start) => open.push(element(&start).map_err(damaged)?),
            Event::Empty(start) => innermost.children.push(element(&start).map_err(damaged)?),
            Event::End(_) => {
                let closed = open.pop().expect("the stand-in is never closed");
                // The reader refuses an end tag that closes nothing.
                open.last_mut()
                    .expect("an end tag without its start tag")
                    .children
                    .push(closed);
            }
            Event::Text(text) if innermost.children.is_empty() => innermost.text.push_str(&text),
            Event::CData(text) if innermost.children.is_empty() => innermost.text.push_str(&text),
            Event::GeneralRef(reference) if innermost.children.is_empty() => {
                innermost.text.push(character(&reference).map_err(damaged)?);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let [stand_in] = open
        .try_into()
        .map_err(|_| damaged("an element is not closed".to_owned()))?;
    let mut roots = stand_in.children;
    match roots.len() {
        1 => Ok(roots.remove(0)),
        0 => Err(damaged("no element found".to_owned())),
        _ => Err(damaged("more than one root element".to_owned())),
    }
}

fn element(start: &BytesStart) -> Result<Element, String> {
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| error.to_string())?;
        attributes.push((
            attribute.key.local_name().as_ref().to_owned(),
            value.into_owned(),
        ));
    }
    Ok(Element {
        name: start.local_name().as_ref().to_owned(),
        attributes,
        ..Element::default()
    })
}

// The character a reference such as &amp; or &#243; stands for.
fn character(reference: &BytesRef) -> Result<char, String> {
    if let Some(character) = reference
        .resolve_char_ref()
        .map_err(|error| error.to_string())?
    {
        return Ok(character);
    }
    match &**reference {
        "amp" => Ok('&'),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        other => Err(format!("undefined entity &{other};")),
    }
}
