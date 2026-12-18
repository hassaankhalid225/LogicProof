//! LogicProof IR (LPIR v1) types, canonical forms and semantic hashes.
//!
//! This crate implements `docs/architecture/IR_SPEC.md`: the data model only. Parsers
//! (`lp-simaticml`, `lp-sd`, `lp-st`, `lp-l5x`) build it and `lp-lower` folds L2 bodies into
//! L3 ops; neither lives here. Decisions where the spec is silent are recorded in
//! `crates/lp-ir/DESIGN_NOTES.md` (D-nn).
//!
//! # Layers (`IR_SPEC.md` §2)
//! - **L0** [`Snapshot`], [`Artefact`], [`ArtefactPath`] (IR-07a) and the `snapshot` hash.
//! - **L1** [`Project`] → [`Device`] → [`Task`], [`RuntimeGroup`], [`Unit`], global tags;
//!   [`Declaration`]s with [`Type`]s.
//! - **L2** [`Network`] content: [`GraphL2`] (nodes, pins, wires) or [`TextL2`].
//! - **L3** [`NetworkOps`]: [`Op`]s over a hash-consed [`ExprPool`], with an [`OpOrder`].
//!
//! # Identity
//! [`Sik`] (stable identity keys) identify elements across versions; [`Nid`] identify nodes
//! inside one snapshot. Semantic forms contain SIKs and unit-local variable names, never NIDs,
//! `UId`s or ordinals (IR-25, IR-26, §11).
//!
//! # Unknown is explicit
//! Every field that may be missing from an export is a [`Fact`] (known with a source, or
//! unknown with a reason) or an `Option` whose `None` means "absent in the source" (IR-31).
//! Constructors set unknown facts to `not-recorded`; nothing is defaulted away. Unmodelled
//! code is an opaque body, network, op or expression with a reason ([`OpaqueReason`]).
//!
//! # Canonical forms and hashes (`IR_SPEC.md` §10–§12)
//! [`Form::Semantic`] and [`Form::Presentation`] values are `lp-canon` [`Value`]s
//! (RFC 8785 JSON, no floats). Hashes use `lp-canon`'s domain-separated SHA-256:
//! [`NetworkOps::op_hashes`] (`op`), [`Network::sem_hash`] (`network.sem`),
//! [`Network::pres_hash`] (`network.pres`), [`Unit::sem_hash`] (`unit.sem`),
//! [`Project::sem_hash`] (`project.sem`) and [`snapshot_id`] (`snapshot`). The canonical-form
//! version is [`CANON_VERSION`].
//!
//! All types are `Clone + Eq + Hash` without interior mutability, so they can be salsa inputs
//! and outputs (ADR-0019).
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::float_cmp)]

mod attr;
mod body;
mod canon;
mod decl;
mod error;
mod expr;
mod fact;
mod hash;
mod ident;
mod literal;
mod location;
mod op;
mod project;
mod provenance;
mod snapshot;
mod types;
mod unit;
mod version;

pub use attr::{Attr, AttrClass, Attributes, MultilingualText};
pub use body::{
    Access, AccessScope, AccessSeg, Body, CallParam, Endpoint, GraphL2, Language, Network,
    NetworkContent, Node, NodeKey, OpaqueBody, TextL2, TokenSpan, Wire,
};
pub use canon::{Form, ToCanonical};
pub use decl::{
    AbsAddress, Declaration, HmiExposure, IoBinding, IoDirection, Safety, SafetyClass, Scope,
};
pub use error::IrError;
pub use expr::{BinaryOp, CmpOp, Expr, ExprId, ExprPool, NaryOp, UnaryOp};
pub use fact::{Fact, FactSource, NOT_RECORDED};
pub use ident::{LocalKey, Nid, Sik, escape_segment};
pub use literal::{Literal, LiteralValue, decimal_to_f32_bits, decimal_to_f64_bits};
pub use location::{Location, PseudoKind, Root, Sel};
pub use op::{
    Callee, CfgBlock, ContentStatus, Dominance, EdgeKind, NetworkOps, Op, OpKind, OpOrder,
    OpaqueReason, PinIn, PinOut, Widening, ZoneKind,
};
pub use project::{
    Device, ProcessImageModel, Project, RuntimeGroup, Task, TaskClass, TaskKind, Vendor,
};
pub use provenance::{ArtefactFormat, Diagnostic, Severity, SourceRef, Span, VendorKey};
pub use snapshot::{
    Artefact, ArtefactPath, ExportMethod, Snapshot, check_distinct_paths, snapshot_id,
};
pub use types::{
    ArrayDim, ElementaryKind, PinDir, PointerKind, StructField, SysMember, Type, sys_entry_id,
};
pub use unit::{Protection, Unit, UnitKind};
pub use version::{
    ANALYSIS_VERSION, CANON_VERSION, ELEMENTARY_KIND_TABLE, HASH_ALG, LPIR_SCHEMA, ToolVersions,
};

/// Re-exported so callers need not depend on `lp-canon` for the hash and value types.
pub use lp_canon::{HashKind, Sha256Digest, Value};
