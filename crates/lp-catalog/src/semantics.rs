//! The interface that lowering and analysis use for instruction semantics.
//!
//! `lp-lower` currently resolves system function blocks and pure functions through an interim
//! internal table (`crates/lp-lower/src/builtins.rs`). This trait is the replacement point: an
//! adapter in `lp-lower` (owned by that crate) can implement its own trait on top of
//! [`InstructionSemantics`], or take a `&dyn InstructionSemantics` directly.
//!
//! Contract (IR-36, FR-014, FR-015):
//! - [`InstructionSemantics::resolve`] never fails. An unknown name resolves to the `unknown`
//!   entry (all outputs depend on all inputs plus fresh state; `W(unknown-instruction)`), never
//!   to identity or no-op.
//! - The answer depends only on the query and the loaded catalogue (deterministic).
//! - Every output built from these answers names [`InstructionSemantics::stamp`].

use crate::catalogue::{Catalogue, CatalogueStamp, Lookup, Query, Resolution};
use crate::model::{Dialect, Entry, LowersTo};

/// Instruction semantics provider.
pub trait InstructionSemantics {
    /// Version and content hash of the catalogue in use (FR-015).
    fn stamp(&self) -> CatalogueStamp;

    /// Resolves a name in a dialect. Never "not found" (see the module contract).
    fn resolve(&self, query: &Query<'_>) -> Lookup<'_>;

    /// The entry with this catalogue id.
    fn entry_by_id(&self, id: &str) -> Option<&Entry>;

    /// A system instance type (`Datatype` of an interface member, SCL instance call type),
    /// e.g. `TON_TIME`, `R_TRIG`, `FDBACK`. `None` if the name is not a recognised system
    /// type; the caller then treats the call as unresolved (Top effects). The entry may be
    /// widened or coarse: check [`Entry::edge_flag`].
    fn system_type(&self, name: &str) -> Option<&Entry> {
        let hit = self.resolve(&Query::new(Dialect::SystemType, name));
        (hit.resolution == Resolution::Matched).then_some(hit.entry)
    }

    /// A side-effect-free built-in called from SCL (e.g. `INT_TO_REAL`), lowered to
    /// `PureCall`. `None` for anything else.
    fn pure_function(&self, name: &str) -> Option<&Entry> {
        let hit = self.resolve(&Query::new(Dialect::SclInstruction, name));
        (hit.resolution == Resolution::Matched && hit.entry.lowers_to == LowersTo::PureCall)
            .then_some(hit.entry)
    }
}

impl InstructionSemantics for Catalogue {
    fn stamp(&self) -> CatalogueStamp {
        Catalogue::stamp(self)
    }

    fn resolve(&self, query: &Query<'_>) -> Lookup<'_> {
        self.lookup(query)
    }

    fn entry_by_id(&self, id: &str) -> Option<&Entry> {
        self.entry(id)
    }
}
