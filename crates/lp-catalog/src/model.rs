//! Catalogue entry schema (`INSTRUCTION_SEMANTICS.md` §1.1), as read from the data files.
//!
//! Every struct rejects unknown fields and every enum is closed: a field or value this build
//! does not know is an error, never ignored (fail closed, IR-35). Serialisation produces the
//! same shape and is used only for the content hash.

use serde::{Deserialize, Serialize};

/// Vendor family of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Vendor {
    /// Siemens (SimaticML, SIMATIC SD, SCL).
    Siemens,
    /// Rockwell (L5X).
    Rockwell,
    /// Vendor-neutral: IEC ST / SCL text operators and the fallback entries.
    Generic,
}

impl Vendor {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Siemens => "siemens",
            Self::Rockwell => "rockwell",
            Self::Generic => "generic",
        }
    }
}

/// Where a name occurs. Selects the matching rule (exact or ASCII case-folded) and the vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dialect {
    /// SimaticML LAD/FBD `Part Name` (exact match).
    SimaticmlPart,
    /// Built-in instruction called from SCL: the SimaticML SCL token stream `Instruction` name,
    /// and the same name in an SCL source, e.g. `INT_TO_REAL` (case-folded).
    SclInstruction,
    /// SimaticML structural element, e.g. `Negated`, `LabelDeclaration` (exact match).
    SimaticmlElement,
    /// SimaticML `TemplateValue Name` (exact match).
    SimaticmlTemplate,
    /// Data type of a system instance (interface member `Datatype`, SCL instance call type),
    /// e.g. `TON_TIME`, `FDBACK` (case-folded; Siemens identifier case rules UNVERIFIED).
    SystemType,
    /// SIMATIC SD instruction name (exact match).
    Sd,
    /// Studio 5000 L5X mnemonic (exact match).
    L5x,
    /// SCL / IEC ST operator or keyword (case-folded).
    St,
}

impl Dialect {
    /// Every dialect, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::SimaticmlPart,
        Self::SclInstruction,
        Self::SimaticmlElement,
        Self::SimaticmlTemplate,
        Self::SystemType,
        Self::Sd,
        Self::L5x,
        Self::St,
    ];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SimaticmlPart => "simaticml-part",
            Self::SclInstruction => "scl-instruction",
            Self::SimaticmlElement => "simaticml-element",
            Self::SimaticmlTemplate => "simaticml-template",
            Self::SystemType => "system-type",
            Self::Sd => "sd",
            Self::L5x => "l5x",
            Self::St => "st",
        }
    }

    /// `true` if names in this dialect are matched after ASCII upper-casing.
    ///
    /// IEC identifiers are case-insensitive; whether TIA Portal treats system type and
    /// instruction names the same way is UNVERIFIED (`crates/lp-lower/DESIGN_NOTES.md` L-03).
    pub const fn case_folded(self) -> bool {
        matches!(self, Self::SclInstruction | Self::SystemType | Self::St)
    }

    /// Vendors whose entries may carry names in this dialect.
    pub const fn allows_vendor(self, vendor: Vendor) -> bool {
        match self {
            Self::SimaticmlPart
            | Self::SclInstruction
            | Self::SimaticmlElement
            | Self::SimaticmlTemplate
            | Self::SystemType
            | Self::Sd => matches!(vendor, Vendor::Siemens),
            Self::L5x => matches!(vendor, Vendor::Rockwell),
            Self::St => matches!(vendor, Vendor::Generic),
        }
    }
}

/// What kind of construct an entry describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryClass {
    /// An instruction (box, contact, coil, timer, safety instruction, mnemonic).
    Instruction,
    /// A modifier of another element (pin negation).
    Modifier,
    /// Template or configuration values: type information only, changes are `attribute`
    /// changes.
    Attribute,
    /// Program control (jump, label, return, zone, loop).
    Control,
    /// A call form (§3.8): handled as a *Call* op, listed for completeness.
    CallForm,
    /// An SCL/ST operator or statement form (§3.11).
    Operator,
    /// The `unknown` fallback (§3.12, CR-3).
    Fallback,
    /// A name reported but not observed (§3.12 `known-name-unverified`, CR-6).
    KnownNameUnverified,
}

