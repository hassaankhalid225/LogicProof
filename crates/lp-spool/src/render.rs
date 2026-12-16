//! The drawing job: LAD/FBD drawings of one program version for a server-built release pack
//! (ADR-0047; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-12).
//!
//! The server parses no vendor file (ADR-0029), so it cannot draw networks itself. For a
//! release it writes a job folder with `job.json` of schema [`RENDER_JOB_SCHEMA`]: the files
//! of the final version **exactly as the release checked them** against the signed change
//! record (a [`Tree`] built by [`tree_of_files`], the bytes as blobs), the hints file the
//! record names, and the pack language. `lp-analyzer render` reads it in its sandbox, ingests
//! the version with the shared pipeline, draws every graphical network with `lp-render`
//! (as `logicproof pack` does) and writes `out/drawings.json` ([`DRAWINGS_SCHEMA`]) or
//! `out/error.json`.
//!
//! The server reads the output with [`read_drawings`]: size cap, canonical form, the job hash,
//! a well-formed sandbox report, the files the analyzer read must be files of the job with the
//! same blob ids, and every drawing must pass [`check_svg`] (an allow-list of the elements and
//! attributes `lp-render` writes; no script, no link, no external reference), because the
//! drawings go into a signed pack whose pages people open in a browser and the analyzer
//! process is the one that parsed customer files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::job::JobError;
use crate::output::{
    OutputError, SandboxReport, canonical_value, check_sandbox_report, invalid, out_names,
    read_capped, read_refusal,
};
use crate::{ERROR_FILE, FileContent, Listing, Node, NodeKind, OUT_DIR, Tree, is_blob_id};

/// `schema` of a drawing job (`job.json`).
pub const RENDER_JOB_SCHEMA: &str = "logicproof.analyzer-render-job/1";

/// `schema` of `out/drawings.json`.
pub const DRAWINGS_SCHEMA: &str = "logicproof.analyzer-drawings/1";

/// The output file of a drawing job.
pub const DRAWINGS_FILE: &str = "drawings.json";

/// Pack languages a drawing job accepts (`lp_i18n::Lang`).
pub const LANGS: [&str; 2] = ["en", "de"];

/// Longest `origin` of a drawing (characters).
pub const MAX_ORIGIN_CHARS: usize = 512;

/// A drawing job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderJob {
    /// [`RENDER_JOB_SCHEMA`].
    pub schema: String,
    /// Version of the server that wrote the job (the analyzer refuses another version).
    pub tool_version: String,
    /// The program version to draw.
    pub version: Tree,
    /// Blob id of the hints file, if the analysis used one.
    pub hints: Option<String>,
    /// Language of the drawings' titles and descriptions (`en`, `de`).
    pub lang: String,
}

impl RenderJob {
    /// The canonical bytes of the job.
    ///
    /// # Errors
    /// A size is outside the canonical integer range.
    pub fn to_bytes(&self) -> Result<Vec<u8>, JobError> {
        let v = lp_canon::to_value(self).map_err(|e| JobError(e.to_string()))?;
        Ok(lp_canon::to_canonical_bytes(&v))
    }

    /// Reads a drawing job strictly (known members, canonical form, schema, a consistent
    /// tree, valid blob ids, a known language).
    ///
    /// # Errors
    /// What is wrong.
    pub fn parse(bytes: &[u8]) -> Result<Self, JobError> {
        let job: Self =
            serde_json::from_slice(bytes).map_err(|e| JobError(format!("job.json: {e}")))?;
        if job.to_bytes()? != bytes {
            return Err(JobError("job.json: not in canonical form".to_owned()));
        }
        job.check()?;
        Ok(job)
    }

    /// Checks the job.
    ///
    /// # Errors
    /// What is wrong.
    pub fn check(&self) -> Result<(), JobError> {
        if self.schema != RENDER_JOB_SCHEMA {
            return Err(JobError(format!(
                "schema {:?}, expected {RENDER_JOB_SCHEMA:?}",
                self.schema
            )));
        }
        self.version.check("version")?;
        if self.hints.as_deref().is_some_and(|h| !is_blob_id(h)) {
            return Err(JobError("hints: invalid blob id".to_owned()));
        }
        if !LANGS.contains(&self.lang.as_str()) {
            return Err(JobError(format!("lang {:?}: expected en or de", self.lang)));
        }
        Ok(())
    }
}

