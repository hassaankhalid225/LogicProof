//! Snapshots and artefacts (L0, `IR_SPEC.md` §4.1), path normalisation (IR-07a) and the
//! `snapshot` hash.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{HashKind, Sha256Digest, Value, hash_value};
use unicode_normalization::UnicodeNormalization as _;

use crate::error::IrError;
use crate::fact::Fact;
use crate::project::Project;
use crate::provenance::{ArtefactFormat, Diagnostic};
use crate::version::ToolVersions;

/// A normalised relative artefact path (IR-07a): `/` separators, no leading `/` or `./`, no
/// empty, `.` or `..` segments, original case and Unicode form kept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArtefactPath(String);

impl ArtefactPath {
    /// Normalises a relative path.
    ///
    /// `\` is treated as a separator and becomes `/` (`DESIGN_NOTES.md` D-19). Leading `./`
    /// prefixes are removed. No Unicode normalisation is applied to the stored path.
    ///
    /// # Errors
    /// [`IrError::InvalidPath`] for an empty or absolute path (leading `/`, drive letter), an
    /// empty, `.` or `..` segment, or a NUL character.
    pub fn new(path: &str) -> Result<Self, IrError> {
        let invalid = |reason| IrError::InvalidPath {
            path: path.to_owned(),
            reason,
        };
        if path.contains('\0') {
            return Err(invalid("contains NUL"));
        }
        let unified = path.replace('\\', "/");
        if unified.starts_with('/') {
            return Err(invalid("absolute path"));
        }
        let mut rest = unified.as_str();
        while let Some(r) = rest.strip_prefix("./") {
            rest = r;
        }
        if rest.is_empty() {
            return Err(invalid("empty path"));
        }
        for (i, seg) in rest.split('/').enumerate() {
            match seg {
                "" => return Err(invalid("empty segment")),
                "." | ".." => return Err(invalid("'.' or '..' segment")),
                _ => {}
            }
            let b = seg.as_bytes();
            if i == 0 && b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
                return Err(invalid("absolute path (drive letter)"));
            }
        }
        Ok(Self(rest.to_owned()))
    }

    /// The normalised path.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Collision key for the duplicate check only (IR-07a): NFC, then each character
    /// upper-cased and lower-cased, then NFC again. This is at least as strict as Unicode
    /// simple case folding (it also merges e.g. `ß` and `ss`; `DESIGN_NOTES.md` D-19). It is
    /// never stored or hashed.
    pub fn collision_key(&self) -> String {
        let nfc: String = self.0.nfc().collect();
        let folded: String = nfc
            .chars()
            .flat_map(char::to_uppercase)
            .flat_map(char::to_lowercase)
            .collect();
        folded.nfc().collect()
    }
}

/// Checks that no two paths collide (equal, or equal after NFC + case folding; IR-07a).
///
/// # Errors
/// [`IrError::DuplicatePath`] naming the first colliding pair in path order.
pub fn check_distinct_paths<'a>(
    paths: impl IntoIterator<Item = &'a ArtefactPath>,
) -> Result<(), IrError> {
    let mut sorted: Vec<&ArtefactPath> = paths.into_iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut seen: BTreeMap<String, &ArtefactPath> = BTreeMap::new();
    for p in sorted {
        if let Some(first) = seen.insert(p.collision_key(), p) {
            return Err(IrError::DuplicatePath {
                first: first.0.clone(),
                second: p.0.clone(),
            });
        }
    }
    Ok(())
}

/// The `snapshot` hash (FR-008, IR-33): `H("snapshot", canonical JSON of
/// [[path, sha256-hex], ...])` with entries sorted by the UTF-8 bytes of the path.
///
/// # Errors
/// [`IrError::DuplicatePath`] if two paths collide (IR-07a).
pub fn snapshot_id<'a>(
    entries: impl IntoIterator<Item = (&'a ArtefactPath, &'a Sha256Digest)>,
) -> Result<Sha256Digest, IrError> {
    let mut entries: Vec<(&ArtefactPath, &Sha256Digest)> = entries.into_iter().collect();
    check_distinct_paths(entries.iter().map(|(p, _)| *p))?;
    entries.sort_by(|a, b| a.0.0.as_bytes().cmp(b.0.0.as_bytes()));
    let list = entries
        .into_iter()
        .map(|(p, h)| Value::Array(vec![p.0.clone().into(), h.to_hex().into()]))
        .collect();
    Ok(hash_value(HashKind::Snapshot, &Value::Array(list)))
}

