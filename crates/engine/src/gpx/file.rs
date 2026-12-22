// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io::Read;
use std::path::Path;

use encoding_rs::{DecoderResult, Encoding, UTF_8};
use flate2::read::GzDecoder;

use super::xml::{self, Element};
use crate::Error;

const GZIP_SIGNATURE: &[u8] = b"\x1f\x8b";
const ZIP_SIGNATURE: &[u8] = b"PK\x03\x04";
// A FIT file has this at byte 8 of its header.
const FIT_SIGNATURE: &[u8] = b".FIT";
// A .gpx.gz packed once more, as some bulk exports are.
const GZIP_LAYERS: usize = 2;

// The <gpx> element of a file. Any other file is an error that says what
// the file is.
pub(crate) fn gpx_root(path: &Path) -> Result<Element, Error> {
    let mut bytes = fs::read(path).map_err(|source| Error::ReadFile {
        path: path.to_owned(),
        source,
    })?;
    for _ in 0..GZIP_LAYERS {
        if bytes.starts_with(GZIP_SIGNATURE) {
            let mut unpacked = Vec::new();
            GzDecoder::new(bytes.as_slice())
                .read_to_end(&mut unpacked)
                .map_err(|_| Error::DamagedGzip)?;
            bytes = unpacked;
        }
    }
    // The binary signatures first: a FIT header may start with a form
    // feed, which the trimming below would take for white space.
    if bytes.starts_with(ZIP_SIGNATURE) {
        return Err(Error::ZipArchive);
    }
    if bytes.get(8..12) == Some(FIT_SIGNATURE) {
        return Err(Error::FitFile);
    }
    let root = xml::parse(&decoded(&bytes)?)?;
    match root.name.as_str() {
        "gpx" => Ok(root),
        "TrainingCenterDatabase" => Err(Error::TcxFile),
        "kml" => Err(Error::KmlFile),
        other => Err(Error::NotGpx {
            root: other.to_owned(),
        }),
    }
}

// The text of an XML document in the encoding it names, UTF-8 when it
// names none.
fn decoded(bytes: &[u8]) -> Result<String, Error> {
    let (encoding, label, bytes) = match Encoding::for_bom(bytes) {
        Some((encoding, bom_length)) => {
            (encoding, encoding.name().to_owned(), &bytes[bom_length..])
        }
        None => match declared_encoding(bytes) {
            Some(label) => {
                let encoding = Encoding::for_label(label.as_bytes()).ok_or_else(|| {
                    Error::UnknownEncoding {
                        encoding: label.clone(),
                    }
                })?;
                (encoding, label, bytes)
            }
            None => (UTF_8, UTF_8.name().to_owned(), bytes),
        },
    };
    let bytes = bytes.trim_ascii_start();
    if bytes.is_empty() {
        return Err(Error::EmptyFile);
    }
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let mut text = String::with_capacity(
        decoder
            .max_utf8_buffer_length_without_replacement(bytes.len())
            .unwrap_or(bytes.len()),
    );
    let (result, read) = decoder.decode_to_string_without_replacement(bytes, &mut text, true);
    match result {
        DecoderResult::InputEmpty => Ok(text),
        // A character cut short by the end of the file is a file cut short.
        DecoderResult::Malformed(..) if read == bytes.len() => Err(Error::DamagedXml {
            reason: "it ends in the middle of a character".to_owned(),
        }),
        DecoderResult::Malformed(..) => Err(Error::WrongEncoding { encoding: label }),
        DecoderResult::OutputFull => unreachable!("the text has room for every byte decoded"),
    }
}

// The encoding named in the XML declaration at the start of a document.
fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let start = bytes.trim_ascii_start();
    if !start.starts_with(b"<?xml") {
        return None;
    }
    let declaration = &start[..start.iter().position(|&byte| byte == b'>')?];
    let declaration = std::str::from_utf8(declaration).ok()?;
    let after = declaration[declaration.find("encoding")? + "encoding".len()..]
        .trim_start()
        .strip_prefix('=')?;
    let after = after.trim_start();
    let quote = after
        .chars()
        .next()
        .filter(|quote| matches!(quote, '"' | '\''))?;
    let label = &after[1..];
    Some(label[..label.find(quote)?].to_owned())
}