/// The tree of a version given as its files: `(path, blob id, length)`, paths with `/`.
/// Every folder on the way is a listed directory; nodes are in path order, parents first.
///
/// # Errors
/// An empty, absolute or `.`/`..` path segment, a path listed twice, a file where a folder
/// is needed, an invalid blob id.
pub fn tree_of_files(files: &[(String, String, u64)]) -> Result<Tree, JobError> {
    let bad = |m: String| JobError(m);
    let mut sorted: Vec<&(String, String, u64)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut nodes: Vec<Node> = Vec::new();
    let mut dirs: BTreeMap<String, u32> = BTreeMap::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (path, blob, len) in sorted {
        if !is_blob_id(blob) {
            return Err(bad(format!("{path}: invalid blob id")));
        }
        if !seen.insert(path) {
            return Err(bad(format!("{path}: listed twice")));
        }
        let segs: Vec<&str> = path.split('/').collect();
        if segs.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
            return Err(bad(format!("{path}: not a plain relative path")));
        }
        let mut parent: Option<u32> = None;
        let mut prefix = String::new();
        for (i, s) in segs.iter().enumerate() {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(s);
            let last = i + 1 == segs.len();
            if last {
                if dirs.contains_key(&prefix) {
                    return Err(bad(format!("{path}: is also a folder")));
                }
                nodes.push(Node {
                    parent,
                    name: (*s).to_owned(),
                    bad_name: false,
                    entry: NodeKind::File {
                        size: *len,
                        content: FileContent::Blob {
                            sha256: blob.clone(),
                            len: *len,
                        },
                    },
                });
            } else if let Some(&d) = dirs.get(&prefix) {
                parent = Some(d);
            } else {
                if seen.contains(prefix.as_str()) {
                    return Err(bad(format!("{prefix}: is a file and a folder")));
                }
                let idx = u32::try_from(nodes.len()).map_err(|_| bad("too many files".into()))?;
                nodes.push(Node {
                    parent,
                    name: (*s).to_owned(),
                    bad_name: false,
                    entry: NodeKind::Dir {
                        listing: Listing::Listed,
                    },
                });
                dirs.insert(prefix.clone(), idx);
                parent = Some(idx);
            }
        }
    }
    let tree = Tree {
        root: Listing::Listed,
        nodes,
    };
    tree.check("version")?;
    Ok(tree)
}

/// A file the analyzer read (path in the version, SHA-256).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadFile {
    /// Path in the version.
    pub path: String,
    /// SHA-256 (hex) of the bytes read.
    pub sha256: String,
}

/// One drawn network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    /// What it shows: `<block> network <n>` (as `logicproof pack` names it).
    pub origin: String,
    /// The SVG document (`lp-render`).
    pub svg: String,
}

/// `out/drawings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawings {
    /// [`DRAWINGS_SCHEMA`].
    pub schema: String,
    /// SHA-256 of the `job.json` bytes the analyzer read.
    pub job_sha256: String,
    /// `lp_render::RENDER_VERSION` of the analyzer that drew.
    pub render_version: String,
    /// The sandbox the analyzer ran in.
    pub sandbox: SandboxReport,
    /// Every file the analyzer's walk read, sorted by path.
    pub files: Vec<ReadFile>,
    /// The drawings, in the order `logicproof pack` adds them (blocks in model order,
    /// networks by ordinal).
    pub drawings: Vec<Drawing>,
}

/// What a drawing job produced, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProducedDrawings {
    /// Drawn.
    Done(Box<Drawings>),
    /// Refused (code from `output::REFUSAL_CODES`, cleaned detail).
    Refused {
        /// Stable code.
        code: String,
        /// Detail.
        detail: String,
    },
}

