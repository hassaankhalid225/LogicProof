//! Data types (`IR_SPEC.md` §4.8).

use crate::attr::{Attributes, MultilingualText};
use crate::fact::Fact;
use crate::ident::Sik;
use crate::literal::Literal;

/// Kind of an elementary type, mapped from the type name through a versioned table (IR-10,
/// table version [`ELEMENTARY_KIND_TABLE`](crate::ELEMENTARY_KIND_TABLE)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElementaryKind {
    /// `BOOL`.
    Bool,
    /// Signed integers.
    Int,
    /// Unsigned integers.
    Uint,
    /// Floating point (`REAL`, `LREAL`).
    Real,
    /// Durations (`TIME`, `LTIME`).
    Time,
    /// Dates and times of day.
    Date,
    /// Strings.
    String,
    /// Characters.
    Char,
    /// `BYTE`.
    Byte,
    /// `WORD`, `DWORD`, `LWORD`.
    Word,
    /// Any other name. An unknown name never fails the parse (IR-10).
    Other,
}

impl ElementaryKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Uint => "uint",
            Self::Real => "real",
            Self::Time => "time",
            Self::Date => "date",
            Self::String => "string",
            Self::Char => "char",
            Self::Byte => "byte",
            Self::Word => "word",
            Self::Other => "other",
        }
    }

    /// Maps an elementary type name to its kind. The table holds the IEC 61131-3 elementary
    /// type names, compared ASCII-case-insensitively (`DInt` = `DINT`); `STRING[n]` and
    /// `WSTRING[n]` are strings. Everything else is [`ElementaryKind::Other`].
    pub fn from_type_name(name: &str) -> Self {
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("STRING[") || upper.starts_with("WSTRING[") {
            return Self::String;
        }
        match upper.as_str() {
            "BOOL" => Self::Bool,
            "SINT" | "INT" | "DINT" | "LINT" => Self::Int,
            "USINT" | "UINT" | "UDINT" | "ULINT" => Self::Uint,
            "REAL" | "LREAL" => Self::Real,
            "TIME" | "LTIME" => Self::Time,
            "DATE" | "LDATE" | "TIME_OF_DAY" | "TOD" | "LTIME_OF_DAY" | "LTOD"
            | "DATE_AND_TIME" | "DT" | "LDATE_AND_TIME" | "LDT" => Self::Date,
            "STRING" | "WSTRING" => Self::String,
            "CHAR" | "WCHAR" => Self::Char,
            "BYTE" => Self::Byte,
            "WORD" | "DWORD" | "LWORD" => Self::Word,
            _ => Self::Other,
        }
    }
}

/// One array dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArrayDim {
    /// Fixed bounds `lo..hi`.
    Fixed {
        /// Lower bound.
        lo: i64,
        /// Upper bound.
        hi: i64,
    },
    /// Bounds not known at declaration (e.g. `Array[*]` parameters).
    Variable,
}

/// Direction of a member or pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinDir {
    /// Input.
    Input,
    /// Output.
    Output,
    /// In/out.
    InOut,
    /// Not known; treated as both input and output (`IR_SPEC.md` §7.1 step 2).
    Unknown,
}

impl PinDir {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::InOut => "inout",
            Self::Unknown => "unknown",
        }
    }
}

/// A member of a system (catalogue) type instance.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SysMember {
    /// Member name (one segment).
    pub name: String,
    /// Direction.
    pub dir: PinDir,
    /// Member type.
    pub ty: Type,
}

/// Pointer-like type kinds (Siemens encodings `UNVERIFIED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PointerKind {
    /// `ANY`.
    Any,
    /// `VARIANT`.
    Variant,
    /// `POINTER`.
    Pointer,
    /// `REF_TO`.
    RefTo,
    /// Not known.
    Unknown,
}

impl PointerKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Variant => "variant",
            Self::Pointer => "pointer",
            Self::RefTo => "ref_to",
            Self::Unknown => "unknown",
        }
    }
}

/// The catalogue entry id of a [`Type::SysInstance`] `catalogue_id` value
/// (`siemens.ctu:CTU_SINT` -> `siemens.ctu`). Catalogue ids contain no `:`.
pub fn sys_entry_id(id: &str) -> &str {
    id.split_once(':').map_or(id, |(entry, _)| entry)
}