/// Status of one name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NameStatus {
    /// Observed in public export samples (research/08).
    Observed,
    /// Reported by a third-party tool or document only (research/03).
    ThirdParty,
    /// Not observed: UNVERIFIED.
    Unverified,
    /// Documented in a vendor documentation page that was read (a `url` source with an access
    /// date; catalogue `2026.12.4`, ADR-0054). Documented is not observed in an export.
    Documented,
}

/// A name pattern. Closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NamePattern {
    /// `<A>_TO_<B>` with `A`, `B` non-empty identifiers (type conversions).
    Conversion,
}

impl NamePattern {
    /// `true` if `upper` (already case-folded if the dialect folds) matches.
    pub fn matches(self, upper: &str) -> bool {
        match self {
            Self::Conversion => upper
                .split_once("_TO_")
                .is_some_and(|(a, b)| is_ident(a) && is_ident(b)),
        }
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A vendor name of an entry. Exactly one of `name` and `pattern` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Name {
    /// Dialect.
    pub dialect: Dialect,
    /// Exact name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Name pattern (matched only if no exact name matches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<NamePattern>,
    /// Pins that carry `Negated` for this name to apply (e.g. NC contact = `Contact` with
    /// `Negated Name="operand"`). Sorted, unique.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub negated: Vec<String>,
    /// Evidence for the name.
    pub status: NameStatus,
}

/// Applicable vendor `Version` attribute values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Versions {
    /// Versions the entry applies to; absent = every version. The v1 models are version
    /// independent (all-to-all, pins from wiring), so no entry restricts this yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applies: Option<Vec<String>>,
    /// Versions observed in samples (evidence only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observed: Vec<String>,
}

/// Pin direction (`INSTRUCTION_SEMANTICS.md` §1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinDir {
    /// Input.
    In,
    /// Output.
    Out,
    /// In/out (read and written).
    Inout,
    /// LAD power flow in.
    PowerIn,
    /// LAD power flow out.
    PowerOut,
    /// Not known: treated as both input and output (CR-2).
    Unknown,
}

impl PinDir {
    /// `true` if the pin is read.
    pub const fn is_input(self) -> bool {
        matches!(self, Self::In | Self::Inout | Self::PowerIn | Self::Unknown)
    }

    /// `true` if the pin is written.
    pub const fn is_output(self) -> bool {
        matches!(
            self,
            Self::Out | Self::Inout | Self::PowerOut | Self::Unknown
        )
    }
}

/// Status of a pin name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinStatus {
    /// Observed in samples.
    Observed,
    /// `name?` in the spec: UNVERIFIED. The direction is a hint only; consumers take it from
    /// wiring (CR-2).
    Unverified,
    /// Name and declaration (Input/Output/InOut) documented in a vendor documentation page
    /// that was read (ADR-0054). Used for directions like an observed pin.
    Documented,
}

/// One pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Pin {
    /// Pin name as exported (for variadic pins the stem: `in` for `in1`..`inN`).
    pub name: String,
    /// Direction (a hint only when `status` is `unverified`).
    pub dir: PinDir,
    /// Evidence for the pin name.
    pub status: PinStatus,
    /// Data type, only where the spec states one.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// Other observed spellings (e.g. `pt` for `PT` in V15.1 exports).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// `true` for `name1`..`nameN` (cardinality from `TemplateValue Card` or wiring).
    #[serde(default, skip_serializing_if = "is_false")]
    pub variadic: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if takes a reference
fn is_false(b: &bool) -> bool {
    !*b
}

/// Kind of state carried across scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StateKind {
    /// Internal state of an instance (timer/counter/safety instance, edge memory). CR-1:
    /// forces all-to-all dependence.
    Internal,
    /// An operand location that keeps its value when not written (set/reset coil operand,
    /// flip-flop memory operand, edge `bit` operand).
    Operand,
}

/// A state member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct StateMember {
    /// Name (a pin name for operand state; a member name or `instance` otherwise).
    pub name: String,
    /// Kind.
    pub kind: StateKind,
    /// Evidence for the member name.
    pub status: PinStatus,
}

/// A pseudo-location written as a side effect. Closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SideEffect {
    /// `FIOStatus(m)` for every F-I/O module of the op's F-runtime group, or of the device if
    /// the group is unknown (`ACK_GL`, §3.9).
    FioStatusRuntimeGroup,
}