/// Server side: reads and checks `<job>/out/` of a drawing job.
///
/// # Errors
/// See [`OutputError`].
pub fn read_drawings(
    job_dir: &Path,
    job: &RenderJob,
    job_sha256: &str,
    cap: u64,
) -> Result<ProducedDrawings, OutputError> {
    let out = job_dir.join(OUT_DIR);
    let names = out_names(&out)?;
    if names == [ERROR_FILE] {
        let (code, detail) = read_refusal(&out, job_sha256)?;
        return Ok(ProducedDrawings::Refused { code, detail });
    }
    if names != [DRAWINGS_FILE] {
        return Err(invalid(format!(
            "out/ holds {names:?}, expected [{DRAWINGS_FILE:?}] or [{ERROR_FILE:?}]"
        )));
    }
    let bytes = read_capped(&out, DRAWINGS_FILE, cap)?;
    canonical_value(DRAWINGS_FILE, &bytes)?;
    let d: Drawings =
        serde_json::from_slice(&bytes).map_err(|e| invalid(format!("{DRAWINGS_FILE}: {e}")))?;
    if d.schema != DRAWINGS_SCHEMA {
        return Err(invalid(format!("{DRAWINGS_FILE}: schema")));
    }
    if d.job_sha256 != job_sha256 {
        return Err(invalid(format!("{DRAWINGS_FILE}: names another job")));
    }
    if d.render_version.len() > 64 || d.render_version.chars().any(char::is_control) {
        return Err(invalid(format!("{DRAWINGS_FILE}: render_version")));
    }
    check_sandbox_report(&d.sandbox)?;
    let given: BTreeMap<String, &str> = job.version.files().into_iter().collect();
    for f in &d.files {
        if given.get(&f.path).copied() != Some(f.sha256.as_str()) {
            return Err(invalid(format!(
                "{DRAWINGS_FILE}: file {:?} is not a file of the job",
                f.path
            )));
        }
    }
    for (i, x) in d.drawings.iter().enumerate() {
        if x.origin.is_empty()
            || x.origin.chars().count() > MAX_ORIGIN_CHARS
            || x.origin.chars().any(char::is_control)
        {
            return Err(invalid(format!("{DRAWINGS_FILE}: drawing {i}: origin")));
        }
        check_svg(&x.svg)
            .map_err(|e| invalid(format!("{DRAWINGS_FILE}: drawing {i} ({}): {e}", x.origin)))?;
    }
    Ok(ProducedDrawings::Done(Box::new(d)))
}

/// Elements `lp-render` writes (RD-02 writer, `crates/lp-render/src/svg.rs`).
const SVG_ELEMENTS: [&str; 12] = [
    "svg", "title", "desc", "g", "rect", "path", "polyline", "polygon", "circle", "ellipse",
    "line", "text",
];

/// Attributes `lp-render` writes. No `href`, no event handler, no `style`.
const SVG_ATTRIBUTES: [&str; 30] = [
    "xmlns",
    "role",
    "aria-labelledby",
    "aria-label",
    "viewBox",
    "width",
    "height",
    "font-family",
    "font-size",
    "font-weight",
    "id",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "d",
    "points",
    "transform",
    "fill",
    "stroke",
    "stroke-width",
    "stroke-dasharray",
    "text-anchor",
];

/// Further attributes: element marks of `lp-render` and XML whitespace handling.
const SVG_ATTRIBUTES_MORE: [&str; 2] = ["data-element", "xml:space"];

/// The only `xmlns` value.
const SVG_NS: &str = "http://www.w3.org/2000/svg";

fn name_end(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && (s[i].is_ascii_alphanumeric() || matches!(s[i], b'-' | b':' | b'_')) {
        i += 1;
    }
    i
}

