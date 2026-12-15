//! Hash-consed expression DAGs (`IR_SPEC.md` §6.1).
//!
//! Each network owns one [`ExprPool`]. Children must be interned before their parents, so a
//! pool is acyclic by construction. Pool ids are in-memory handles only: the canonical form
//! of an expression is its tree, with commutative operands sorted (`DESIGN_NOTES.md` D-06).

use std::collections::BTreeMap;

use crate::error::IrError;
use crate::literal::{Literal, LiteralValue};
use crate::location::Location;

/// Handle of an expression in its network's [`ExprPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExprId(pub u32);

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnaryOp {
    /// Logical/bitwise negation.
    Not,
    /// Arithmetic negation.
    Neg,
}

/// Binary operators that are not stored as [`Expr::Nary`] (non-commutative, or commutative
/// operators the catalogue does not mark associative for the operand type, IR-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BinaryOp {
    /// `+` (e.g. floating point, which is never `Nary`).
    Add,
    /// `-`.
    Sub,
    /// `*` (e.g. floating point).
    Mul,
    /// `/`.
    Div,
    /// `MOD`.
    Mod,
    /// `**`.
    Pow,
    /// `AND` where not `Nary`.
    And,
    /// `OR` where not `Nary`.
    Or,
    /// `XOR` where not `Nary`.
    Xor,
    /// `SHL`.
    Shl,
    /// `SHR`.
    Shr,
    /// `ROL`.
    Rol,
    /// `ROR`.
    Ror,
}

/// Commutative and associative operators stored as multisets (IR-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NaryOp {
    /// Boolean/bitwise AND.
    And,
    /// Boolean/bitwise OR.
    Or,
    /// Boolean/bitwise XOR.
    Xor,
    /// Integer addition (commutative; not re-associated across overflow, IR-18).
    Add,
    /// Integer multiplication (as `Add`).
    Mul,
}

/// Comparison operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CmpOp {
    /// `=`.
    Eq,
    /// `<>`.
    Ne,
    /// `<`.
    Lt,
    /// `<=`.
    Le,
    /// `>`.
    Gt,
    /// `>=`.
    Ge,
}

macro_rules! op_names {
    ($t:ty { $($v:ident => $s:literal),* $(,)? }) => {
        impl $t {
            /// The canonical spelling.
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$v => $s),* }
            }
        }
    };
}
op_names!(UnaryOp { Not => "not", Neg => "neg" });
op_names!(BinaryOp {
    Add => "add", Sub => "sub", Mul => "mul", Div => "div", Mod => "mod", Pow => "pow",
    And => "and", Or => "or", Xor => "xor", Shl => "shl", Shr => "shr", Rol => "rol", Ror => "ror",
});
op_names!(NaryOp { And => "and", Or => "or", Xor => "xor", Add => "add", Mul => "mul" });
op_names!(CmpOp { Eq => "eq", Ne => "ne", Lt => "lt", Le => "le", Gt => "gt", Ge => "ge" });

/// An expression node (`IR_SPEC.md` §6.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Expr {
    /// A constant.
    Const(Literal),
    /// The current value of a location.
    Read(Location),
    /// Unary operation.
    Unary {
        /// Operator.
        op: UnaryOp,
        /// Operand.
        arg: ExprId,
    },
    /// Binary operation (operand order is semantic).
    Binary {
        /// Operator.
        op: BinaryOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// Commutative operation over a multiset of operands (canonically sorted when serialised).
    Nary {
        /// Operator.
        op: NaryOp,
        /// Operands (order irrelevant; duplicates kept).
        args: Vec<ExprId>,
    },
    /// If-then-else.
    Ite {
        /// Condition.
        cond: ExprId,
        /// Value if true.
        then: ExprId,
        /// Value if false.
        els: ExprId,
    },
    /// Comparison.
    Cmp {
        /// Operator.
        op: CmpOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// Side-effect-free catalogue function (type conversion ...), ordered arguments.
    PureCall {
        /// Catalogue id.
        catalogue_id: String,
        /// Arguments in order.
        args: Vec<ExprId>,
    },
    /// Unknown function whose value depends on all listed inputs.
    Opaque {
        /// Why (e.g. `eno-ok`, `unknown-instruction`).
        reason: String,
        /// Inputs (a set).
        inputs: Vec<ExprId>,
    },
    /// The value produced by an output pin of another op in the same network (e.g. an edge
    /// detector's `out` wired to a coil; `IR_SPEC.md` §7.2). Serialised with the referenced
    /// op's `op` hash, never with its index (`DESIGN_NOTES.md` D-04).
    OpResult {
        /// Index of the producing op in the network's op list.
        op: u32,
        /// Output pin name.
        pin: String,
    },
}

impl Expr {
    /// The child expression ids, in stored order.
    pub fn children(&self) -> Vec<ExprId> {
        match self {
            Self::Const(_) | Self::Read(_) | Self::OpResult { .. } => Vec::new(),
            Self::Unary { arg, .. } => vec![*arg],
            Self::Binary { lhs, rhs, .. } | Self::Cmp { lhs, rhs, .. } => vec![*lhs, *rhs],
            Self::Ite { cond, then, els } => vec![*cond, *then, *els],
            Self::Nary { args, .. }
            | Self::PureCall { args, .. }
            | Self::Opaque { inputs: args, .. } => args.clone(),
        }
    }
}

/// A hash-consed pool of expressions. Equal nodes are stored once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ExprPool {
    nodes: Vec<Expr>,
    index: BTreeMap<Expr, ExprId>,
}