/// One row of an exact dependence matrix: `out` ← `from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct DepRow {
    /// Output pin or state member.
    pub out: String,
    /// Input pins, state members and `$clock`. Sorted, unique.
    pub from: Vec<String>,
}

/// Dataflow dependence (`INSTRUCTION_SEMANTICS.md` §1.1 `dependence`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dependence {
    /// Every output and state member depends on every input, every state member and `Clock`
    /// if timed (CR-1).
    AllToAll,
    /// Explicit matrix. Outputs without a row (unlisted or wiring-only pins) are treated as
    /// all-to-all by [`Entry::dependence_of`].
    Exact(Vec<DepRow>),
}

/// Pure function names usable in formulas. Closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PureFn {
    /// Sine.
    Sin,
    /// Type conversion to the result type.
    Convert,
}

/// Comparison operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CmpOp {
    /// `=`
    Eq,
    /// `<>`
    Ne,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `<`
    Lt,
    /// `<=`
    Le,
}

/// A comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct CmpExpr {
    /// Operator.
    pub op: CmpOp,
    /// Left operand.
    pub lhs: Box<Expr>,
    /// Right operand.
    pub rhs: Box<Expr>,
}

/// Application of a pure function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ApplyExpr {
    /// Function.
    #[serde(rename = "fn")]
    pub func: PureFn,
    /// Arguments.
    pub args: Vec<Expr>,
}

/// The closed formula language (`INSTRUCTION_SEMANTICS.md` §2: `x⁻` = [`Expr::Prev`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Expr {
    /// Current value of an input pin.
    Pin(String),
    /// Value of a state member or operand at the start of the op (`x⁻`).
    Prev(String),
    /// All members `name1`..`nameN` of a variadic pin; only as a direct operand of an n-ary
    /// operator.
    Group(String),
    /// Boolean constant.
    Bool(bool),
    /// `¬e`
    Not(Box<Expr>),
    /// `e1 ∧ … ∧ en`
    And(Vec<Expr>),
    /// `e1 ∨ … ∨ en`
    Or(Vec<Expr>),
    /// `e1 ⊕ … ⊕ en`
    Xor(Vec<Expr>),
    /// `e1 + … + en`
    Add(Vec<Expr>),
    /// `e1 × … × en`
    Mul(Vec<Expr>),
    /// `e1 − e2` (exactly two operands).
    Sub(Vec<Expr>),
    /// `e1 / e2` (exactly two operands).
    Div(Vec<Expr>),
    /// Comparison.
    Cmp(CmpExpr),
    /// Pure function.
    Apply(ApplyExpr),
}

impl Expr {
    /// Visits every pin/state name the expression reads, with how it is referenced.
    pub fn for_each_ref(&self, f: &mut dyn FnMut(&str, RefKind)) {
        match self {
            Self::Pin(p) => f(p, RefKind::Pin),
            Self::Prev(p) => f(p, RefKind::Prev),
            Self::Group(p) => f(p, RefKind::Group),
            Self::Bool(_) => {}
            Self::Not(e) => e.for_each_ref(f),
            Self::And(v)
            | Self::Or(v)
            | Self::Xor(v)
            | Self::Add(v)
            | Self::Mul(v)
            | Self::Sub(v)
            | Self::Div(v) => {
                for e in v {
                    e.for_each_ref(f);
                }
            }
            Self::Cmp(c) => {
                c.lhs.for_each_ref(f);
                c.rhs.for_each_ref(f);
            }
            Self::Apply(a) => {
                for e in &a.args {
                    e.for_each_ref(f);
                }
            }
        }
    }

    /// `true` if the expression only uses Boolean operators (no arithmetic, comparison or
    /// function application).
    pub fn is_boolean(&self) -> bool {
        match self {
            Self::Pin(_) | Self::Prev(_) | Self::Group(_) | Self::Bool(_) => true,
            Self::Not(e) => e.is_boolean(),
            Self::And(v) | Self::Or(v) | Self::Xor(v) => v.iter().all(Self::is_boolean),
            Self::Add(_)
            | Self::Mul(_)
            | Self::Sub(_)
            | Self::Div(_)
            | Self::Cmp(_)
            | Self::Apply(_) => false,
        }
    }
}

/// How an expression refers to a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    /// [`Expr::Pin`].
    Pin,
    /// [`Expr::Prev`].
    Prev,
    /// [`Expr::Group`].
    Group,
}