/// Character data and attribute values: only the five predefined entities and decimal
/// character references, no `<`.
fn check_text(t: &str) -> Result<(), String> {
    if t.contains('<') {
        return Err("'<' in text".to_owned());
    }
    let mut rest = t;
    while let Some(p) = rest.find('&') {
        let tail = &rest[p..];
        let end = tail.find(';').ok_or("unterminated entity")?;
        let ent = &tail[1..end];
        let ok = matches!(ent, "amp" | "lt" | "gt" | "quot" | "apos" | "#39")
            || (ent.len() > 1
                && ent.len() <= 8
                && ent.starts_with('#')
                && ent[1..].bytes().all(|b| b.is_ascii_digit()));
        if !ok {
            return Err(format!("entity &{ent};"));
        }
        rest = &tail[end + 1..];
    }
    Ok(())
}

/// Checks that `svg` is one well-formed `<svg>` element made only of the elements and
/// attributes `lp-render` writes: no processing instruction, comment, CDATA or doctype, no
/// script, no `style`, no `href`/`xlink:href`, no event handler, no `url(` or `javascript:`
/// in any value. A drawing that fails is refused (the release is not created), never
/// cleaned up silently.
///
/// # Errors
/// What is not allowed, with its byte offset.
pub fn check_svg(svg: &str) -> Result<(), String> {
    let s = svg.as_bytes();
    let mut stack: Vec<&str> = Vec::new();
    let mut roots = 0;
    let mut i = 0;
    let mut text_start = 0;
    while i < s.len() {
        if s[i] != b'<' {
            i += 1;
            continue;
        }
        let text = &svg[text_start..i];
        if stack.is_empty() && !text.trim().is_empty() {
            return Err(format!("text outside the svg element at {text_start}"));
        }
        check_text(text).map_err(|e| format!("{e} at {text_start}"))?;
        let at = i;
        i += 1;
        let closing = s.get(i) == Some(&b'/');
        if closing {
            i += 1;
        }
        let ne = name_end(s, i);
        let name = &svg[i..ne];
        if !SVG_ELEMENTS.contains(&name) {
            return Err(format!("element {name:?} at {at} is not allowed"));
        }
        i = ne;
        if closing {
            if s.get(i) != Some(&b'>') || stack.pop() != Some(name) {
                return Err(format!("unbalanced </{name}> at {at}"));
            }
            i += 1;
            text_start = i;
            continue;
        }
        if stack.is_empty() {
            roots += 1;
            if name != "svg" || roots > 1 {
                return Err(format!("the document must be one <svg> element (at {at})"));
            }
        }
        // Attributes.
        let mut attrs: BTreeSet<&str> = BTreeSet::new();
        loop {
            let ws = i;
            while i < s.len() && s[i].is_ascii_whitespace() {
                i += 1;
            }
            match s.get(i) {
                Some(b'>') => {
                    stack.push(name);
                    i += 1;
                    break;
                }
                Some(b'/') if s.get(i + 1) == Some(&b'>') => {
                    i += 2;
                    break;
                }
                Some(_) if i > ws => {}
                _ => return Err(format!("malformed tag <{name}> at {at}")),
            }
            let ae = name_end(s, i);
            let attr = &svg[i..ae];
            if !(SVG_ATTRIBUTES.contains(&attr) || SVG_ATTRIBUTES_MORE.contains(&attr)) {
                return Err(format!("attribute {attr:?} at {i} is not allowed"));
            }
            if !attrs.insert(attr) {
                return Err(format!("attribute {attr:?} repeated at {i}"));
            }
            if s.get(ae) != Some(&b'=') || s.get(ae + 1) != Some(&b'"') {
                return Err(format!("attribute {attr:?} at {i}: expected =\"…\""));
            }
            let vs = ae + 2;
            let ve = svg[vs..]
                .find('"')
                .map(|p| vs + p)
                .ok_or_else(|| format!("unterminated value of {attr:?} at {i}"))?;
            let value = &svg[vs..ve];
            check_text(value).map_err(|e| format!("{e} in {attr:?} at {i}"))?;
            let lower = value.to_ascii_lowercase();
            if lower.contains("url(") || lower.contains("javascript:") {
                return Err(format!("value of {attr:?} at {i} is not allowed"));
            }
            if attr == "xmlns" && value != SVG_NS {
                return Err(format!("xmlns {value:?} at {i}"));
            }
            i = ve + 1;
        }
        text_start = i;
    }
    if !stack.is_empty() {
        return Err(format!("unclosed <{}>", stack.join("><")));
    }
    if roots != 1 {
        return Err("the document must be one <svg> element".to_owned());
    }
    if !svg[text_start..].trim().is_empty() {
        return Err(format!("text outside the svg element at {text_start}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    #[test]
    fn tree_of_files_lists_folders_before_their_files() {
        let t = tree_of_files(&[
            ("b/x.xml".to_owned(), sha('a'), 3),
            ("a.scl".to_owned(), sha('b'), 1),
            ("b/c/y.xml".to_owned(), sha('c'), 2),
        ])
        .unwrap();
        assert_eq!(
            t.files(),
            vec![
                ("a.scl".to_owned(), sha('b').as_str()),
                ("b/c/y.xml".to_owned(), sha('c').as_str()),
                ("b/x.xml".to_owned(), sha('a').as_str()),
            ]
        );
        for bad in [
            vec![(String::new(), sha('a'), 1)],
            vec![("../x".to_owned(), sha('a'), 1)],
            vec![("/x".to_owned(), sha('a'), 1)],
            vec![("a//x".to_owned(), sha('a'), 1)],
            vec![("x".to_owned(), "nothex".to_owned(), 1)],
            vec![("x".to_owned(), sha('a'), 1), ("x".to_owned(), sha('b'), 1)],
            vec![
                ("x".to_owned(), sha('a'), 1),
                ("x/y".to_owned(), sha('b'), 1),
            ],
        ] {
            assert!(tree_of_files(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn render_jobs_round_trip_and_refuse_unknown_languages() {
        let job = RenderJob {
            schema: RENDER_JOB_SCHEMA.to_owned(),
            tool_version: "0.1.0".to_owned(),
            version: tree_of_files(&[("p/a.xml".to_owned(), sha('a'), 3)]).unwrap(),
            hints: None,
            lang: "de".to_owned(),
        };
        let b = job.to_bytes().unwrap();
        assert_eq!(RenderJob::parse(&b).unwrap(), job);
        let mut fr = job.clone();
        fr.lang = "fr".to_owned();
        assert!(RenderJob::parse(&fr.to_bytes().unwrap()).is_err());
        let mut other = job;
        other.schema = crate::job::JOB_SCHEMA.to_owned();
        assert!(RenderJob::parse(&other.to_bytes().unwrap()).is_err());
        assert!(RenderJob::parse(b"{\"schema\":1}").is_err());
    }

    const GOOD: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" role=\"img\" viewBox=\"0 0 10 10\"><title id=\"t\">A &amp; B &#39;x&#39;</title>\n<g data-element=\"E1\"><path d=\"M0 0H5\" stroke=\"#111827\"/><text x=\"1\" y=\"2\" xml:space=\"preserve\">#In1 &lt; 2</text>\n</g>\n</svg>\n";

    #[test]
    fn svg_check_accepts_what_lp_render_writes() {
        check_svg(GOOD).unwrap();
        for f in std::fs::read_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../lp-render/tests/golden"
        ))
        .unwrap()
        {
            let p = f.unwrap().path();
            if p.extension().is_some_and(|e| e == "svg") {
                let t = std::fs::read_to_string(&p).unwrap();
                check_svg(&t).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            }
        }
    }

    #[test]
    fn svg_check_refuses_active_or_foreign_content() {
        for bad in [
            "",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><a href=\"https://example.invalid\"></a></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><g style=\"x\"></g></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect fill=\"url(https://x.invalid/#a)\"/></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect fill=\"javascript:x\"/></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><foreignObject></foreignObject></svg>",
            "<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            "<!DOCTYPE svg><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><!-- c --></svg>",
            "<svg xmlns=\"http://www.w3.org/1999/xhtml\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><g></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg><svg></svg>",
            "x<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><text>&xxe;</text></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" x=\"1\" x=\"2\"></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><text x='1'>a</text></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect x=\"1\"y=\"2\"/></svg>",
        ] {
            assert!(check_svg(bad).is_err(), "{bad}");
        }
    }
}
