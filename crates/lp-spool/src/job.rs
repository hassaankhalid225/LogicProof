//! The job description (`job.json`, schema `logicproof.analyzer-job/1`, or `/2` with graph
//! size settings other than the defaults, ADR-0060).
//!
//! A job names the two input folders as [`Tree`]s (what a directory listing showed, entry by
//! entry, with the files as blob ids), and the register, hints and vendor-compare list as blob
//! ids. No path of the server host appears in it: names are only names, never joined into a
//! path by the analyzer. The bytes are canonical JSON (`lp-canon`), so the job's SHA-256
//! identifies it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::is_blob_id;

/// `schema` of a job with the default graph size settings (no `limits` member).
pub const JOB_SCHEMA: &str = "logicproof.analyzer-job/1";
/// `schema` of a job with graph size settings other than the defaults: schema 1 plus the
/// member `limits` (ADR-0060). A job with the default settings keeps schema 1 and its bytes.
pub const JOB_SCHEMA_V2: &str = "logicproof.analyzer-job/2";

/// Maximum size of `job.json` the analyzer reads (bytes).
pub const MAX_JOB_BYTES: u64 = 64 * 1024 * 1024;

/// One analysis job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    /// [`JOB_SCHEMA`].
    pub schema: String,
    /// Version of the server that wrote the job; the analyzer refuses another version (the
    /// result would not be the one `logicproof verify` of this version re-computes).
    pub tool_version: String,
    /// The old folder.
    pub old: Tree,
    /// The new folder.
    pub new: Tree,
    /// Blob id of the safety-function register file.
    pub register: String,
    /// Blob id of the hints file, if any.
    pub hints: Option<String>,
    /// The typed vendor-compare list, if any.
    pub vendor_compare: Option<VendorCompareInput>,
    /// The graph size settings (`analysis.max_counted_nodes`, `analysis.is_clone_budget`) when
    /// they are not the defaults; then the schema is [`JOB_SCHEMA_V2`] (ADR-0060). Absent:
    /// the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<JobLimits>,
}

/// The graph size settings of a job (ADR-0060).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobLimits {
    /// `analysis.max_counted_nodes`.
    pub max_counted_nodes: u64,
    /// `analysis.is_clone_budget`.
    pub is_clone_budget: u64,
}

impl JobLimits {
    /// As the record binding names them.
    pub const fn analysis(self) -> lp_evidence::AnalysisLimits {
        lp_evidence::AnalysisLimits {
            max_counted_nodes: self.max_counted_nodes,
            is_clone_budget: self.is_clone_budget,
        }
    }

    /// The job form of `l`: `None` for the defaults.
    pub fn of(l: lp_evidence::AnalysisLimits) -> Option<Self> {
        l.non_default().map(|l| Self {
            max_counted_nodes: l.max_counted_nodes,
            is_clone_budget: l.is_clone_budget,
        })
    }
}

/// A typed vendor-compare list and who typed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorCompareInput {
    /// Blob id of the list file.
    pub list: String,
    /// Who typed it, as bound into the record (`typed_by`). In the server this is the
    /// authenticated author's pseudonymous id.
    pub typed_by: String,
}

/// A folder as listed: the root listing and every entry below it, parents before children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    /// Whether the root could be listed.
    pub root: Listing,
    /// Every entry; [`Node::parent`] indexes this list.
    pub nodes: Vec<Node>,
}

/// One directory entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Index of the parent directory node; `None` for an entry of the root.
    pub parent: Option<u32>,
    /// The name (lossy when [`Node::bad_name`]).
    pub name: String,
    /// The name is not valid UTF-8 (`name` is its lossy form).
    pub bad_name: bool,
    /// What the entry is.
    pub entry: NodeKind,
}

