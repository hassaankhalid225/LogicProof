//! Format detection (ARCHITECTURE §8.2: by content, never by the extension alone).
//!
//! - XML formats by their root element: SimaticML (`Document` or `SW.*`, research/08 §1.1),
//!   L5X (`RSLogix5000Content`, research/08 §3; read by `lp-l5x`); L5K text → not supported.
//! - Text formats by extension **and** content: the bytes must be text (no NUL in the first
//!   64 KiB). `.s7dcl`/`.s7res` → SIMATIC SD; `.scl` → SCL source; `.db`/`.udt` → SCL source
//!   only if they contain the matching block keyword (`DATA_BLOCK` / `TYPE`; TIA's use of these
//!   extensions for DB and UDT sources is UNVERIFIED); `.st` → IEC ST.
//! - ZIP archives (by magic number or extension) are recognised and not read
//!   (`lp-model/DESIGN_NOTES.md` LM-15).

use lp_ir::{ArtefactFormat, Severity};

/// How intake treats a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Read and lowered.
    Read,
    /// Recognised format that is not supported (yet); not read.
    NotSupported,
    /// No known format; listed only.
    Unrecognised,
    /// Not read at all (link, limit, name, I/O, path collision ...).
    Skipped,
}

impl Status {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::NotSupported => "not-supported",
            Self::Unrecognised => "unrecognised",
            Self::Skipped => "skipped",
        }
    }
}

/// The result of detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// Recognised format.
    pub format: Option<ArtefactFormat>,
    /// Treatment.
    pub status: Status,
    /// Why (empty when read).
    pub reason: String,
    /// Severity of not reading it.
    pub severity: Severity,
}

const SNIFF: usize = 64 * 1024;

fn head(bytes: &[u8]) -> &[u8] {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    b.get(..b.len().min(SNIFF)).unwrap_or(b)
}

fn is_text(bytes: &[u8]) -> bool {
    !head(bytes).contains(&0)
}

/// The root element name of an XML document, if the bytes start like one (after an XML
/// declaration, processing instructions, comments and a DOCTYPE).
pub fn xml_root(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(head(bytes));
    let mut rest: &str = &text;
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<?") {
            rest = r.get(r.find("?>")? + 2..)?;
        } else if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.get(r.find("-->")? + 3..)?;
        } else if let Some(r) = rest.strip_prefix("<!") {
            // DOCTYPE (rejected later by lp-xml); skip an internal subset if present.
            let close = r.find('>')?;
            let open = r.find('[');
            rest = match open {
                Some(o) if o < close => {
                    let end = r.get(o..)?.find(']')? + o;
                    let gt = r.get(end..)?.find('>')? + end;
                    r.get(gt + 1..)?
                }
                _ => r.get(close + 1..)?,
            };
        } else {
            let r = rest.strip_prefix('<')?;
            let name: String = r
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
                .collect();
            return (!name.is_empty()).then_some(name);
        }
    }
}

fn contains_keyword(bytes: &[u8], keywords: &[&str]) -> bool {
    let text = String::from_utf8_lossy(head(bytes)).to_ascii_uppercase();
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|w| keywords.contains(&w))
}

fn read(format: ArtefactFormat) -> Detection {
    Detection {
        format: Some(format),
        status: Status::Read,
        reason: String::new(),
        severity: Severity::Info,
    }
}

fn other(format: Option<ArtefactFormat>, status: Status, reason: &str, sev: Severity) -> Detection {
    Detection {
        format,
        status,
        reason: reason.to_owned(),
        severity: sev,
    }
}

