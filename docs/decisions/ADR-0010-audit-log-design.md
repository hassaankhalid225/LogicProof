# ADR-0010: Audit-log design

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-054, F-055; FR-064, FR-065, FR-066, FR-084; NFR-050, NFR-052; EP-12, EP-15; GS-IFA-M25 principles T39, T42–T45 (PRD §8.4); ARCHITECTURE §12.4

## Context

FR-065: every state change (import, mapping, disposition, approval, release, export, reconciliation, user/role change) appends an entry with actor, time, action, object hash and previous-entry hash; any edit or deletion must make verification fail and name the first broken entry. FR-066/NFR-050: retention ≥ 5 years ("at least five years" per the Commission guide), default 10 years; deletion before then refused; archive or reset only via a documented, logged procedure. The log is the engineering-side ledger; the machine's own log is separate (NG-6).

Threat: an insider with database admin rights who rewrites history. A pure hash chain does not stop a full rewrite by someone who controls the whole database; it only detects edits relative to a trusted reference.

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Hash chain in PostgreSQL + DB-level append-only + signed checkpoints + optional external anchoring** | Simple, transactional with the state change, queryable; checkpoints signed by the instance key; external anchors detect full rewrites | Single writer (fine for one site); anchoring depends on the customer doing it |
| B. Merkle tree / transparency log (Trillian-style) | Efficient inclusion and consistency proofs | Extra service and complexity; proofs not needed at single-site scale |
| C. Append-only files (one JSON line per entry) | Easy export | Not transactional with database state; harder queries; crash consistency work |
| D. External ledger / public blockchain anchoring | Strong external reference | Needs internet; violates ground rule 4 by default |

## Decision

**Option A.**

1. **Entry:** `seq` (gap-free), `ts` (server time), `actor_id` (stable **pseudonymous** person ID + auth method; no name, no IP address), `action` (enum, stable codes), `object_type`, `object_id`, `object_hash` (SHA-256 of the object's canonical JSON or CAS key), `details` (canonical JSON), `prev_hash`, `entry_hash = H(audit.entry, canonical JSON of all other fields)` (domain-separated semantic hash, ADR-0005 decision 4; IR_SPEC §11). Genesis entry 0 records the instance key ID and install version.
2. **Atomicity:** the entry is written in the same transaction as the state change. A transaction-level advisory lock serialises appends, so the chain is linear and `seq` has no gaps.
3. **Append-only at DB level:** the application role has `INSERT`/`SELECT` only on `audit_log`; a trigger rejects `UPDATE`, `DELETE`, `TRUNCATE`; migrations run as a separate role and are themselves logged on next start.
4. **Checkpoints:** every 1,000 entries, at least daily and at every release, a DSSE-signed `audit-checkpoint/v1` statement `(seq, entry_hash, time)` is written to the CAS (ADR-0009). Signed by the instance key by default; the product also supports a separate checkpoint key so that key custody can be kept apart from database administration (THREAT_MODEL SR-040, SR-046).
5. **Anchoring (customer choice, documented):** export checkpoints to a place the LogicProof admin cannot rewrite: print and file, e-mail to a quality mailbox, commit to the customer's Git, or timestamp with a customer RFC 3161 TSA. Evidence packs embed the latest checkpoint and the release entry hash (EP-15).
6. **Verification:** `verify-audit` walks the chain, checks every checkpoint signature and compares with any anchors supplied; reports the first broken `seq` (FR-065). Runs at start-up, after restore (FR-084), daily by schedule, and on demand in the audit view (J6) (THREAT_MODEL SR-040).
7. **Retention:** configurable ≥ 5 years, default 10. Records younger than retention cannot be deleted. Archiving a closed segment (e.g. older than 10 years) is an admin procedure: export segment + checkpoints → verify → write archive object → log "segment archived" with hashes. Optional WORM storage (customer S3 object lock) for archives.
8. **Identity register:** names, role history and organisation live in a separate table keyed by `actor_id`, with their own retention and GDPR handling, so identity data can follow its own rules without touching the chain (`docs/security/PRIVACY_AND_DATA_FLOW.md` PD-1, PD-4, PD-8; legal basis L-31, works council L-32). Rendered records and packs resolve names at render time per customer policy.
9. **Time:** `ts` comes from the server clock; the admin guide requires NTP on the customer network; `seq` gives ordering independent of clock jumps (NFR-052, analogue of T45).

## Consequences

- Any edit or deletion of a past entry is detected; a complete rewrite is detected against any external anchor or any previously exported pack.
- One writer limits horizontal scaling of `lp-server` (acceptable in v1; HA later would need a leader for appends).
- Log volume is small (thousands of entries per year per site); no partitioning needed in v1.
- Customers must actually anchor checkpoints to get protection against a full-database insider; the admin guide and the audit view show "last anchored" prominently.

## Sources (accessed 2026-12-15)
- `docs/security/PRIVACY_AND_DATA_FLOW.md` §5 (pseudonymous actors, identity register).
- PRD §6.6 FR-065/FR-066, §7 NFR-050/NFR-052, §8.4 (GS-IFA-M25 T39, T42–T45 principles; guide "at least five years"; Art. 10(3) 10 years).
- DSSE / in-toto (via ADR-0009).