/// A struct field. Field order is semantic (layout of non-optimised blocks).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructField {
    /// Field name (one segment).
    pub name: String,
    /// Field type.
    pub ty: Type,
    /// Start value: `None` = absent in the source (IR-31).
    pub start_value: Option<Fact<Literal>>,
    /// Vendor attributes of the field.
    pub attributes: Attributes,
    /// Comment (presentation).
    pub comment: MultilingualText,
}

/// A data type (`IR_SPEC.md` §4.8).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
    /// An elementary type; the name is kept as written (IR-10).
    Elementary {
        /// Name as written (`Bool`, `DInt`, `String[20]`).
        name: String,
        /// Kind from the table.
        kind: ElementaryKind,
        /// Bit width, when known.
        bits: Fact<u32>,
    },
    /// Inline struct (UDT, `PlcStruct`, `STRUCT`, L5X UDT body).
    Struct {
        /// Fields in source order.
        fields: Vec<StructField>,
    },
    /// Array.
    Array {
        /// Dimensions in source order.
        dims: Vec<ArrayDim>,
        /// Element type.
        elem: Box<Type>,
    },
    /// A reference to a named user type (UDT unit or type) by SIK.
    UserType {
        /// The type's SIK.
        sik: Sik,
    },
    /// Instance of a user FB or AOI.
    FbInstance {
        /// The FB/AOI unit.
        fb: Sik,
    },
    /// Instance of a system type (`TON_TIME`, `R_TRIG`, `ESTOP1` ...).
    SysInstance {
        /// Catalogue id and declared type name: `<entry id>:<TYPE NAME>` (upper case, e.g.
        /// `siemens.ctu:CTU_SINT`) since `lp-analysis/6` (ADR-0057, holdout3 C-1). One
        /// catalogue entry covers a family of sized instance types (`CTU_SINT` .. `CTU_ULINT`),
        /// and the declared type is part of the unit's semantics, so a change from `CTU_INT`
        /// to `CTU_SINT` must stay a change. [`sys_entry_id`] gives the entry id. A value
        /// without `:` is an entry id alone (IR written before `lp-analysis/6`).
        catalogue_id: String,
        /// Type version (`Version` attribute).
        version: Fact<String>,
        /// Members in order (IR-09).
        members: Vec<SysMember>,
        /// `true` if the member list was collected from uses because neither nested sections
        /// nor a catalogue entry gave it (IR-09).
        member_list_incomplete: bool,
    },
    /// Pointer-like type.
    Pointer {
        /// Which kind.
        kind: PointerKind,
    },
    /// A type that could not be resolved; all members overlap (`IR_SPEC.md` §5).
    Opaque {
        /// Why.
        reason: String,
    },
}

impl Type {
    /// An elementary type with its kind from [`ElementaryKind::from_type_name`] and an
    /// unknown bit width.
    pub fn elementary(name: impl Into<String>) -> Self {
        let name = name.into();
        let kind = ElementaryKind::from_type_name(&name);
        Self::Elementary {
            name,
            kind,
            bits: Fact::not_recorded(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elementary_kind_table() {
        assert_eq!(ElementaryKind::from_type_name("Bool"), ElementaryKind::Bool);
        assert_eq!(ElementaryKind::from_type_name("DInt"), ElementaryKind::Int);
        assert_eq!(
            ElementaryKind::from_type_name("UDINT"),
            ElementaryKind::Uint
        );
        assert_eq!(
            ElementaryKind::from_type_name("LReal"),
            ElementaryKind::Real
        );
        assert_eq!(ElementaryKind::from_type_name("Time"), ElementaryKind::Time);
        assert_eq!(ElementaryKind::from_type_name("DTL"), ElementaryKind::Other);
        assert_eq!(
            ElementaryKind::from_type_name("String[20]"),
            ElementaryKind::String
        );
        assert_eq!(
            ElementaryKind::from_type_name("DWord"),
            ElementaryKind::Word
        );
        assert_eq!(
            ElementaryKind::from_type_name("TON_TIME"),
            ElementaryKind::Other
        );
    }
}