/// `target⁺ = value` when `guard` holds (absent guard = always); otherwise `target` keeps its
/// value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Formula {
    /// Output pin or state member written.
    pub target: String,
    /// Guard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<Expr>,
    /// Value.
    pub value: Expr,
}

/// Named semantics kinds, for behaviour that the formula language does not express (time,
/// counting, control) or that is UNVERIFIED. Closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SemanticsKind {
    /// Pin negation modifier.
    PinNegation,
    /// Edge contact (edge-tested signal UNVERIFIED).
    EdgeContact,
    /// One-shot (Logix).
    OneShot,
    /// Flip-flop with UNVERIFIED dominance.
    FlipFlop,
    /// IEC on-delay timer.
    TimerOnDelay,
    /// IEC off-delay timer.
    TimerOffDelay,
    /// IEC pulse timer.
    TimerPulse,
    /// Retentive timer.
    TimerRetentive,
    /// SD timer coil.
    TimerCoil,
    /// Reset of a timer/counter instance or tag.
    InstanceReset,
    /// Preset load into a timer instance.
    TimerPreset,
    /// Up counter.
    CounterUp,
    /// Down counter.
    CounterDown,
    /// Up/down counter (catalogue `2026.12.4`).
    CounterUpDown,
    /// Counter instance type shared by several counter instructions (`IEC_COUNTER`; the
    /// instruction is chosen by the call, e.g. `"Db".CTU(...)`).
    CounterInstance,
    /// Timer instance type shared by several timer instructions (`IEC_TIMER`).
    TimerInstance,
    /// Selection of one of several inputs (`SEL`).
    Select,
    /// Move / copy with UNVERIFIED details.
    Move,
    /// Block copy with a length.
    Copy,
    /// Arithmetic with UNVERIFIED details (e.g. decrement).
    Arithmetic,
    /// Expression evaluation (`CPT`).
    Compute,
    /// Comparison with UNVERIFIED details (`LIM`, `MEQ`, `CMP`).
    Compare,
    /// Type information only.
    TypeTemplate,
    /// Configuration values of UNVERIFIED meaning (`f_user_card` ...).
    Configuration,
    /// Conditional jump.
    Jump,
    /// Jump if no power.
    JumpIfNot,
    /// Jump list / multi-way branch.
    JumpList,
    /// Jump target.
    Label,
    /// End of the body.
    Return,
    /// Call of a unit or routine.
    Call,
    /// Zone (`MCR`, `AFI`, `TND`).
    Zone,
    /// Loop.
    Loop,
    /// No operation.
    NoOp,
    /// Assignment.
    Assignment,
    /// Boolean operator.
    BooleanOperator,
    /// Arithmetic operator.
    ArithmeticOperator,
    /// Comparison operator.
    ComparisonOperator,
    /// Structured control flow.
    ControlFlow,
    /// Stateful instruction whose function is UNVERIFIED (F-system and Logix safety
    /// instructions).
    OpaqueStateful,
    /// Not known at all (fallback entries).
    Unknown,
}

/// A named semantics with a description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct NamedSemantics {
    /// Kind.
    pub kind: SemanticsKind,
    /// Description as in the spec, including every `UNVERIFIED` caveat.
    pub description: String,
}

/// Semantics of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Semantics {
    /// Formulas in the closed expression language (S-RES entries only).
    Formulas(Vec<Formula>),
    /// A named semantics kind.
    Named(NamedSemantics),
}

/// The IR construct an entry lowers to (`IR_SPEC.md` §6, §7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LowersTo {
    /// Pure node folded into expressions (contacts, `A`, `O`, `Not`, compare boxes).
    Expression,
    /// *Assign* op(s) (coils).
    Assign,
    /// A box whose wired outputs are assigned from its inputs per the dependence (`Move`,
    /// `Add`, ...), guarded by `en`.
    Box,
    /// `SetReset` op.
    SetReset,
    /// *Edge* op with explicit memory.
    Edge,
    /// *Stateful* op on an instance.
    Stateful,
    /// `PureCall` expression.
    PureCall,
    /// *Jump*.
    Jump,
    /// `JumpList`.
    JumpList,
    /// *Return*.
    Return,
    /// *Label*.
    Label,
    /// *Zone* begin/end.
    Zone,
    /// *Call*.
    Call,
    /// Nothing.
    NoOp,
    /// Modifies another element (pin negation).
    Modifier,
    /// Attribute only.
    Attribute,
    /// Operator inside an expression (ST text).
    Operator,
    /// Statement (ST text).
    Statement,
    /// *Opaque* op (`unknown`, `known-name-unverified`).
    Opaque,
}