/// How the input was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExportMethod {
    /// A user export from the engineering tool.
    UserExport,
    /// The export agent.
    Agent,
    /// A git repository.
    Git,
}

impl ExportMethod {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UserExport => "user-export",
            Self::Agent => "agent",
            Self::Git => "git",
        }
    }
}

/// One input file (`IR_SPEC.md` §4.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Artefact {
    /// Normalised relative path.
    pub path: ArtefactPath,
    /// Plain SHA-256 of the raw bytes (before BOM handling).
    pub sha256: Sha256Digest,
    /// Size in bytes.
    pub size: u64,
    /// Format.
    pub format: ArtefactFormat,
    /// Format keys (namespace URIs, `SchemaRevision` ...) by key name.
    pub format_keys: BTreeMap<String, BTreeSet<String>>,
    /// Diagnostics for this file.
    pub diagnostics: Vec<Diagnostic>,
}

/// One snapshot: L0 artefacts plus the L1–L3 project (IR-01).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Snapshot {
    /// Every input file.
    pub artefacts: Vec<Artefact>,
    /// How the input was obtained.
    pub export_method: Fact<ExportMethod>,
    /// Versions used to build the IR (IR-35).
    pub tool_versions: ToolVersions,
    /// The project.
    pub project: Project,
    /// Snapshot-level diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl Snapshot {
    /// The snapshot id (`snapshot` hash over the artefacts).
    ///
    /// # Errors
    /// As [`snapshot_id`].
    pub fn id(&self) -> Result<Sha256Digest, IrError> {
        snapshot_id(self.artefacts.iter().map(|a| (&a.path, &a.sha256)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> ArtefactPath {
        ArtefactPath::new(s).unwrap()
    }

    #[test]
    fn normalisation() {
        assert_eq!(p("a/b.xml").as_str(), "a/b.xml");
        assert_eq!(p("./a\\b.xml").as_str(), "a/b.xml");
        assert_eq!(p("Ä/ä.xml").as_str(), "Ä/ä.xml");
        for bad in [
            "", "/a", "\\a", "a//b", "a/", "a/./b", "a/../b", "..", ".", "./", "C:/x", "c:", "a\0b",
        ] {
            assert!(ArtefactPath::new(bad).is_err(), "{bad:?} accepted");
        }
        // A colon elsewhere is a normal character.
        assert_eq!(p("ab:/x").as_str(), "ab:/x");
    }

    #[test]
    fn duplicates_and_collisions() {
        assert!(check_distinct_paths(&[p("a.xml"), p("b.xml")]).is_ok());
        assert!(check_distinct_paths(&[p("a.xml"), p("A.XML")]).is_err());
        // NFC: precomposed vs decomposed e-acute.
        assert!(check_distinct_paths(&[p("caf\u{e9}.xml"), p("cafe\u{301}.xml")]).is_err());
        // Greek final sigma folds like sigma; Kelvin sign like k.
        assert!(check_distinct_paths(&[p("\u{3c2}"), p("\u{3c3}")]).is_err());
        assert!(check_distinct_paths(&[p("\u{212a}"), p("k")]).is_err());
        let e = check_distinct_paths(&[p("b"), p("B")]).unwrap_err();
        assert_eq!(
            e,
            IrError::DuplicatePath {
                first: "B".into(),
                second: "b".into()
            }
        );
    }

    #[test]
    fn snapshot_id_is_order_independent() {
        let h1 = lp_canon::sha256(b"one");
        let h2 = lp_canon::sha256(b"two");
        let (a, b) = (p("x/a.xml"), p("x/b.xml"));
        let id1 = snapshot_id([(&a, &h1), (&b, &h2)]).unwrap();
        let id2 = snapshot_id([(&b, &h2), (&a, &h1)]).unwrap();
        assert_eq!(id1, id2);
        let id3 = snapshot_id([(&a, &h2), (&b, &h1)]).unwrap();
        assert_ne!(id1, id3);
    }
}