impl ExprPool {
    /// An empty pool.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of distinct expressions.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// `true` if the pool is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The expression with this id.
    pub fn get(&self, id: ExprId) -> Option<&Expr> {
        usize::try_from(id.0).ok().and_then(|i| self.nodes.get(i))
    }

    /// All expressions in id order.
    pub fn iter(&self) -> impl Iterator<Item = (ExprId, &Expr)> {
        (0_u32..)
            .zip(self.nodes.iter())
            .map(|(i, e)| (ExprId(i), e))
    }

    /// Interns an expression and returns its id; an equal expression is reused.
    ///
    /// # Errors
    /// [`IrError::DanglingExpr`] if a child id is not already in the pool (this keeps every
    /// pool acyclic), or [`IrError::PoolFull`].
    pub fn intern(&mut self, expr: Expr) -> Result<ExprId, IrError> {
        if let Some(id) = self.index.get(&expr) {
            return Ok(*id);
        }
        for child in expr.children() {
            if self.get(child).is_none() {
                return Err(IrError::DanglingExpr {
                    id: child.0,
                    len: self.nodes.len(),
                });
            }
        }
        let id = ExprId(u32::try_from(self.nodes.len()).map_err(|_| IrError::PoolFull)?);
        self.nodes.push(expr.clone());
        self.index.insert(expr, id);
        Ok(id)
    }

    /// Interns a constant.
    ///
    /// # Errors
    /// As [`ExprPool::intern`].
    pub fn constant(&mut self, lit: Literal) -> Result<ExprId, IrError> {
        self.intern(Expr::Const(lit))
    }

    /// Interns `TRUE` (the default guard).
    ///
    /// # Errors
    /// As [`ExprPool::intern`].
    pub fn true_(&mut self) -> Result<ExprId, IrError> {
        self.constant(Literal::bool(true))
    }

    /// Interns a read of a location.
    ///
    /// # Errors
    /// As [`ExprPool::intern`].
    pub fn read(&mut self, loc: Location) -> Result<ExprId, IrError> {
        self.intern(Expr::Read(loc))
    }

    /// Interns a negation.
    ///
    /// # Errors
    /// As [`ExprPool::intern`].
    pub fn not(&mut self, arg: ExprId) -> Result<ExprId, IrError> {
        self.intern(Expr::Unary {
            op: UnaryOp::Not,
            arg,
        })
    }

    /// Interns an n-ary commutative operation.
    ///
    /// # Errors
    /// As [`ExprPool::intern`].
    pub fn nary(&mut self, op: NaryOp, args: Vec<ExprId>) -> Result<ExprId, IrError> {
        self.intern(Expr::Nary { op, args })
    }

    /// `true` if `id` is the constant `TRUE`.
    pub fn is_true(&self, id: ExprId) -> bool {
        matches!(
            self.get(id),
            Some(Expr::Const(Literal {
                value: LiteralValue::Bool(true),
                ..
            }))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning_dedups_and_rejects_dangling_children() {
        let mut pool = ExprPool::new();
        let a = pool.read(Location::local("a", &[])).unwrap();
        let a2 = pool.read(Location::local("a", &[])).unwrap();
        assert_eq!(a, a2);
        let t = pool.true_().unwrap();
        assert!(pool.is_true(t));
        assert!(!pool.is_true(a));
        let n = pool.not(a).unwrap();
        assert_eq!(pool.len(), 3);
        assert_eq!(pool.get(n).unwrap().children(), vec![a]);
        assert_eq!(
            pool.not(ExprId(99)),
            Err(IrError::DanglingExpr { id: 99, len: 3 })
        );
        assert_eq!(pool.iter().count(), 3);
        assert!(!pool.is_empty());
    }
}
