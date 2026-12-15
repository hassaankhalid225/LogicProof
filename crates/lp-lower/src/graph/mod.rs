//! Graph networks (LAD/FBD, `F_LAD`/`F_FBD`) → guarded equations (`IR_SPEC.md` §7, spike S-01).
//!
//! [`fold_graph`] turns one network's L2 graph ([`GraphL2`](lp_ir::GraphL2): operand nodes, instruction nodes
//! with named pins, hyperedge wires) into L3 ops: coils become assignments of their power
//! expression, set/reset coils guarded assignments, edges *Edge* ops with explicit memory,
//! timers/counters/F-system instructions *Stateful* ops, block calls *Call* ops, jumps *Jump*
//! ops, and anything unknown an *Opaque* op whose outputs depend on all inputs (IR-36). Pure
//! nodes (contacts, `A`, `O`, `Not`, compare boxes) appear only inside expressions.
//!
//! The order relation is wire-induced (IR-23): op `a` is before op `b` only if a value `a`
//! produces reaches `b` through wires. The `Parts` document order is kept as the `doc_order`
//! hint on each op (presentation).
//!
//! Folding is a pure function of the graph, the unit interface, the global symbols and the
//! catalogue (IR-02). Problems that make the network meaningless (duplicate `UId`s, a pin with
//! two drivers, a wire cycle, dangling references, resource limits) are blocking: the network
//! becomes one opaque op over its visible operand set (IR-40).
//!
//! Instruction semantics come from `lp-catalog` through [`LpCatalog`].
//!
//! Decisions: `crates/lp-lower/DESIGN_NOTES.md` G-01 … G-14.

pub mod catalog;
mod fold;
#[cfg(test)]
mod tests;

pub use catalog::{
    ArithKind, CatalogEntry, Evidence, InstructionCatalog, LpCatalog, PinRole, PinSpec, SemStatus,
    Semantics, VariadicPins,
};
pub use fold::{FoldInput, FoldLimits, FoldedNetwork, fold_graph, graph_digest, node_key};