/// The kind of an entry, as `lstat` reported it (links are never followed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum NodeKind {
    /// A directory and whether its entries were listed.
    Dir {
        /// The listing.
        listing: Listing,
    },
    /// A regular file.
    File {
        /// Size as listed.
        size: u64,
        /// What reading it gave.
        content: FileContent,
    },
    /// A symbolic link (not followed; target not recorded).
    Symlink,
    /// Anything else (device, socket, FIFO).
    Other,
}

/// Whether a directory was listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Listing {
    /// Listed; its entries are the nodes whose parent it is.
    Listed,
    /// Not listed: intake never lists it (hidden, too deep, name not UTF-8).
    NotListed,
    /// Listing failed with this message (an I/O error kind, no path).
    Error {
        /// The message.
        message: String,
    },
}

/// What reading a file gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case", deny_unknown_fields)]
pub enum FileContent {
    /// Read: the bytes are the blob.
    Blob {
        /// Blob id (SHA-256 of the bytes).
        sha256: String,
        /// Number of bytes read.
        len: u64,
    },
    /// Not read: intake never reads it (over the per-file ceiling, name not UTF-8).
    NotRead,
    /// Reading failed.
    Error {
        /// Why.
        failure: ReadFailure,
    },
}

/// Why a file could not be read (as `lp_intake::source::ReadError`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ReadFailure {
    /// An I/O error kind (message only; no path).
    Io {
        /// The message.
        message: String,
    },
    /// Larger than the per-file ceiling (it grew while it was read).
    TooLarge,
    /// The entry changed between listing and reading.
    Changed,
}

/// Why a job is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobError(pub String);

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JobError {}

fn bad(m: impl Into<String>) -> JobError {
    JobError(m.into())
}

impl Tree {
    /// The path of node `i` (names joined with `/`), or `None` if a name on the way is not
    /// valid UTF-8.
    pub fn path_of(&self, i: usize) -> Option<String> {
        let mut segs = Vec::new();
        let mut cur = Some(i);
        while let Some(c) = cur {
            let n = self.nodes.get(c)?;
            if n.bad_name {
                return None;
            }
            segs.push(n.name.as_str());
            cur = n.parent.and_then(|p| usize::try_from(p).ok());
        }
        segs.reverse();
        Some(segs.join("/"))
    }