/// Detects the format of a file from its name and bytes.
pub fn detect(name: &str, bytes: &[u8]) -> Detection {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let versioned = |prefix: &str| {
        ext.strip_prefix(prefix)
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
    };
    if versioned("zap") || versioned("ap") {
        // TIA Portal project archives (`.zapNN`) and projects (`.apNN`); extension-based,
        // UNVERIFIED beyond the observed `.zap17` (a ZIP container) in a public sample.
        return other(
            None,
            Status::NotSupported,
            "tia-project-not-supported: TIA Portal projects and project archives are not read; \
             export the blocks, types and tag tables (SimaticML or SIMATIC SD)",
            Severity::Warning,
        );
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") || ext == "zip" {
        return other(
            None,
            Status::NotSupported,
            "archive-not-supported: ZIP archives are not read; unpack the archive into the folder",
            Severity::Warning,
        );
    }
    if ext == "s7res" && is_text(bytes) {
        return read(ArtefactFormat::SimaticSdRes);
    }
    if let Some(root) = xml_root(bytes) {
        if root == "Document" || root.starts_with("SW.") {
            return read(ArtefactFormat::SimaticMl);
        }
        if root == "RSLogix5000Content" {
            return read(ArtefactFormat::L5x);
        }
        if ext == "xml" || ext == "l5x" {
            return other(
                None,
                Status::Unrecognised,
                &format!("unrecognised-xml-root:{root}"),
                Severity::Info,
            );
        }
    }
    if !is_text(bytes) {
        let sev = if matches!(ext.as_str(), "scl" | "st" | "s7dcl") {
            Severity::Warning
        } else {
            Severity::Info
        };
        return other(None, Status::Unrecognised, "binary-content", sev);
    }
    match ext.as_str() {
        "s7dcl" => read(ArtefactFormat::SimaticSdDcl),
        "scl" => read(ArtefactFormat::SclSource),
        "db" if contains_keyword(bytes, &["DATA_BLOCK"]) => read(ArtefactFormat::SclSource),
        "udt" if contains_keyword(bytes, &["TYPE"]) => read(ArtefactFormat::SclSource),
        "st" => read(ArtefactFormat::StSource),
        "l5k" => other(
            None,
            Status::NotSupported,
            "format-not-supported: Rockwell L5K text exports are not read (export the project \
             or components as L5X)",
            Severity::Warning,
        ),
        "awl" | "stl" => other(
            None,
            Status::NotSupported,
            "format-not-supported: STL sources are not read (export the blocks as SimaticML)",
            Severity::Warning,
        ),
        _ => other(
            None,
            Status::Unrecognised,
            "unrecognised-format",
            Severity::Info,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_roots() {
        assert_eq!(
            xml_root(b"\xEF\xBB\xBF<?xml version=\"1.0\"?>\n<!-- c --><Document>").as_deref(),
            Some("Document")
        );
        assert_eq!(
            xml_root(b"<!DOCTYPE d [<!ENTITY x \"y\">]><Document/>").as_deref(),
            Some("Document")
        );
        assert_eq!(
            xml_root(b"<SW.Blocks.FB ID=\"0\">").as_deref(),
            Some("SW.Blocks.FB")
        );
        assert_eq!(xml_root(b"FUNCTION_BLOCK x"), None);
        assert_eq!(xml_root(b"<?xml"), None);
    }

    #[test]
    fn detection_by_content_and_extension() {
        assert_eq!(
            detect("a.xml", b"<Document/>").format,
            Some(ArtefactFormat::SimaticMl)
        );
        assert_eq!(
            detect("noext", b"<Document/>").format,
            Some(ArtefactFormat::SimaticMl)
        );
        let l5x = detect("p.L5X", b"<RSLogix5000Content/>");
        assert_eq!(l5x.status, Status::Read);
        assert_eq!(l5x.format, Some(ArtefactFormat::L5x));
        let l5k = detect("p.L5K", b"IE_VER := 2.25;\n");
        assert_eq!(l5k.status, Status::NotSupported);
        assert_eq!(l5k.format, None);
        assert_eq!(detect("x.xml", b"<Hmi/>").status, Status::Unrecognised);
        assert_eq!(
            detect("a.scl", b"FUNCTION_BLOCK \"A\"").format,
            Some(ArtefactFormat::SclSource)
        );
        assert_eq!(detect("a.scl", b"\0\0").status, Status::Unrecognised);
        assert_eq!(
            detect("cache.db", b"SQLite format 3").status,
            Status::Unrecognised
        );
        assert_eq!(
            detect("d.db", b"DATA_BLOCK \"D\" BEGIN END_DATA_BLOCK").format,
            Some(ArtefactFormat::SclSource)
        );
        assert_eq!(
            detect("x.zip", b"PK\x03\x04..").status,
            Status::NotSupported
        );
        assert_eq!(
            detect("x.bin", b"PK\x03\x04..").status,
            Status::NotSupported
        );
        assert!(
            detect("p.zap17", b"PK\x03\x04..")
                .reason
                .starts_with("tia-project")
        );
        assert!(detect("p.ap20", b"").reason.starts_with("tia-project"));
        assert!(!detect("p.apx", b"").reason.starts_with("tia-project"));
        assert_eq!(
            detect("f.s7dcl", b"FUNCTION_BLOCK").format,
            Some(ArtefactFormat::SimaticSdDcl)
        );
        assert_eq!(
            detect("f.s7res", b"<root />").format,
            Some(ArtefactFormat::SimaticSdRes)
        );
        assert_eq!(detect("README.md", b"# hi").status, Status::Unrecognised);
    }
}
