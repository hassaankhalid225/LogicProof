//! Evidence records, DSSE envelopes, in-toto statements, the audit-log chain and their offline
//! verification (M6-lite: record + verify; PRD F-050, F-056; ADR-0009, ADR-0010).
//!
//! Shared by the CLI now and by the server and any verifier later, so that "what is hashed and
//! signed" has exactly one implementation. The crate does no file or network I/O and reads no
//! clock: times are supplied by the caller, keys are passed in as PEM text, and the only
//! source of randomness is key generation ([`FileSigner::generate`]).
//!
//! - [`ChangeRecord`]: one change analysis bound by hash to its input files (per-file SHA-256
//!   and snapshot ids), `project.sem` of both versions, register and hints hashes, tool and
//!   analysis versions, options, change-set hash and impact report, plus a human decision; its
//!   `record` hash (`IR_SPEC.md` §11) covers the binding, and the whole statement is signed.
//! - [`Envelope`] / [`Statement`]: DSSE envelope over an in-toto Statement v1 (ADR-0009).
//! - [`Signer`] / [`FileSigner`] / [`PublicKey`]: Ed25519 with RFC 8410 PEM key files; a
//!   PKCS#11 or server signer can implement [`Signer`] later (ADR-0021 D-01, D-04).
//! - [`Approval`]: the server's approval statement (ADR-0009 decision 2, FR-053): an
//!   authenticated approver's decision on a change record, bound to the record file and its
//!   `record` hash; `approval/v2` carries only the pseudonymous id and role (EV-20), `approval/v1`
//!   also the display name; `approval/v3` adds the disposition of every finding (EV-23,
//!   ADR-0034). [`verify_approval`] checks any of them against the record.
//! - [`findings_of_result`]: the findings of an analysis result that need a disposition, with
//!   content-derived ids; [`check_dispositions`] compares an approval's dispositions with them.
//! - [`verify_record`] and [`check_files`]: the offline checks, each named ok/FAILED/skipped.
//! - [`audit`]: the hash-chained log file and signed checkpoints (ADR-0010).
//! - [`bundle`]: signed release-bundle manifests and their offline check (ADR-0012).
//! - [`pack`]: release evidence pack manifests, their signed statement and the offline
//!   check that names each changed, missing or extra element (FR-061, FR-063, ADR-0040).
//!
//! A valid signature shows the integrity and origin of a record, not the correctness of the
//! analysis ([`NOTICE`]). Decisions are in `DESIGN_NOTES.md` (EV-xx).
#![forbid(unsafe_code)]

mod approval;
pub mod audit;
mod base64;
pub mod bundle;
mod dsse;
mod findings;
mod json;
mod keys;
pub mod pack;
mod record;
mod statement;
mod time;
mod verify;

pub use approval::{
    APPROVAL_NOTICE, APPROVAL_NOTICE_V2, APPROVAL_NOTICE_V3, APPROVAL_SCHEMA, APPROVAL_SCHEMA_V2,
    APPROVAL_SCHEMA_V3, Approval, AuditAnchor, MAX_DISPLAY_NAME_CHARS, Reviewer,
    SUBJECT_CHANGE_RECORD, approval_type, approval_type_v2, approval_type_v3, verify_approval,
};
pub use dsse::{Envelope, EnvelopeSignature, PAYLOAD_TYPE_IN_TOTO, pae};
pub use findings::{
    DISPOSITION_KINDS, DISPOSITIONS_SCHEMA, DispositionEntry, FINDING_ID_DOMAIN, Finding,
    FindingSource, MAX_JUSTIFICATION_CHARS, check_dispositions, check_entries, dispositions_sha256,
    dispositions_value, finding_id, finding_id_ok, findings_of_result, rule_finding_id_ok,
};
pub use keys::{FileSigner, PublicKey, Signer};
pub use record::{
    AnalysisLimits, BINDING_SCHEMA, BINDING_SCHEMA_V2, BINDING_SCHEMA_V3, BINDING_SCHEMA_V4,
    BINDING_TRANSFER_SCHEMA, Binding, ChangeRecord, Decision, DecisionKind, FunctionVerdict,
    InputVersion, MAX_REASON_CHARS, MAX_REVIEWER_CHARS, MAX_TYPED_BY_CHARS, NOTICE, RECORD_SCHEMA,
    RuleFindingBinding, RulesBinding, SUBJECT_HINTS, SUBJECT_REGISTER, SUBJECT_REPORT,
    SUBJECT_VENDOR_COMPARE, VENDOR_COMPARE_SCHEMA, VendorCompareBinding, change_record_type,
    snapshot_of,
};
pub use statement::{PREDICATE_BASE, STATEMENT_TYPE, Statement, Subject};
pub use time::check_rfc3339;
pub use verify::{Check, Status, Verification, check_files, verify_record};

/// Errors of this crate. Messages never contain key material.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EvidenceError {
    /// A key file could not be used.
    #[error("key: {0}")]
    Key(String),
    /// Signing failed.
    #[error("signing failed: {0}")]
    Sign(String),
    /// A document is not in the expected form.
    #[error("{0}")]
    Format(String),
    /// Values given for a new record or entry are invalid.
    #[error("invalid: {}", .0.join("; "))]
    Invalid(Vec<String>),
}
