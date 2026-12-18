# lp-cas design notes

Content-addressed store (ARCHITECTURE §12.1, ADR-0005, ADR-0040). Used by the release
evidence pack (`lp-pack`) and by `lp-server` for its object folder.

## Specification

| Id | Rule | Test |
|---|---|---|
| CAS-01 | The key of an object is the plain SHA-256 of its uncompressed bytes, so anyone can recompute it with `sha256sum`. Compression never changes the key. | `key_is_plain_sha256_of_the_uncompressed_bytes`, property `roundtrip_and_key_independent_of_compression` |
| CAS-02 | Layout: `objects/<2 hex>/<62 hex>` (raw) or `objects/<2 hex>/<62 hex>.zst` (one Zstandard frame, nothing after it). The raw form is the layout `lp-server` used before this crate, so existing data folders read unchanged. | `layout_is_fanout_folder_and_62_hex_digits`, `existing_uncompressed_server_objects_are_read` |
| CAS-03 | Writes are atomic and crash-safe (NFR-041): exclusive temporary file in `tmp/`, `fsync`, rename into place, `fsync` of the folder. A crash leaves at most a file in `tmp/`, never a partial object. | `leftovers_of_an_interrupted_write_are_harmless_and_reported` |
| CAS-04 | Every read recomputes the key. Bytes that do not hash to the key are never returned: the read fails with an integrity error. A change inside a compressed frame that still decodes to exactly the original bytes is not an integrity problem (the content is what the key says). | property `any_stored_byte_flip_is_detected`, `corrupt_objects_are_never_returned_and_fsck_names_them`, `trailing_bytes_after_a_frame_are_an_integrity_error` |
| CAS-05 | Truncation at any length is detected. | property `truncation_is_detected` |
| CAS-06 | No symbolic links: the root, `objects/`, `tmp/`, fan-out folders and object files must be real folders and regular files. An object file swapped for a link between `lstat` and `open` is refused (device and inode compared on Unix). `put_file` refuses links and anything that is not a regular file. Keys are 64 lowercase hex digits, so no key can name a path outside `objects/`. | `links_are_refused_everywhere`, `invalid_keys_never_name_a_path` |
| CAS-07 | Objects are immutable; the API has no delete. Objects leave the store only through the retention procedure (ARCHITECTURE §12.4, FR-066). A damaged copy is replaced by `put` of the right bytes (repair). | `second_put_is_a_no_op_and_keeps_the_first_encoding`, `corrupt_objects_are_never_returned_and_fsck_names_them` |
| CAS-08 | `fsck` reads every object and reports: `corrupt`, `unreadable`, `link`, `stray` (not part of the layout), `leftover` (temporary file of an interrupted write), `duplicate` (both encodings), `too-large`. Leftovers and duplicates are not serious; everything else is. | `stray_files_and_duplicates_are_reported`, `leftovers_…` |
| CAS-09 | Size limit (default 1 GiB) on `put` and on the decoded size of `get`; a Zstandard frame that decodes to more is refused (decompression bomb); the decoder window is limited to 64 MiB. | `size_limit_applies_to_put_and_get` |
| CAS-11 | Several processes may write one store at the same time (`lp-server` processes sharing `store.cas_dir`, ADR-0051). Temporary names carry the process id, a per-process random nonce and a counter, so two writers never share one. A `put` that finds the object in the other encoding removes that copy only when it is proven damaged (`Integrity`: content does not match the key), never on another read error, so a writer never deletes the intact copy another writer has just renamed into place (before 2026-12-18 any failed read, including a transient inode race, removed it; two writers could then remove each other's copies); a read that sees an object replaced by an identical copy between `lstat` and open repeats the check (4 attempts) before reporting a link; if both encodings stay, `fsck` reports a `duplicate` (not serious, CAS-08). | `concurrent_writers_of_the_same_objects_keep_one_intact_copy` (8 threads, one barrier per object; fails on the previous removal code), `concurrent_processes_write_one_store` (4 processes), `the_temporary_name_nonce_is_fixed_per_process`, `put_removes_only_a_damaged_copy_in_the_other_encoding` |
| CAS-10 | `Compression::Auto` (default) compresses objects of at least 512 bytes when the frame saves at least 10 %; a frame is stored only if it decodes back to exactly the input (the encoder is not trusted; a panic in it falls back to raw). | `auto_compresses_only_when_it_helps` |

## Decisions

- **Zstandard via `ruzstd` 0.9.1 (MIT, pure Rust).** The C library binding (`zstd-sys`) would
  add a C toolchain to every build; ruzstd's encoder only offers its fastest levels, which
  is enough for JSON evidence. Passes `just deny` without allow-list changes.
- **No `object_store` crate yet.** ARCHITECTURE §12.1 plans the Apache Arrow `object_store`
  crate for an optional S3 backend. v1 ships the local filesystem only; the API (`put`,
  `get`, `list`, `fsck`) is small enough to put behind that crate later. Checked on
  2026-12-17 (ADR-0051): `object_store` 0.14.3 with the `aws` feature does not pass `just
  deny` (banned HTTP client crates, an unmaintained-crate advisory); recorded as L-47 in
  `docs/legal/OPEN_QUESTIONS.md`, not implemented. Shared storage is a mounted folder named
  by `store.cas_dir`.
- **Leftover clean-up is explicit** (`remove_leftovers`), to be called only while no other
  process writes (start-up), so a write in flight is never removed.
- **No clock, no environment.** Temporary file names use the process id, a per-process
  nonce from the standard library's randomly seeded hasher (`RandomState`; not used for any
  output, so determinism is unaffected) and a counter (CAS-11).

## Residual risks

- A process with write access to the store folder can still delete objects or replace a
  compressed frame with another frame of the same content; deletion is detected by the
  references that name the key (packs, records, the state file), not by the store.
- On Windows the link check is `lstat` only (no inode comparison).
- Shared folders: CAS-11 relies on `rename` replacing atomically and on `O_EXCL` creation.
  Local file systems do this; for a network file system (NFS, SMB) it is **UNVERIFIED** in
  LogicProof's tests, which ran on one local file system only.
