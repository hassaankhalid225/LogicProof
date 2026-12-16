//! Fuzz target: walking and linking a synthetic in-memory folder must never panic on any tree
//! (hostile names, links, special files, any content), must be deterministic (same tree → same
//! canonical JSON), must only read entries whose paths are valid normalised artefact paths,
//! and must list the inventory in path order.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_intake::{IngestOptions, IntakeLimits, MemNode, MemSource, Status, ingest};

/// Records are separated by 0xFF. In each record the first byte picks the node kind, the bytes
/// up to the first `\n` are the path (split on `/`, names taken as given) and the rest is the
/// file content.
fn tree(data: &[u8]) -> MemSource {
    let mut m = MemSource::new();
    for rec in data.split(|b| *b == 0xFF).take(48) {
        let Some((kind, rest)) = rec.split_first() else {
            continue;
        };
        let (path, content) = match rest.iter().position(|b| *b == b'\n') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, &[][..]),
        };
        let path = String::from_utf8_lossy(path).into_owned();
        let segs: Vec<&str> = path.split('/').collect();
        let file = MemNode::File(content.to_vec());
        let node = match kind % 8 {
            0..=3 => file,
            4 => MemNode::Dir,
            5 => MemNode::Symlink,
            6 => MemNode::Other,
            _ => MemNode::BadName(Box::new(file)),
        };
        m.insert(&segs, node);
    }
    m
}

fuzz_target!(|data: &[u8]| {
    let source = tree(data);
    let options = IngestOptions {
        limits: IntakeLimits::DEFAULT
            .with_max_files(64)
            .with_max_file_bytes(64 * 1024)
            .with_max_total_bytes(256 * 1024)
            .with_max_depth(8)
            .with_max_path_bytes(256)
            .with_max_dir_entries(32),
        ..IngestOptions::default()
    };
    let a = ingest(&source, &options);
    let json = a.to_json(false).expect("structural error in a lowered unit");
    assert!(lp_canon::is_canonical(json.as_bytes()).unwrap_or(false));
    let b = ingest(&source, &options);
    assert_eq!(json, b.to_json(false).expect("second run"), "non-deterministic");
    let mut last: Option<&str> = None;
    for e in &a.inventory.entries {
        if e.status == Status::Read || e.sha256.is_some() {
            assert!(lp_ir::ArtefactPath::new(&e.path).is_ok(), "read {:?}", e.path);
        }
        if let Some(prev) = last {
            assert!(prev.as_bytes() <= e.path.as_bytes(), "order {prev:?} {:?}", e.path);
        }
        last = Some(&e.path);
    }
    if a.inventory.entries.iter().any(|e| e.sha256.is_some()) {
        assert!(a.inventory.snapshot_id.is_some());
    }
});
