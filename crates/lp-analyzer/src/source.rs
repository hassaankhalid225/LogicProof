//! [`SpoolSource`]: an `lp_intake::Source` over a captured [`Tree`] and its blob folder.
//!
//! It answers every listing and read exactly as `lp_intake::FsSource` answered the server's
//! capture (`lp_spool::capture`), so intake's walk over a job gives the same inventory as a
//! walk over the original folder (tested in `tests/spool.rs`). Names are only compared, never
//! turned into paths: the only files it opens are `blobs/<sha256>`, whose names are checked
//! hex digests, and every blob is re-hashed when read.

use std::io::Read as _;
use std::path::PathBuf;

use lp_intake::source::{DirEntry, EntryKind, ReadError, Source};
use lp_spool::{FileContent, Listing, NodeKind, ReadFailure, Tree, is_blob_id};

/// Message for an entry the capture did not record (only reachable if intake's walk rules
/// change without the capture following).
const NOT_CAPTURED: &str = "not captured by lp-server";

/// A captured folder.
#[derive(Debug)]
pub struct SpoolSource<'a> {
    tree: &'a Tree,
    blobs: PathBuf,
    root_children: Vec<usize>,
    children: Vec<Vec<usize>>,
}

impl<'a> SpoolSource<'a> {
    /// A source over `tree`, reading file bytes from `blobs`.
    pub fn new(tree: &'a Tree, blobs: impl Into<PathBuf>) -> Self {
        let mut root_children = Vec::new();
        let mut children = vec![Vec::new(); tree.nodes.len()];
        for (i, n) in tree.nodes.iter().enumerate() {
            match n.parent.and_then(|p| usize::try_from(p).ok()) {
                None => root_children.push(i),
                Some(p) => {
                    if let Some(c) = children.get_mut(p) {
                        c.push(i);
                    }
                }
            }
        }
        Self {
            tree,
            blobs: blobs.into(),
            root_children,
            children,
        }
    }

    /// The node at `segs` (valid names only).
    fn find(&self, segs: &[String]) -> Option<usize> {
        let mut level = &self.root_children;
        let mut found = None;
        for s in segs {
            let i = *level.iter().find(|&&i| {
                self.tree
                    .nodes
                    .get(i)
                    .is_some_and(|n| !n.bad_name && n.name == *s)
            })?;
            found = Some(i);
            level = self.children.get(i)?;
        }
        found
    }

    fn kind(&self, i: usize) -> EntryKind {
        match self.tree.nodes.get(i).map(|n| &n.entry) {
            Some(NodeKind::Dir { .. }) => EntryKind::Dir,
            Some(NodeKind::File { size, .. }) => EntryKind::File { size: *size },
            Some(NodeKind::Symlink) => EntryKind::Symlink,
            Some(NodeKind::Other) | None => EntryKind::Other,
        }
    }

    fn entries(&self, idx: &[usize]) -> Vec<DirEntry> {
        idx.iter()
            .filter_map(|&i| {
                let n = self.tree.nodes.get(i)?;
                Some(DirEntry {
                    name: if n.bad_name {
                        Err(n.name.clone())
                    } else {
                        Ok(n.name.clone())
                    },
                    kind: self.kind(i),
                })
            })
            .collect()
    }

    fn read_blob(&self, id: &str, len: u64) -> Result<Vec<u8>, ReadError> {
        let broken = || ReadError::Io("blob does not match the job".to_owned());
        if !is_blob_id(id) {
            return Err(broken());
        }
        let path = self.blobs.join(id);
        let meta =
            std::fs::symlink_metadata(&path).map_err(|e| ReadError::Io(e.kind().to_string()))?;
        if !meta.file_type().is_file() || meta.len() != len {
            return Err(broken());
        }
        let f = std::fs::File::open(&path).map_err(|e| ReadError::Io(e.kind().to_string()))?;
        let mut bytes = Vec::new();
        f.take(len.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| ReadError::Io(e.kind().to_string()))?;
        if u64::try_from(bytes.len()).ok() != Some(len) || lp_canon::sha256(&bytes).to_hex() != id {
            return Err(broken());
        }
        Ok(bytes)
    }
}

impl Source for SpoolSource<'_> {
    fn list(&self, dir: &[String]) -> Result<Vec<DirEntry>, String> {
        if dir.is_empty() {
            return match &self.tree.root {
                Listing::Listed => Ok(self.entries(&self.root_children)),
                Listing::Error { message } => Err(message.clone()),
                Listing::NotListed => Err(NOT_CAPTURED.to_owned()),
            };
        }
        let i = self.find(dir).ok_or_else(|| NOT_CAPTURED.to_owned())?;
        match self.tree.nodes.get(i).map(|n| &n.entry) {
            Some(NodeKind::Dir {
                listing: Listing::Listed,
            }) => Ok(self.entries(self.children.get(i).map_or(&[][..], Vec::as_slice))),
            Some(NodeKind::Dir {
                listing: Listing::Error { message },
            }) => Err(message.clone()),
            _ => Err(NOT_CAPTURED.to_owned()),
        }
    }

    fn read(&self, file: &[String], max: u64) -> Result<Vec<u8>, ReadError> {
        let i = self
            .find(file)
            .ok_or_else(|| ReadError::Io(NOT_CAPTURED.to_owned()))?;
        match self.tree.nodes.get(i).map(|n| &n.entry) {
            Some(NodeKind::File { content, .. }) => match content {
                FileContent::Blob { sha256, len } => {
                    if *len > max {
                        Err(ReadError::TooLarge)
                    } else {
                        self.read_blob(sha256, *len)
                    }
                }
                FileContent::NotRead => Err(ReadError::Io(NOT_CAPTURED.to_owned())),
                FileContent::Error { failure } => Err(match failure {
                    ReadFailure::Io { message } => ReadError::Io(message.clone()),
                    ReadFailure::TooLarge => ReadError::TooLarge,
                    ReadFailure::Changed => ReadError::Changed,
                }),
            },
            // As FsSource: an entry that is not a regular file when read has changed.
            _ => Err(ReadError::Changed),
        }
    }
}