/// Edge kind of an edge entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeKind {
    /// Rising.
    Rising,
    /// Falling.
    Falling,
}

/// Set/reset dominance (`IR_SPEC.md` §6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dominance {
    /// Set dominates.
    Set,
    /// Reset dominates.
    Reset,
    /// Not known (UNVERIFIED, VB-2).
    Unknown,
}

/// Encoding status (`INSTRUCTION_SEMANTICS.md` §1.2). Ordered by strength of evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EncodingStatus {
    /// Not observed and not reported: UNVERIFIED.
    #[serde(rename = "E-UNV")]
    EUnv,
    /// Reported by a third party only.
    #[serde(rename = "E-3P")]
    E3p,
    /// Observed in public export samples.
    #[serde(rename = "E-OBS")]
    EObs,
    /// Name and pins documented in a vendor documentation page that was read (URL and access
    /// date in `sources`; ADR-0054). Not observed in an export.
    #[serde(rename = "E-VEN")]
    EVen,
}

impl EncodingStatus {
    /// The spec spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EUnv => "E-UNV",
            Self::E3p => "E-3P",
            Self::EObs => "E-OBS",
            Self::EVen => "E-VEN",
        }
    }
}

/// Semantics status (`INSTRUCTION_SEMANTICS.md` §1.2). Ordered by strength of evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SemanticsStatus {
    /// UNVERIFIED: only dependence is modelled, conservatively.
    #[serde(rename = "S-UNV")]
    SUnv,
    /// Research-supported (IEC semantics or hand-checked worked example), not vendor-verified.
    #[serde(rename = "S-RES")]
    SRes,
    /// Behaviour described in a vendor documentation page that was read (URL and access date
    /// in `sources`; ADR-0054). Documented, not tested on a controller.
    #[serde(rename = "S-VEN")]
    SVen,
}

impl SemanticsStatus {
    /// The spec spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SUnv => "S-UNV",
            Self::SRes => "S-RES",
            Self::SVen => "S-VEN",
        }
    }
}

/// How analysis treats edges through the entry (`INSTRUCTION_SEMANTICS.md` CR-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Treatment {
    /// Dependence as stated; no flag.
    Precise,
    /// Recognised, per-pin semantics UNVERIFIED: edges carry `K(entry)` (`ANALYSIS_SPEC.md` §b.2).
    Coarse,
    /// Existence or encoding not observed: edges carry `W(...)` and can give *unknown*.
    Widened,
}

/// A source reference. Either a repository document with a section, or a URL with an access
/// date (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Source {
    /// Repository-relative document path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// Section, excerpt or reference inside `doc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Access date of `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessed: Option<String>,
}

/// One catalogue entry (`INSTRUCTION_SEMANTICS.md` §1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Entry {
    /// Catalogue id, e.g. `siemens.contact`.
    pub id: String,
    /// Human-readable title (the spec's row name).
    pub title: String,
    /// Vendor family.
    pub vendor: Vendor,
    /// Class.
    pub class: EntryClass,
    /// Section of `INSTRUCTION_SEMANTICS.md` the entry transcribes, e.g. `§3.1`.
    pub spec_ref: String,
    /// Names per dialect. Empty for entries listed in the spec without any name (they can only
    /// be reached by id; lookups of anything else give `unknown`).
    pub names: Vec<Name>,
    /// Version applicability.
    #[serde(default, skip_serializing_if = "versions_is_default")]
    pub versions: Versions,
    /// Pins listed in the spec. Pins not listed get their direction from wiring (CR-2) and
    /// all-to-all dependence.
    pub pins: Vec<Pin>,
    /// State carried across scans.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state: Vec<StateMember>,
    /// Reads `Clock` (`ANALYSIS_SPEC.md` §b.8).
    pub timed: bool,
    /// Pseudo-locations written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub side_effects: Vec<SideEffect>,
    /// Dependence.
    pub dependence: Dependence,
    /// Semantics.
    pub semantics: Semantics,
    /// IR construct.
    pub lowers_to: LowersTo,
    /// Edge kind (required iff `lowers_to` is `edge`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeKind>,
    /// Dominance (required iff `lowers_to` is `set-reset`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dominance: Option<Dominance>,
    /// Usable by the equivalence check (CR-4).
    pub equiv: bool,
    /// Safety instruction (F-system, GuardLogix safety).
    pub safety_op: bool,
    /// Encoding status; absent where the spec states none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding_status: Option<EncodingStatus>,
    /// Semantics status; absent where the spec states none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantics_status: Option<SemanticsStatus>,
    /// CR-6 treatment.
    pub treatment: Treatment,
    /// Sources (at least one).
    pub sources: Vec<Source>,
    /// Notes, including every `UNVERIFIED` caveat of the spec row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