    /// Every file that was read: (path, blob id), in node order.
    pub fn files(&self) -> Vec<(String, &str)> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match &n.entry {
                NodeKind::File {
                    content: FileContent::Blob { sha256, .. },
                    ..
                } => self.path_of(i).map(|p| (p, sha256.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Every blob id the tree names.
    pub fn blobs(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().filter_map(|n| match &n.entry {
            NodeKind::File {
                content: FileContent::Blob { sha256, .. },
                ..
            } => Some(sha256.as_str()),
            _ => None,
        })
    }

    pub(crate) fn check(&self, side: &str) -> Result<(), JobError> {
        if matches!(self.root, Listing::NotListed) {
            return Err(bad(format!("{side}: the root must be listed or failed")));
        }
        let mut seen: BTreeSet<(Option<u32>, &str, bool)> = BTreeSet::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if let Some(p) = n.parent {
                let pi = usize::try_from(p).map_err(|_| bad("parent index"))?;
                if pi >= i {
                    return Err(bad(format!("{side}: node {i}: parent after child")));
                }
                match self.nodes.get(pi).map(|x| &x.entry) {
                    Some(NodeKind::Dir {
                        listing: Listing::Listed,
                    }) => {}
                    _ => {
                        return Err(bad(format!(
                            "{side}: node {i}: parent is not a listed directory"
                        )));
                    }
                }
            } else if !matches!(self.root, Listing::Listed) {
                return Err(bad(format!("{side}: node {i}: the root was not listed")));
            }
            if !seen.insert((n.parent, n.name.as_str(), n.bad_name)) {
                return Err(bad(format!("{side}: node {i}: duplicate name")));
            }
            if let NodeKind::File {
                content: FileContent::Blob { sha256, .. },
                ..
            } = &n.entry
                && !is_blob_id(sha256)
            {
                return Err(bad(format!("{side}: node {i}: invalid blob id")));
            }
        }
        Ok(())
    }
}

impl Job {
    /// The canonical bytes of the job.
    ///
    /// # Errors
    /// A size is outside the canonical integer range.
    pub fn to_bytes(&self) -> Result<Vec<u8>, JobError> {
        let v = lp_canon::to_value(self).map_err(|e| bad(e.to_string()))?;
        Ok(lp_canon::to_canonical_bytes(&v))
    }

    /// Reads a job strictly: known members only, canonical form, the schema, consistent trees
    /// (parents before children and listed, no duplicate names) and valid blob ids.
    ///
    /// # Errors
    /// What is wrong.
    pub fn parse(bytes: &[u8]) -> Result<Self, JobError> {
        let job: Self = serde_json::from_slice(bytes).map_err(|e| bad(format!("job.json: {e}")))?;
        if job.to_bytes()? != bytes {
            return Err(bad("job.json: not in canonical form"));
        }
        job.check()?;
        Ok(job)
    }

    /// Checks the job.
    ///
    /// # Errors
    /// What is wrong.
    pub fn check(&self) -> Result<(), JobError> {
        let want = if self.limits.is_some() {
            JOB_SCHEMA_V2
        } else {
            JOB_SCHEMA
        };
        if self.schema != want {
            return Err(bad(format!("schema {:?}, expected {want:?}", self.schema)));
        }
        if let Some(l) = self.limits {
            let a = l.analysis();
            if a.is_default() {
                return Err(bad("limits: the defaults are written as no limits member"));
            }
            a.check()
                .map_err(|e| bad(format!("limits: {}", e.join("; "))))?;
        }
        self.old.check("old")?;
        self.new.check("new")?;
        let blob_ok = |b: &str, what: &str| {
            if is_blob_id(b) {
                Ok(())
            } else {
                Err(bad(format!("{what}: invalid blob id")))
            }
        };
        blob_ok(&self.register, "register")?;
        if let Some(h) = &self.hints {
            blob_ok(h, "hints")?;
        }
        if let Some(v) = &self.vendor_compare {
            blob_ok(&v.list, "vendor_compare.list")?;
        }
        Ok(())
    }

    /// The schema a job with these `limits` has: [`JOB_SCHEMA_V2`] with limits, else
    /// [`JOB_SCHEMA`].
    pub const fn schema_for(limits: Option<JobLimits>) -> &'static str {
        if limits.is_some() {
            JOB_SCHEMA_V2
        } else {
            JOB_SCHEMA
        }
    }

    /// The graph size settings of the job (the defaults when it has none).
    pub fn analysis_limits(&self) -> lp_evidence::AnalysisLimits {
        self.limits
            .map_or(lp_evidence::AnalysisLimits::DEFAULT, JobLimits::analysis)
    }

    /// Every blob id the job names (with repetitions).
    pub fn blobs(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.old.blobs().chain(self.new.blobs()).collect();
        out.push(&self.register);
        out.extend(self.hints.as_deref());
        out.extend(self.vendor_compare.as_ref().map(|v| v.list.as_str()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    fn job() -> Job {
        let tree = Tree {
            root: Listing::Listed,
            nodes: vec![
                Node {
                    parent: None,
                    name: "safety".to_owned(),
                    bad_name: false,
                    entry: NodeKind::Dir {
                        listing: Listing::Listed,
                    },
                },
                Node {
                    parent: Some(0),
                    name: "Main.scl".to_owned(),
                    bad_name: false,
                    entry: NodeKind::File {
                        size: 3,
                        content: FileContent::Blob {
                            sha256: sha('a'),
                            len: 3,
                        },
                    },
                },
                Node {
                    parent: None,
                    name: "link".to_owned(),
                    bad_name: false,
                    entry: NodeKind::Symlink,
                },
            ],
        };
        Job {
            schema: JOB_SCHEMA.to_owned(),
            tool_version: "0.1.0".to_owned(),
            old: tree.clone(),
            new: tree,
            register: sha('b'),
            hints: None,
            vendor_compare: Some(VendorCompareInput {
                list: sha('c'),
                typed_by: "p-1".to_owned(),
            }),
            limits: None,
        }
    }

    #[test]
    fn limits_need_schema_2_and_valid_values() {
        let j = job();
        let b = j.to_bytes().unwrap();
        assert!(!String::from_utf8(b).unwrap().contains("limits"));
        let mut j = job();
        j.limits = Some(JobLimits {
            max_counted_nodes: 6_000_000,
            is_clone_budget: 5_000_000,
        });
        assert!(j.check().is_err(), "schema 1 with limits");
        j.schema = Job::schema_for(j.limits).to_owned();
        assert_eq!(j.schema, JOB_SCHEMA_V2);
        let b = j.to_bytes().unwrap();
        assert_eq!(Job::parse(&b).unwrap(), j);
        assert_eq!(j.analysis_limits().max_counted_nodes, 6_000_000);
        // Schema 2 without limits, default limits, out-of-range limits.
        let mut k = j.clone();
        k.limits = None;
        assert!(k.check().is_err());
        let mut k = j.clone();
        k.limits = JobLimits::of(lp_evidence::AnalysisLimits::DEFAULT);
        assert!(k.limits.is_none());
        k.limits = Some(JobLimits {
            max_counted_nodes: 5_000_000,
            is_clone_budget: 5_000_000,
        });
        assert!(k.check().is_err());
        for bad in [0, 999, 100_000_001] {
            let mut k = j.clone();
            k.limits = Some(JobLimits {
                max_counted_nodes: bad,
                is_clone_budget: 5_000_000,
            });
            assert!(k.check().is_err(), "{bad}");
            k.limits = Some(JobLimits {
                max_counted_nodes: 5_000_000,
                is_clone_budget: bad,
            });
            assert!(k.check().is_err(), "{bad}");
        }
        // Unknown member inside limits.
        let text = String::from_utf8(b).unwrap();
        assert!(
            Job::parse(
                text.replace("\"is_clone_budget\"", "\"x\":1,\"is_clone_budget\"")
                    .as_bytes()
            )
            .is_err()
        );
    }

    #[test]
    fn round_trip_is_canonical_and_strict() {
        let j = job();
        let b = j.to_bytes().unwrap();
        assert_eq!(Job::parse(&b).unwrap(), j);
        assert_eq!(
            j.old.files(),
            vec![("safety/Main.scl".to_owned(), &*sha('a'))]
        );
        // Not canonical (whitespace), unknown member, wrong schema.
        let mut spaced = b.clone();
        spaced.push(b' ');
        assert!(Job::parse(&spaced).is_err());
        let text = String::from_utf8(b).unwrap();
        assert!(Job::parse(text.replacen('{', "{\"extra\":1,", 1).as_bytes()).is_err());
        assert!(Job::parse(text.replace(JOB_SCHEMA, "x/1").as_bytes()).is_err());
    }

    #[test]
    fn inconsistent_trees_and_blob_ids_are_refused() {
        let mut j = job();
        j.old.nodes[1].parent = Some(2); // parent is a link
        assert!(j.check().is_err());
        let mut j = job();
        j.old.nodes[0].parent = Some(1); // parent after child
        assert!(j.check().is_err());
        let mut j = job();
        j.old.nodes[2].name = "safety".to_owned(); // duplicate
        assert!(j.check().is_err());
        let mut j = job();
        j.register = "../../etc/passwd".to_owned();
        assert!(j.check().is_err());
        let mut j = job();
        if let NodeKind::File { content, .. } = &mut j.new.nodes[1].entry {
            *content = FileContent::Blob {
                sha256: "../x".to_owned(),
                len: 1,
            };
        }
        assert!(j.check().is_err());
        let mut j = job();
        j.new.root = Listing::NotListed;
        assert!(j.check().is_err());
    }
}
