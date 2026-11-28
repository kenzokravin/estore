//! PDF receipt screening (SECURITY S23). We never render PDFs server-side; we only refuse ones that
//! can carry active content. Every PDF name token is decoded (`#xx` escapes, so `/J#61vaScript` is
//! caught) and compared against a deny list — in the raw file *and* inside every FlateDecode stream
//! (object streams hide dictionaries there). Streams we can't decode (other filters, corrupt data,
//! encryption) are a rejection, not a pass: an unread stream is an unchecked stream.

use std::io::Read;

/// Names that enable scripts, auto-actions, launches, attachments, rich media or XFA forms.
pub const DENY: [&str; 8] = ["JavaScript", "JS", "OpenAction", "Launch", "EmbeddedFile", "AA", "RichMedia", "XFA"];

/// Decompressed bytes allowed per stream / per file (zip-bomb guard).
const STREAM_CAP: u64 = 16 * 1024 * 1024;
const TOTAL_CAP: u64 = 64 * 1024 * 1024;

/// Image codecs: their payload is pixels, never PDF objects, so they needn't be decoded.
const IMAGE_FILTERS: [&str; 4] = ["DCTDecode", "JPXDecode", "CCITTFaxDecode", "JBIG2Decode"];

#[derive(Debug, PartialEq, Eq)]
pub enum Reject {
    NotPdf,
    Encrypted,
    Active(&'static str),
    Undecodable,
    TooLarge,
}

impl Reject {
    pub fn message(&self) -> String {
        match self {
            Reject::NotPdf => "That file isn't a PDF".into(),
            Reject::Encrypted => "Password-protected or encrypted PDFs can't be uploaded".into(),
            Reject::Active(n) => format!("This PDF contains active content (/{n}) and can't be uploaded — print it to a new PDF and try again"),
            Reject::Undecodable => "This PDF has content we can't check — print it to a new PDF and try again".into(),
            Reject::TooLarge => "This PDF expands to more than we accept".into(),
        }
    }
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

pub fn screen(bytes: &[u8]) -> Result<(), Reject> {
    if !is_pdf(bytes) {
        return Err(Reject::NotPdf);
    }
    let top = names(bytes);
    if let Some(bad) = top.iter().find_map(|n| denied(n)) {
        return Err(Reject::Active(bad));
    }
    if top.iter().any(|n| n == "Encrypt") {
        return Err(Reject::Encrypted);
    }
    let mut total = 0u64;
    for (dict, data) in streams(bytes) {
        let dict_names = names(dict);
        let filters: Vec<&str> = filter_names(&dict_names);
        let decoded = match filters.as_slice() {
            [] => data.to_vec(),
            ["FlateDecode"] => inflate(data)?,
            f if f.iter().all(|x| IMAGE_FILTERS.contains(x)) => continue,
            _ => return Err(Reject::Undecodable),
        };
        total += decoded.len() as u64;
        if total > TOTAL_CAP {
            return Err(Reject::TooLarge);
        }
        if let Some(bad) = names(&decoded).iter().find_map(|n| denied(n)) {
            return Err(Reject::Active(bad));
        }
    }
    Ok(())
}

fn denied(name: &str) -> Option<&'static str> {
    DENY.iter().copied().find(|d| *d == name)
}

/// Names following `/Filter` in a stream dictionary (single name or array).
fn filter_names(dict_names: &[String]) -> Vec<&str> {
    let Some(i) = dict_names.iter().position(|n| n == "Filter") else { return vec![] };
    // Filter values are the names after /Filter up to the next dictionary key we recognise as a key.
    // Stream dictionaries only use filter names after /Filter, then other keys (/Length, /DecodeParms…).
    dict_names[i + 1..]
        .iter()
        .map(String::as_str)
        .take_while(|n| n.ends_with("Decode") || matches!(*n, "AHx" | "A85" | "LZW" | "Fl" | "RL" | "CCF" | "DCT"))
        .map(|n| match n {
            "Fl" => "FlateDecode",
            "DCT" => "DCTDecode",
            "CCF" => "CCITTFaxDecode",
            other => other,
        })
        .collect()
}

fn inflate(data: &[u8]) -> Result<Vec<u8>, Reject> {
    let mut out = Vec::new();
    let mut dec = flate2::read::ZlibDecoder::new(data).take(STREAM_CAP + 1);
    dec.read_to_end(&mut out).map_err(|_| Reject::Undecodable)?;
    if out.len() as u64 > STREAM_CAP {
        return Err(Reject::TooLarge);
    }
    Ok(out)
}

fn is_delim(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') || b.is_ascii_whitespace() || b == 0
}

/// Every name token, `#xx`-decoded. Deliberately ignores string/comment context: a deny-listed name
/// anywhere is enough to refuse (false positives just mean "re-print the receipt").
fn names(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'/' {
            i += 1;
            continue;
        }
        i += 1;
        let mut name = Vec::new();
        while i < bytes.len() && !is_delim(bytes[i]) {
            if bytes[i] == b'#' && i + 2 < bytes.len() {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(b) = hex {
                    name.push(b);
                    i += 3;
                    continue;
                }
            }
            name.push(bytes[i]);
            i += 1;
        }
        if !name.is_empty() && name.len() <= 127 {
            out.push(String::from_utf8_lossy(&name).into_owned());
        }
    }
    out
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

/// (dictionary bytes, raw stream data) for every `stream … endstream`.
fn streams(bytes: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(s) = find(bytes, b"stream", pos) {
        // Skip the tail of "endstream".
        if s >= 3 && &bytes[s - 3..s] == b"end" {
            pos = s + 6;
            continue;
        }
        let mut start = s + 6;
        if bytes.get(start) == Some(&b'\r') {
            start += 1;
        }
        if bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        let Some(end) = find(bytes, b"endstream", start) else { break };
        // Dictionary: from the last "<<" that opens the object's dict, bounded by the previous "obj".
        let lo = s.saturating_sub(8192);
        let obj = bytes[lo..s].windows(3).rposition(|w| w == b"obj").map(|p| lo + p).unwrap_or(lo);
        let mut data = &bytes[start..end];
        while let Some((last, rest)) = data.split_last() {
            if last.is_ascii_whitespace() {
                data = rest;
            } else {
                break;
            }
        }
        out.push((&bytes[obj..s], data));
        pos = end + 9;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn deflate(b: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(b).unwrap();
        e.finish().unwrap()
    }

    fn pdf_with_stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut v = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec();
        v.extend_from_slice(format!("3 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes());
        v.extend_from_slice(data);
        v.extend_from_slice(b"\nendstream\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n");
        v
    }

    const CLEAN: &[u8] = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";

    #[test]
    fn clean_pdf_passes() {
        assert_eq!(screen(CLEAN), Ok(()));
        let content = deflate(b"BT /F1 12 Tf 72 720 Td (Receipt total $42.00) Tj ET");
        assert_eq!(screen(&pdf_with_stream("/Filter /FlateDecode", &content)), Ok(()));
        // JPEG image stream isn't decoded.
        assert_eq!(screen(&pdf_with_stream("/Subtype /Image /Filter /DCTDecode", b"\xff\xd8\xff\xe0garbage")), Ok(()));
    }

    #[test]
    fn rejects_active_names_in_raw_file() {
        for (n, src) in [
            ("JavaScript", "<< /S /JavaScript /JS (app.alert(1)) >>"),
            ("OpenAction", "<< /Type /Catalog /OpenAction 4 0 R >>"),
            ("Launch", "<< /S /Launch /F (cmd.exe) >>"),
            ("EmbeddedFile", "<< /Type /EmbeddedFile >>"),
            ("AA", "<< /Type /Page /AA << /O 5 0 R >> >>"),
            ("RichMedia", "<< /Subtype /RichMedia >>"),
            ("XFA", "<< /AcroForm << /XFA 6 0 R >> >>"),
        ] {
            let pdf = format!("%PDF-1.7\n4 0 obj\n{src}\nendobj\n%%EOF");
            assert_eq!(screen(pdf.as_bytes()), Err(Reject::Active(n)), "{src}");
        }
        assert_eq!(screen(b"%PDF-1.7\n<< /JS (x) >>"), Err(Reject::Active("JS")));
    }

    #[test]
    fn rejects_hex_escaped_names() {
        assert_eq!(screen(b"%PDF-1.7\n<< /S /J#61vaScript >>"), Err(Reject::Active("JavaScript")));
        assert_eq!(screen(b"%PDF-1.7\n<< /#4f#70enAction 4 0 R >>"), Err(Reject::Active("OpenAction")));
    }

    #[test]
    fn similar_names_are_fine() {
        assert_eq!(screen(b"%PDF-1.7\n<< /JSON (x) /AAA 1 /Launcher 2 >>"), Ok(()));
    }

    #[test]
    fn rejects_inside_compressed_object_stream() {
        let objstm = deflate(b"4 0 5 40 << /Type /Action /S /JavaScript /JS (app.alert('x')) >> << /Type /Catalog >>");
        let pdf = pdf_with_stream("/Type /ObjStm /N 2 /First 8 /Filter /FlateDecode", &objstm);
        assert_eq!(screen(&pdf), Err(Reject::Active("JavaScript")));
        let pdf = pdf_with_stream("/Type /ObjStm /Filter [/FlateDecode]", &deflate(b"<< /OpenAction 9 0 R >>"));
        assert_eq!(screen(&pdf), Err(Reject::Active("OpenAction")));
    }

    #[test]
    fn rejects_undecodable_streams() {
        // Corrupt flate data.
        assert_eq!(screen(&pdf_with_stream("/Filter /FlateDecode", b"not zlib at all")), Err(Reject::Undecodable));
        // Filters we don't decode can hide names.
        assert_eq!(screen(&pdf_with_stream("/Filter /ASCII85Decode", b"<~87cURD]i,\"Ebo80~>")), Err(Reject::Undecodable));
        assert_eq!(screen(&pdf_with_stream("/Filter [/ASCIIHexDecode /FlateDecode]", b"78 9c")), Err(Reject::Undecodable));
        assert_eq!(screen(&pdf_with_stream("/Filter /LZWDecode", b"\x80\x0b")), Err(Reject::Undecodable));
    }

    #[test]
    fn rejects_bombs_encrypted_and_non_pdf() {
        let bomb = deflate(&vec![b'a'; (STREAM_CAP + 10) as usize]);
        assert_eq!(screen(&pdf_with_stream("/Filter /FlateDecode", &bomb)), Err(Reject::TooLarge));
        assert_eq!(screen(b"%PDF-1.7\ntrailer\n<< /Root 1 0 R /Encrypt 5 0 R >>"), Err(Reject::Encrypted));
        assert_eq!(screen(b"<html><script>alert(1)</script>"), Err(Reject::NotPdf));
        assert_eq!(screen(b"GIF89a %PDF-1.7"), Err(Reject::NotPdf));
    }
}
