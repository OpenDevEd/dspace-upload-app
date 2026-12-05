//! Metadata the scanning team typed into a PDF before upload: the year in the
//! document's Subject and the faculty in its Keywords (the Info dictionary, as
//! shown in a PDF reader's document properties). Only the Info dictionary is
//! read, not XMP.

use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Embedded {
    /// Info /Subject, as found (trimmed)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Info /Keywords, as found (trimmed)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keywords: Option<String>,
    /// The year taken from the subject, if it holds one (see `year_from`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<String>,
    /// Why the file could not be read, if it is a PDF and reading failed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Embedded {
    pub fn is_empty(&self) -> bool {
        self.subject.is_none() && self.keywords.is_none() && self.error.is_none()
    }

    /// The raw values, for the item's description, so they are kept even where a
    /// mapping to a field fails or the form has no such field.
    pub fn note(&self) -> Option<String> {
        let mut parts = vec![];
        if let Some(s) = &self.subject {
            parts.push(format!("Subject: {s}"));
        }
        if let Some(k) = &self.keywords {
            parts.push(format!("Keywords: {k}"));
        }
        (!parts.is_empty()).then(|| format!("Embedded PDF metadata: {}", parts.join("; ")))
    }
}

fn clean(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Read Subject and Keywords from a PDF. Other files give an empty result.
pub fn read(path: &Path) -> Embedded {
    let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return Embedded::default();
    }
    // the reader loads the whole file: leave very large scans alone
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        return Embedded { error: Some(format!("not read: larger than {} MB", MAX_BYTES / 1_000_000)), ..Default::default() };
    }
    // a malformed PDF may make the reader panic: the upload goes on without its metadata
    match std::panic::catch_unwind(|| lopdf::Document::load_metadata(path)) {
        Ok(Ok(m)) => {
            let subject = clean(m.subject);
            let year = subject.as_deref().and_then(year_from);
            Embedded { subject, keywords: clean(m.keywords), year, error: None }
        }
        Ok(Err(e)) => Embedded { error: Some(e.to_string()), ..Default::default() },
        Err(_) => Embedded { error: Some("the PDF could not be read".into()), ..Default::default() },
    }
}

/// PDFs larger than this are uploaded without reading their properties.
const MAX_BYTES: u64 = 300_000_000;

/// A year in the subject: "2015" gives 2015; an academic year such as
/// "2014-2015" or "2014/15" gives its later year (when the work was finished).
/// Anything else (no year, several unrelated years, implausible years) gives None.
pub fn year_from(s: &str) -> Option<String> {
    let this_year: u32 = chrono::Datelike::year(&chrono::Local::now()) as u32;
    let b = s.as_bytes();
    // runs of digits, with their positions
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            runs.push((start, i));
        } else {
            i += 1;
        }
    }
    let num = |(a, z): (usize, usize)| s[a..z].parse::<u32>().ok();
    let plausible = |y: u32| (1900..=this_year).contains(&y);
    match runs.as_slice() {
        [r] if r.1 - r.0 == 4 => num(*r).filter(|&y| plausible(y)).map(|y| y.to_string()),
        [r1, r2] if r1.1 - r1.0 == 4 && s[r1.1..r2.0].trim().chars().count() == 1
            && matches!(s[r1.1..r2.0].trim(), "-" | "/" | "–") =>
        {
            let y1 = num(*r1)?;
            let y2 = match r2.1 - r2.0 {
                4 => num(*r2)?,
                2 => y1 / 100 * 100 + num(*r2)?,
                _ => return None,
            };
            (y2 == y1 + 1 && plausible(y2)).then(|| y2.to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object, StringFormat};

    #[test]
    fn years() {
        assert_eq!(year_from("2015").as_deref(), Some("2015"));
        assert_eq!(year_from(" Année 1998 ").as_deref(), Some("1998"));
        assert_eq!(year_from("2014-2015").as_deref(), Some("2015"));
        assert_eq!(year_from("2014 / 2015").as_deref(), Some("2015"));
        assert_eq!(year_from("2014–15").as_deref(), Some("2015"));
        assert_eq!(year_from("2014-2016"), None);
        assert_eq!(year_from("2014, 2016"), None);
        assert_eq!(year_from("12345"), None);
        assert_eq!(year_from("1850"), None);
        assert_eq!(year_from("2211"), None);
        assert_eq!(year_from("Mémoire"), None);
        assert_eq!(year_from(""), None);
    }

    fn pdf_with(info: Option<lopdf::Dictionary>) -> std::path::PathBuf {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()]});
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1}));
        let catalog_id = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", catalog_id);
        if let Some(info) = info {
            let info_id = doc.add_object(info);
            doc.trailer.set("Info", info_id);
        }
        let dir = std::env::temp_dir().join(format!("pdfmeta-test-{}-{}", std::process::id(), rand_suffix()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pdf");
        doc.save(&path).unwrap();
        path
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    #[test]
    fn reads_subject_and_keywords() {
        let s = |t: &str| Object::String(t.as_bytes().to_vec(), StringFormat::Literal);
        let path = pdf_with(Some(dictionary! {"Subject" => s(" 2014-2015 "), "Keywords" => s("FSEA")}));
        let e = read(&path);
        assert_eq!(e.subject.as_deref(), Some("2014-2015"));
        assert_eq!(e.keywords.as_deref(), Some("FSEA"));
        assert_eq!(e.year.as_deref(), Some("2015"));
        assert_eq!(e.note().as_deref(), Some("Embedded PDF metadata: Subject: 2014-2015; Keywords: FSEA"));

        let path = pdf_with(None);
        assert!(read(&path).is_empty());
        assert_eq!(read(&path).note(), None);

        assert!(read(Path::new("x.docx")).is_empty());
        let bad = path.with_file_name("bad.pdf");
        std::fs::write(&bad, b"not a pdf").unwrap();
        assert!(read(&bad).error.is_some());
    }
}
