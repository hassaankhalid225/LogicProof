//! Error type.

/// Why an IR value cannot be built, serialised or hashed.
///
/// Every error is a property of the IR content itself. Callers that build IR from vendor
/// exports turn these into blocking diagnostics for the smallest enclosing element (IR-40).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum IrError {
    /// An expression refers to an expression id that is not in its pool.
    #[error("expression id {id} is not in the expression pool (size {len})")]
    DanglingExpr {
        /// The missing id.
        id: u32,
        /// Number of expressions in the pool.
        len: usize,
    },
    /// The expression pool has reached `u32::MAX` entries.
    #[error("expression pool is full")]
    PoolFull,
    /// An `OpResult` expression refers to an op index that does not exist in the network.
    #[error("op result reference to op {target}, but the network has {len} ops")]
    DanglingOpRef {
        /// The referenced op index.
        target: u32,
        /// Number of ops in the network.
        len: usize,
    },
    /// `OpResult` references between ops form a cycle (wire cycles must be broken with an
    /// explicit feedback location, `IR_SPEC.md` §7.1 step 7).
    #[error("op result references form a cycle through op {0}")]
    OpRefCycle(usize),
    /// The order relation of a network refers to an op index that does not exist.
    #[error("order relation refers to op {index}, but the network has {len} ops")]
    OrderIndex {
        /// The offending index.
        index: u32,
        /// Number of ops in the network.
        len: usize,
    },
    /// The order relation of a network has a cycle, so it is not a partial order (IR-23).
    #[error("order relation of the network has a cycle; it is not a partial order")]
    OrderCycle,
    /// A CFG block refers to an op or block that does not exist.
    #[error("CFG refers to {what} {index}, but only {len} exist")]
    CfgIndex {
        /// `"op"` or `"block"`.
        what: &'static str,
        /// The offending index.
        index: u32,
        /// Number of ops or blocks.
        len: usize,
    },
    /// An artefact path violates the path normalisation rules (IR-07a).
    #[error("invalid artefact path {path:?}: {reason}")]
    InvalidPath {
        /// The path as given.
        path: String,
        /// Which rule it violates.
        reason: &'static str,
    },
    /// Two artefact paths are equal, or equal after NFC normalisation and case folding (IR-07a).
    #[error("artefact paths {first:?} and {second:?} collide (IR-07a)")]
    DuplicatePath {
        /// The path that sorts first.
        first: String,
        /// The colliding path.
        second: String,
    },
    /// A REAL/LREAL literal is not a decimal number, or does not fit the type (IR-30).
    #[error("invalid {ty} literal {text:?}: {reason}")]
    InvalidReal {
        /// The literal text.
        text: String,
        /// `REAL` or `LREAL`.
        ty: &'static str,
        /// Why it was rejected.
        reason: &'static str,
    },
}