fn versions_is_default(v: &Versions) -> bool {
    v.applies.is_none() && v.observed.is_empty()
}

/// Dependence of one output, as returned by [`Entry::dependence_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepSet<'a> {
    /// Every input pin (listed or wired), every state member, and `Clock` if timed.
    All,
    /// Exactly these inputs, state members and possibly `$clock`.
    Exact(&'a [String]),
}

/// Edge flag that analysis attaches to dependences through an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeFlag<'a> {
    /// No flag.
    None,
    /// `K(entry)`.
    Coarse(&'a str),
    /// `W(reason)`.
    Widened(WideningReason),
}

/// Widening reasons from the catalogue (`ANALYSIS_SPEC.md` §b.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WideningReason {
    /// `unknown-instruction` (FR-014).
    UnknownInstruction,
    /// `unverified-semantics`.
    UnverifiedSemantics,
}

impl WideningReason {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownInstruction => "unknown-instruction",
            Self::UnverifiedSemantics => "unverified-semantics",
        }
    }
}

/// The pseudo-input name for the clock in dependence rows.
pub const CLOCK: &str = "$clock";

impl Entry {
    /// The pin with this name or alias (exact spelling first, then ASCII case-folded).
    pub fn pin(&self, name: &str) -> Option<&Pin> {
        self.pins
            .iter()
            .find(|p| p.name == name || p.aliases.iter().any(|a| a == name))
            .or_else(|| {
                self.pins.iter().find(|p| {
                    p.name.eq_ignore_ascii_case(name)
                        || p.aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
                })
            })
    }

    /// Direction of a pin that may be taken from the catalogue (`IR_SPEC.md` §7.1 step 2a):
    /// only for observed pins. `None` means: take it from the callee interface, the system type
    /// or wiring, else direction-unknown (CR-2).
    pub fn catalogue_dir(&self, name: &str) -> Option<PinDir> {
        self.pin(name)
            .filter(|p| {
                matches!(p.status, PinStatus::Observed | PinStatus::Documented)
                    && p.dir != PinDir::Unknown
            })
            .map(|p| p.dir)
    }

    /// Dependence of an output pin or state member. Anything without an exact row is
    /// [`DepSet::All`] (conservative).
    pub fn dependence_of(&self, out: &str) -> DepSet<'_> {
        match &self.dependence {
            Dependence::AllToAll => DepSet::All,
            Dependence::Exact(rows) => {
                let canonical = self.pin(out).map_or(out, |p| p.name.as_str());
                rows.iter()
                    .find(|r| r.out == canonical)
                    .map_or(DepSet::All, |r| DepSet::Exact(&r.from))
            }
        }
    }

    /// `true` if the entry carries state across scans.
    pub fn is_stateful(&self) -> bool {
        !self.state.is_empty()
    }

    /// The flag analysis attaches to dependences through this entry (CR-6).
    pub fn edge_flag(&self) -> EdgeFlag<'_> {
        match self.treatment {
            Treatment::Precise => EdgeFlag::None,
            Treatment::Coarse => EdgeFlag::Coarse(&self.id),
            Treatment::Widened => EdgeFlag::Widened(if self.class == EntryClass::Fallback {
                WideningReason::UnknownInstruction
            } else {
                WideningReason::UnverifiedSemantics
            }),
        }
    }

    /// `true` if every listed pin name is observed or vendor-documented (the pin list may be
    /// used for directions, `IR_SPEC.md` §7.1 step 2a).
    pub fn pins_observed(&self) -> bool {
        self.pins
            .iter()
            .all(|p| matches!(p.status, PinStatus::Observed | PinStatus::Documented))
    }
}
