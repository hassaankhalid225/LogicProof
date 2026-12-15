//! Typed AST views over the lossless CST (rust-analyzer style).
//!
//! Every view wraps a [`SyntaxNode`] and only reads from it, so it always agrees with the tree
//! and carries exact byte ranges (`syntax().text_range()`). Accessors return `None` for parts
//! missing because of syntax errors; the matching diagnostics are in [`crate::Parse`].
#![allow(clippy::enum_glob_use)]

use crate::SyntaxKind::{self, *};
use crate::{SyntaxNode, SyntaxToken};

/// A typed view of a CST node.
pub trait AstNode: Sized {
    /// `true` if nodes of `kind` can be viewed as `Self`.
    fn can_cast(kind: SyntaxKind) -> bool;
    /// Views `node` as `Self` if its kind matches.
    fn cast(node: SyntaxNode) -> Option<Self>;
    /// The underlying node.
    fn syntax(&self) -> &SyntaxNode;
}

macro_rules! ast_node {
    ($(#[$meta:meta])* $name:ident: $($kind:ident)|+) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(SyntaxNode);

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                matches!(kind, $($kind)|+)
            }
            fn cast(node: SyntaxNode) -> Option<Self> {
                Self::can_cast(node.kind()).then(|| Self(node))
            }
            fn syntax(&self) -> &SyntaxNode {
                &self.0
            }
        }
    };
}

macro_rules! ast_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident($ty:ident)),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant($ty),)+
        }

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                $($ty::can_cast(kind))||+
            }
            fn cast(node: SyntaxNode) -> Option<Self> {
                $(if $ty::can_cast(node.kind()) {
                    return $ty::cast(node).map(Self::$variant);
                })+
                None
            }
            fn syntax(&self) -> &SyntaxNode {
                match self {
                    $(Self::$variant(it) => it.syntax(),)+
                }
            }
        }
    };
}

fn child<N: AstNode>(node: &SyntaxNode) -> Option<N> {
    node.children().find_map(N::cast)
}

fn children<N: AstNode>(node: &SyntaxNode) -> impl Iterator<Item = N> + use<N> {
    node.children().filter_map(N::cast)
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(rowan::NodeOrToken::into_token)
        .find(|t| t.kind() == kind)
}

fn first_significant_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(rowan::NodeOrToken::into_token)
        .find(|t| !t.kind().is_trivia())
}

/// Expression children that follow the token `after` (directly in `node`).
fn expr_after(node: &SyntaxNode, after: SyntaxKind) -> Option<Expr> {
    let mut seen = false;
    for element in node.children_with_tokens() {
        match element {
            rowan::NodeOrToken::Token(t) if t.kind() == after => seen = true,
            rowan::NodeOrToken::Node(n) if seen => {
                if let Some(e) = Expr::cast(n) {
                    return Some(e);
                }
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------- names

ast_node!(
    /// A declared name (block, variable, type, label, parameter, enum value).
    Name: NAME
);

impl Name {
    /// The identifier or quoted-name token.
    pub fn token(&self) -> Option<SyntaxToken> {
        first_significant_token(&self.0)
    }

    /// The name as written in the source, with the quotes of a quoted name removed. Case is
    /// preserved; matching rules are per format (`IR_SPEC` IR-05).
    pub fn text(&self) -> Option<String> {
        self.token().map(|t| unquote(t.text()))
    }
}

/// Removes the surrounding `"` of a Siemens quoted name; other text is returned unchanged.
pub fn unquote(text: &str) -> String {
    text.strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text)
        .to_owned()
}

// ---------------------------------------------------------------------- items

ast_node!(
    /// Root of every tree.
    SourceFile: SOURCE_FILE
);

impl SourceFile {
    /// Wraps the root of a parse (always a `SOURCE_FILE` node).
    pub(crate) fn from_root(node: SyntaxNode) -> Self {
        Self(node)
    }

    /// Top-level declarations in order.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        children(&self.0)
    }

    /// The statement list, for trees produced by [`crate::parse_statements`].
    pub fn statements(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_enum!(
    /// A top-level declaration.
    Item {
        /// `FUNCTION`, `FUNCTION_BLOCK`, `PROGRAM`, `ORGANIZATION_BLOCK`, `DATA_BLOCK`.
        Pou(Pou),
        /// `TYPE ... END_TYPE`.
        TypeDecl(TypeDecl),
        /// A global variable section such as `VAR_GLOBAL ... END_VAR`.
        VarSection(VarSection),
        /// A pragma between declarations.
        Pragma(Pragma),
        /// `NAMESPACE path … END_NAMESPACE` (Siemens SCL / SIMATIC SD only).
        Namespace(NamespaceDecl),
    }
);

ast_node!(
    /// `NAMESPACE path <declarations> END_NAMESPACE` (SIMATIC SD / SCL sources; the meaning of
    /// the path is UNVERIFIED, see `SPIKE_S02.md`).
    NamespaceDecl: NAMESPACE_DECL
);

impl NamespaceDecl {
    /// The path after `NAMESPACE`.
    pub fn name(&self) -> Option<NamespaceName> {
        child(&self.0)
    }

    /// The declarations inside the block, in order. Nested namespace blocks are not supported
    /// and appear as `ERROR` nodes, not as items.
    pub fn items(&self) -> impl Iterator<Item = Item> + use<> {
        children(&self.0)
    }

    /// `true` if the block is closed by `END_NAMESPACE`.
    pub fn is_terminated(&self) -> bool {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .any(|t| t.kind() == IDENT && t.text().eq_ignore_ascii_case("END_NAMESPACE"))
    }
}

ast_node!(
    /// The dotted path of a [`NamespaceDecl`] (`Unit.Part`).
    NamespaceName: NAMESPACE_NAME
);

impl NamespaceName {
    /// The segments as written (case kept), or `None` if the path is malformed (empty, a
    /// trailing `.`, or anything other than identifiers separated by single dots).
    pub fn segments(&self) -> Option<Vec<String>> {
        let mut segments = Vec::new();
        let mut want_ident = true;
        for t in self
            .0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .filter(|t| !t.kind().is_trivia())
        {
            match (t.kind(), want_ident) {
                (IDENT, true) => segments.push(t.text().to_owned()),
                (DOT, false) => {}
                _ => return None,
            }
            want_ident = !want_ident;
        }
        (!segments.is_empty() && !want_ident).then_some(segments)
    }

    /// The path joined with `.` (`Unit.Part`), or `None` if it is malformed.
    pub fn path(&self) -> Option<String> {
        self.segments().map(|s| s.join("."))
    }
}

ast_node!(
    /// A program organisation unit or Siemens block.
    Pou: FUNCTION_DECL | FUNCTION_BLOCK_DECL | PROGRAM_DECL | ORGANIZATION_BLOCK_DECL | DATA_BLOCK_DECL
);

/// Kind of a [`Pou`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PouKind {
    /// `FUNCTION` (Siemens FC).
    Function,
    /// `FUNCTION_BLOCK` (Siemens FB).
    FunctionBlock,
    /// `PROGRAM`.
    Program,
    /// `ORGANIZATION_BLOCK` (Siemens OB).
    OrganizationBlock,
    /// `DATA_BLOCK` (Siemens DB).
    DataBlock,
}

impl Pou {
    /// Kind of block.
    pub fn kind(&self) -> PouKind {
        match self.0.kind() {
            FUNCTION_DECL => PouKind::Function,
            FUNCTION_BLOCK_DECL => PouKind::FunctionBlock,
            PROGRAM_DECL => PouKind::Program,
            ORGANIZATION_BLOCK_DECL => PouKind::OrganizationBlock,
            _ => PouKind::DataBlock,
        }
    }
    /// Block name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Return type of a `FUNCTION`.
    pub fn return_type(&self) -> Option<TypeRef> {
        child::<ReturnType>(&self.0).and_then(|r| child(&r.0))
    }
    /// Header and member pragmas directly on the block (e.g. `{ S7_Optimized_Access := 'TRUE' }`).
    pub fn pragmas(&self) -> impl Iterator<Item = Pragma> + use<> {
        children(&self.0)
    }
    /// Header attributes such as `VERSION : 0.1`.
    pub fn header_attrs(&self) -> impl Iterator<Item = HeaderAttr> + use<> {
        children(&self.0)
    }
    /// Header flags such as `NON_RETAIN`.
    pub fn header_flags(&self) -> impl Iterator<Item = HeaderFlag> + use<> {
        children(&self.0)
    }
    /// For `DATA_BLOCK`: the instance FB, UDT or inline `STRUCT` the block is based on.
    pub fn data_block_type(&self) -> Option<TypeRef> {
        child(&self.0)
    }
    /// Variable sections in order.
    pub fn var_sections(&self) -> impl Iterator<Item = VarSection> + use<> {
        children(&self.0)
    }
    /// Statement body (after `BEGIN` in SCL). For `DATA_BLOCK` these are start-value assignments.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_node!(
    /// Return type wrapper of a function.
    ReturnType: RETURN_TYPE
);

ast_node!(
    /// `TITLE = ...`, `VERSION : 0.1`, ...
    HeaderAttr: HEADER_ATTR
);

impl HeaderAttr {
    /// Attribute word as written (`VERSION`).
    pub fn key(&self) -> Option<SyntaxToken> {
        first_significant_token(&self.0)
    }
    /// Value text: the rest of the line after `:` or `=`, trimmed.
    pub fn value_text(&self) -> String {
        let mut seen_separator = false;
        let mut out = String::new();
        for t in self
            .0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
        {
            if !seen_separator {
                seen_separator = matches!(t.kind(), COLON | EQ);
                continue;
            }
            out.push_str(t.text());
        }
        out.trim().to_owned()
    }
}

ast_node!(
    /// `NON_RETAIN`, `KNOW_HOW_PROTECT`, ...
    HeaderFlag: HEADER_FLAG
);

impl HeaderFlag {
    /// The flag token.
    pub fn token(&self) -> Option<SyntaxToken> {
        first_significant_token(&self.0)
    }
}

ast_node!(
    /// `{ ... }` pragma or attribute list.
    Pragma: PRAGMA
);

impl Pragma {
    /// `name := value` entries.
    pub fn entries(&self) -> impl Iterator<Item = PragmaEntry> + use<> {
        children(&self.0)
    }
    /// `true` if the pragma has content that is not `name := value`.
    pub fn has_raw_items(&self) -> bool {
        self.0.children().any(|n| n.kind() == PRAGMA_ITEM)
    }
}

ast_node!(
    /// `name := value` inside a pragma.
    PragmaEntry: PRAGMA_ENTRY
);

impl PragmaEntry {
    /// Attribute name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Raw value text after `:=`, trimmed (quotes kept: `'TRUE'` or `"TRUE"`).
    pub fn value_text(&self) -> String {
        let mut seen = false;
        let mut out = String::new();
        for t in self
            .0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
        {
            if seen {
                out.push_str(t.text());
            } else {
                seen = t.kind() == ASSIGN;
            }
        }
        out.trim().to_owned()
    }
}

ast_node!(
    /// `TYPE ... END_TYPE`.
    TypeDecl: TYPE_DECL
);

impl TypeDecl {
    /// Type definitions in order.
    pub fn defs(&self) -> impl Iterator<Item = TypeDef> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// One type definition.
    TypeDef: TYPE_DEF
);

impl TypeDef {
    /// Type name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Definition.
    pub fn ty(&self) -> Option<TypeRef> {
        child(&self.0)
    }
    /// Header attributes (Siemens UDT form).
    pub fn header_attrs(&self) -> impl Iterator<Item = HeaderAttr> + use<> {
        children(&self.0)
    }
}

// ---------------------------------------------------------------------- declarations

ast_node!(
    /// `VAR_* ... END_VAR`.
    VarSection: VAR_SECTION
);

/// Kind of a [`VarSection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VarSectionKind {
    /// `VAR` (static in FBs, local in functions and programs).
    Var,
    /// `VAR_INPUT`.
    Input,
    /// `VAR_OUTPUT`.
    Output,
    /// `VAR_IN_OUT`.
    InOut,
    /// `VAR_TEMP`.
    Temp,
    /// `VAR_STAT` (UNVERIFIED keyword, accepted for tolerance).
    Stat,
    /// `VAR_GLOBAL`.
    Global,
    /// `VAR_EXTERNAL`.
    External,
}

impl VarSection {
    /// Section kind (from the opening keyword).
    pub fn kind(&self) -> Option<VarSectionKind> {
        Some(match first_significant_token(&self.0)?.kind() {
            VAR_KW => VarSectionKind::Var,
            VAR_INPUT_KW => VarSectionKind::Input,
            VAR_OUTPUT_KW => VarSectionKind::Output,
            VAR_IN_OUT_KW => VarSectionKind::InOut,
            VAR_TEMP_KW => VarSectionKind::Temp,
            VAR_STAT_KW => VarSectionKind::Stat,
            VAR_GLOBAL_KW => VarSectionKind::Global,
            VAR_EXTERNAL_KW => VarSectionKind::External,
            _ => return None,
        })
    }
    /// `CONSTANT` qualifier.
    pub fn is_constant(&self) -> bool {
        token(&self.0, CONSTANT_KW).is_some()
    }
    /// `RETAIN` qualifier.
    pub fn is_retain(&self) -> bool {
        token(&self.0, RETAIN_KW).is_some()
    }
    /// `NON_RETAIN` qualifier.
    pub fn is_non_retain(&self) -> bool {
        token(&self.0, NON_RETAIN_KW).is_some()
    }
    /// Contextual section qualifiers that are not keywords, upper-cased, in order:
    /// `PERSISTENT` (CODESYS) and `DB_SPECIFIC` (TIA Portal "set in IDB" retentivity,
    /// UNVERIFIED against the SCL reference).
    pub fn word_qualifiers(&self) -> Vec<String> {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .filter(|t| t.kind() == IDENT)
            .map(|t| t.text().to_ascii_uppercase())
            .collect()
    }
    /// Declarations in order.
    pub fn decls(&self) -> impl Iterator<Item = VarDecl> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// `a, b : INT := 0;`
    VarDecl: VAR_DECL
);

impl VarDecl {
    /// Declared names (several for `a, b : INT`).
    pub fn names(&self) -> impl Iterator<Item = Name> + use<> {
        children(&self.0)
    }
    /// Declared type.
    pub fn ty(&self) -> Option<TypeRef> {
        child(&self.0)
    }
    /// `AT %...` address token.
    pub fn address(&self) -> Option<SyntaxToken> {
        child::<AtClause>(&self.0).and_then(|a| token(&a.0, DIRECT_ADDRESS))
    }
    /// Initial value.
    pub fn initializer(&self) -> Option<Initializer> {
        child(&self.0)
    }
    /// Member attributes (`{ ExternalAccessible := 'False' }`).
    pub fn pragmas(&self) -> impl Iterator<Item = Pragma> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// `AT %IX0.0`.
    AtClause: AT_CLAUSE
);

ast_enum!(
    /// A type reference or inline type.
    TypeRef {
        /// `INT`, `"UDT"`, `TON`.
        Named(NamedType),
        /// `STRING[20]`.
        String(StringType),
        /// `ARRAY[..] OF T`.
        Array(ArrayType),
        /// `STRUCT ... END_STRUCT`.
        Struct(StructType),
        /// `(a, b, c)` or `INT (a := 1)`.
        Enum(EnumType),
        /// `INT (0..100)`.
        Subrange(SubrangeType),
        /// `POINTER TO T`.
        Pointer(PointerType),
        /// `REF_TO T`.
        Ref(RefType),
    }
);

ast_node!(
    /// Named type.
    NamedType: NAMED_TYPE
);

impl NamedType {
    /// Type name as written, quotes removed, qualified parts joined with `.`.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for t in self
            .0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
        {
            match t.kind() {
                IDENT => out.push_str(t.text()),
                QUOTED_IDENT => out.push_str(&unquote(t.text())),
                DOT => out.push('.'),
                _ => {}
            }
        }
        out
    }
    /// `true` for a Siemens quoted name (user type or block).
    pub fn is_quoted(&self) -> bool {
        token(&self.0, QUOTED_IDENT).is_some()
    }
}

ast_node!(
    /// `STRING[n]` / `WSTRING(n)`.
    StringType: STRING_TYPE
);

impl StringType {
    /// Length expression.
    pub fn length(&self) -> Option<Expr> {
        child(&self.0)
    }
}

ast_node!(
    /// `ARRAY [dims] OF element`.
    ArrayType: ARRAY_TYPE
);

impl ArrayType {
    /// Dimensions.
    pub fn dims(&self) -> impl Iterator<Item = ArrayDim> + use<> {
        children(&self.0)
    }
    /// Element type.
    pub fn element(&self) -> Option<TypeRef> {
        child(&self.0)
    }
}

ast_node!(
    /// `lo..hi` or `*`.
    ArrayDim: ARRAY_DIM
);

impl ArrayDim {
    /// `true` for a variable-length dimension `*`.
    pub fn is_star(&self) -> bool {
        token(&self.0, STAR).is_some()
    }
    /// Lower bound.
    pub fn lower(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Upper bound.
    pub fn upper(&self) -> Option<Expr> {
        expr_after(&self.0, DOTDOT)
    }
}

ast_node!(
    /// `STRUCT ... END_STRUCT`.
    StructType: STRUCT_TYPE
);

impl StructType {
    /// Members in order.
    pub fn members(&self) -> impl Iterator<Item = VarDecl> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// Enumeration type.
    EnumType: ENUM_TYPE
);

impl EnumType {
    /// Base type (`INT` in `INT (a := 1)`).
    pub fn base(&self) -> Option<NamedType> {
        child(&self.0)
    }
    /// Values.
    pub fn variants(&self) -> impl Iterator<Item = EnumVariant> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// One enumeration value.
    EnumVariant: ENUM_VARIANT
);

impl EnumVariant {
    /// Value name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Explicit value.
    pub fn value(&self) -> Option<Expr> {
        child(&self.0)
    }
}

ast_node!(
    /// `INT (lo..hi)`.
    SubrangeType: SUBRANGE_TYPE
);

impl SubrangeType {
    /// Base type.
    pub fn base(&self) -> Option<NamedType> {
        child(&self.0)
    }
    /// Lower bound.
    pub fn lower(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Upper bound.
    pub fn upper(&self) -> Option<Expr> {
        expr_after(&self.0, DOTDOT)
    }
}

ast_node!(
    /// `POINTER TO T`.
    PointerType: POINTER_TYPE
);

impl PointerType {
    /// Target type.
    pub fn target(&self) -> Option<TypeRef> {
        child(&self.0)
    }
}

ast_node!(
    /// `REF_TO T`.
    RefType: REF_TYPE
);

impl RefType {
    /// Target type.
    pub fn target(&self) -> Option<TypeRef> {
        child(&self.0)
    }
}

ast_enum!(
    /// Initial value of a declaration.
    Initializer {
        /// Expression.
        Expr(Expr),
        /// `[ ... ]`.
        Array(ArrayInit),
        /// `( member := value, ... )`.
        Struct(StructInit),
    }
);

ast_node!(
    /// `[1, 2, 3(0)]`.
    ArrayInit: ARRAY_INIT
);

impl ArrayInit {
    /// Elements (repetitions are [`ArrayInitElement::Repeat`]).
    pub fn elements(&self) -> impl Iterator<Item = ArrayInitElement> + use<> {
        children(&self.0)
    }
}

ast_enum!(
    /// Element of an array initialiser.
    ArrayInitElement {
        /// A single value.
        Value(Initializer),
        /// `n(value)`.
        Repeat(ArrayInitRepeat),
    }
);

ast_node!(
    /// `n(value)`.
    ArrayInitRepeat: ARRAY_INIT_REPEAT
);

impl ArrayInitRepeat {
    /// Repetition count token.
    pub fn count(&self) -> Option<SyntaxToken> {
        token(&self.0, INT_NUMBER)
    }
    /// Repeated value.
    pub fn value(&self) -> Option<Initializer> {
        child(&self.0)
    }
}

ast_node!(
    /// `(a := 1, b := 2)`.
    StructInit: STRUCT_INIT
);

impl StructInit {
    /// Fields.
    pub fn fields(&self) -> impl Iterator<Item = StructInitField> + use<> {
        children(&self.0)
    }
}

ast_node!(
    /// `member := value`.
    StructInitField: STRUCT_INIT_FIELD
);

impl StructInitField {
    /// Member name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Value.
    pub fn value(&self) -> Option<Initializer> {
        child(&self.0)
    }
}

// ---------------------------------------------------------------------- statements

ast_node!(
    /// Statement list.
    StmtList: STMT_LIST
);

impl StmtList {
    /// Statements in order (pragmas, parenthesised comments `(/* ... */)` and error nodes
    /// between statements are skipped; error nodes are reported as diagnostics).
    pub fn statements(&self) -> impl Iterator<Item = Stmt> + use<> {
        children(&self.0)
    }
}

ast_enum!(
    /// A statement.
    Stmt {
        /// `x := e;`
        Assign(AssignStmt),
        /// `f(...);`
        Expr(ExprStmt),
        /// `IF`.
        If(IfStmt),
        /// `CASE`.
        Case(CaseStmt),
        /// `FOR`.
        For(ForStmt),
        /// `WHILE`.
        While(WhileStmt),
        /// `REPEAT`.
        Repeat(RepeatStmt),
        /// `EXIT;`
        Exit(ExitStmt),
        /// `CONTINUE;`
        Continue(ContinueStmt),
        /// `RETURN;`
        Return(ReturnStmt),
        /// `GOTO label;`
        Goto(GotoStmt),
        /// `label:`
        Label(LabelStmt),
        /// `REGION ... END_REGION`.
        Region(RegionStmt),
        /// `;`
        Empty(EmptyStmt),
    }
);

ast_node!(
    /// Assignment.
    AssignStmt: ASSIGN_STMT
);

impl AssignStmt {
    /// Assigned location.
    pub fn target(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Assigned value of a plain `:=` assignment. `None` for a combined assignment such as
    /// `#x += 1;` (see [`AssignStmt::compound_op`]), so code that does not handle combined
    /// assignments cannot mistake `x += 1` for `x := 1`.
    pub fn value(&self) -> Option<Expr> {
        expr_after(&self.0, ASSIGN)
    }
    /// Operator token: `:=`, or `+=`, `-=`, `*=`, `/=` for a combined assignment.
    pub fn op_token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .find(|t| {
                matches!(
                    t.kind(),
                    ASSIGN | PLUS_ASSIGN | MINUS_ASSIGN | STAR_ASSIGN | SLASH_ASSIGN
                )
            })
    }
    /// For a Siemens SCL combined assignment (`#x += e;`), the binary operator it applies
    /// (`x := x + e`); `None` for a plain `:=` assignment.
    pub fn compound_op(&self) -> Option<BinaryOp> {
        Some(match self.op_token()?.kind() {
            PLUS_ASSIGN => BinaryOp::Add,
            MINUS_ASSIGN => BinaryOp::Sub,
            STAR_ASSIGN => BinaryOp::Mul,
            SLASH_ASSIGN => BinaryOp::Div,
            _ => return None,
        })
    }
    /// Right-hand side after the operator, for plain and combined assignments.
    pub fn rhs(&self) -> Option<Expr> {
        let op = self.op_token()?.kind();
        expr_after(&self.0, op)
    }
}

ast_node!(
    /// Call (or invalid expression) statement.
    ExprStmt: EXPR_STMT
);

impl ExprStmt {
    /// The expression; a [`Expr::Call`] in valid code.
    pub fn expr(&self) -> Option<Expr> {
        child(&self.0)
    }
}

ast_node!(
    /// `IF c THEN ... ELSIF ... ELSE ... END_IF`.
    IfStmt: IF_STMT
);

impl IfStmt {
    /// Condition.
    pub fn condition(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// `THEN` branch.
    pub fn then_branch(&self) -> Option<StmtList> {
        child(&self.0)
    }
    /// `ELSIF` branches.
    pub fn elsif_branches(&self) -> impl Iterator<Item = ElsifBranch> + use<> {
        children(&self.0)
    }
    /// `ELSE` branch.
    pub fn else_branch(&self) -> Option<StmtList> {
        child::<ElseBranch>(&self.0).and_then(|e| child(&e.0))
    }
}

ast_node!(
    /// `ELSIF c THEN ...`.
    ElsifBranch: ELSIF_BRANCH
);

impl ElsifBranch {
    /// Condition.
    pub fn condition(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_node!(
    /// `ELSE ...` of an `IF`.
    ElseBranch: ELSE_BRANCH
);

ast_node!(
    /// `CASE e OF ... END_CASE`.
    CaseStmt: CASE_STMT
);

impl CaseStmt {
    /// Selector.
    pub fn selector(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Alternatives.
    pub fn arms(&self) -> impl Iterator<Item = CaseArm> + use<> {
        children(&self.0)
    }
    /// `ELSE` body.
    pub fn else_branch(&self) -> Option<StmtList> {
        self.0
            .children()
            .find(|n| n.kind() == CASE_ELSE)
            .and_then(|n| child(&n))
    }
}

ast_node!(
    /// `labels: statements`.
    CaseArm: CASE_ARM
);

/// One label of a [`CaseArm`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CaseLabel {
    /// A single value.
    Value(Expr),
    /// `lo..hi`.
    Range(CaseRange),
}

impl CaseArm {
    /// Labels in order.
    pub fn labels(&self) -> Vec<CaseLabel> {
        self.0
            .children()
            .filter_map(|n| {
                if n.kind() == CASE_RANGE {
                    CaseRange::cast(n).map(CaseLabel::Range)
                } else {
                    Expr::cast(n).map(CaseLabel::Value)
                }
            })
            .collect()
    }
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_node!(
    /// `lo..hi` case label.
    CaseRange: CASE_RANGE
);

impl CaseRange {
    /// Lower bound.
    pub fn lower(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Upper bound.
    pub fn upper(&self) -> Option<Expr> {
        expr_after(&self.0, DOTDOT)
    }
}

ast_node!(
    /// `FOR v := a TO b BY c DO ... END_FOR`.
    ForStmt: FOR_STMT
);

impl ForStmt {
    /// Control variable.
    pub fn variable(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Start value.
    pub fn start(&self) -> Option<Expr> {
        expr_after(&self.0, ASSIGN)
    }
    /// End value.
    pub fn end(&self) -> Option<Expr> {
        expr_after(&self.0, TO_KW)
    }
    /// Step (`BY`).
    pub fn step(&self) -> Option<Expr> {
        expr_after(&self.0, BY_KW)
    }
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_node!(
    /// `WHILE c DO ... END_WHILE`.
    WhileStmt: WHILE_STMT
);

impl WhileStmt {
    /// Condition.
    pub fn condition(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

ast_node!(
    /// `REPEAT ... UNTIL c END_REPEAT`.
    RepeatStmt: REPEAT_STMT
);

impl RepeatStmt {
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
    /// Exit condition.
    pub fn condition(&self) -> Option<Expr> {
        expr_after(&self.0, UNTIL_KW)
    }
}

ast_node!(
    /// `EXIT;`
    ExitStmt: EXIT_STMT
);
ast_node!(
    /// `CONTINUE;`
    ContinueStmt: CONTINUE_STMT
);
ast_node!(
    /// `RETURN;`
    ReturnStmt: RETURN_STMT
);
ast_node!(
    /// `;`
    EmptyStmt: EMPTY_STMT
);

ast_node!(
    /// `GOTO label;`
    GotoStmt: GOTO_STMT
);

impl GotoStmt {
    /// Target label.
    pub fn label(&self) -> Option<NameRef> {
        child(&self.0)
    }
}

ast_node!(
    /// `label:`
    LabelStmt: LABEL_STMT
);

impl LabelStmt {
    /// Label name.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
}

ast_node!(
    /// `REGION title ... END_REGION`.
    RegionStmt: REGION_STMT
);

impl RegionStmt {
    /// Title text (rest of the `REGION` line), trimmed.
    pub fn title(&self) -> String {
        self.0
            .children()
            .find(|n| n.kind() == REGION_NAME)
            .map(|n| n.text().to_string().trim().to_owned())
            .unwrap_or_default()
    }
    /// Text after `END_REGION` on the same line, trimmed (empty if none).
    pub fn end_title(&self) -> String {
        self.0
            .children()
            .find(|n| n.kind() == REGION_END_NAME)
            .map(|n| n.text().to_string().trim().to_owned())
            .unwrap_or_default()
    }
    /// Body.
    pub fn body(&self) -> Option<StmtList> {
        child(&self.0)
    }
}

// ---------------------------------------------------------------------- expressions

ast_enum!(
    /// An expression.
    Expr {
        /// Literal.
        Literal(Literal),
        /// Name.
        NameRef(NameRef),
        /// `#local`.
        LocalRef(LocalRef),
        /// `%I0.0`.
        AddressRef(AddressRef),
        /// `Type#Value`.
        EnumValue(EnumValue),
        /// `base.member`.
        Member(MemberExpr),
        /// `base[i, j]`.
        Index(IndexExpr),
        /// `callee(args)`.
        Call(CallExpr),
        /// `(e)`.
        Paren(ParenExpr),
        /// `a op b`.
        Binary(BinExpr),
        /// `op a`.
        Unary(UnaryExpr),
        /// `p^`.
        Deref(DerefExpr),
    }
);

ast_node!(
    /// Literal.
    Literal: LITERAL
);

/// Kind of a [`Literal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LiteralKind {
    /// Integer (decimal or based).
    Int,
    /// Real.
    Real,
    /// `'...'`.
    String,
    /// `"..."` (IEC only).
    WString,
    /// `TYPE#value`.
    Typed,
    /// `T#...`.
    Duration,
    /// `D#...`.
    Date,
    /// `TOD#...`.
    TimeOfDay,
    /// `DT#...`.
    DateAndTime,
    /// `TRUE` / `FALSE`.
    Bool,
}

impl Literal {
    /// The literal token.
    pub fn token(&self) -> Option<SyntaxToken> {
        first_significant_token(&self.0)
    }
    /// Kind of literal.
    pub fn kind(&self) -> Option<LiteralKind> {
        Some(match self.token()?.kind() {
            INT_NUMBER => LiteralKind::Int,
            REAL_NUMBER => LiteralKind::Real,
            STRING_LIT => LiteralKind::String,
            WSTRING_LIT => LiteralKind::WString,
            TYPED_LIT => LiteralKind::Typed,
            TIME_LIT => LiteralKind::Duration,
            DATE_LIT => LiteralKind::Date,
            TOD_LIT => LiteralKind::TimeOfDay,
            DT_LIT => LiteralKind::DateAndTime,
            TRUE_KW | FALSE_KW => LiteralKind::Bool,
            _ => return None,
        })
    }
}

ast_node!(
    /// Name reference (identifier or Siemens quoted global name).
    NameRef: NAME_REF
);

impl NameRef {
    /// The name token.
    pub fn token(&self) -> Option<SyntaxToken> {
        first_significant_token(&self.0)
    }
    /// Text with quotes removed.
    pub fn text(&self) -> Option<String> {
        self.token().map(|t| unquote(t.text()))
    }
    /// `true` for a Siemens `"quoted"` (global) name.
    pub fn is_quoted(&self) -> bool {
        self.token().is_some_and(|t| t.kind() == QUOTED_IDENT)
    }
}

ast_node!(
    /// `#name`.
    LocalRef: LOCAL_REF
);

impl LocalRef {
    /// Name token after `#`.
    pub fn name_token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .find(|t| matches!(t.kind(), IDENT | QUOTED_IDENT))
    }
    /// Name without `#` and quotes.
    pub fn text(&self) -> Option<String> {
        self.name_token().map(|t| unquote(t.text()))
    }
}

ast_node!(
    /// `%I0.0`.
    AddressRef: ADDRESS_REF
);

impl AddressRef {
    /// Address token.
    pub fn token(&self) -> Option<SyntaxToken> {
        token(&self.0, DIRECT_ADDRESS)
    }
}

ast_node!(
    /// `Type#Value`.
    EnumValue: ENUM_VALUE
);

ast_node!(
    /// `base.member`.
    MemberExpr: MEMBER_EXPR
);

impl MemberExpr {
    /// Base expression.
    pub fn base(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Member after the dot (a `NameRef` or `LocalRef`).
    pub fn member(&self) -> Option<Expr> {
        expr_after(&self.0, DOT)
    }
}

ast_node!(
    /// `base[i, j]`.
    IndexExpr: INDEX_EXPR
);

impl IndexExpr {
    /// Base expression.
    pub fn base(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Index expressions.
    pub fn indices(&self) -> Vec<Expr> {
        let mut seen = false;
        let mut out = Vec::new();
        for element in self.0.children_with_tokens() {
            match element {
                rowan::NodeOrToken::Token(t) if t.kind() == LBRACKET => seen = true,
                rowan::NodeOrToken::Node(n) if seen => out.extend(Expr::cast(n)),
                _ => {}
            }
        }
        out
    }
}

ast_node!(
    /// `callee(args)`.
    CallExpr: CALL_EXPR
);

impl CallExpr {
    /// Called function, FB instance or method path.
    pub fn callee(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Arguments in order.
    pub fn args(&self) -> impl Iterator<Item = Arg> + use<> {
        child::<ArgList>(&self.0)
            .into_iter()
            .flat_map(|l| children::<Arg>(&l.0))
    }
}

ast_node!(
    /// `( ... )` of a call.
    ArgList: ARG_LIST
);

ast_enum!(
    /// Call argument.
    Arg {
        /// Positional argument.
        Positional(PositionalArg),
        /// `name := value` (input or in/out).
        Named(NamedArg),
        /// `name => target` (output).
        Output(OutputArg),
    }
);

ast_node!(
    /// Positional argument.
    PositionalArg: ARG
);

impl PositionalArg {
    /// Value.
    pub fn value(&self) -> Option<Expr> {
        child(&self.0)
    }
}

ast_node!(
    /// `name := value`.
    NamedArg: NAMED_ARG
);

impl NamedArg {
    /// Formal parameter.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// Actual value (absent for an empty actual such as `ACK_NEC := ,`).
    pub fn value(&self) -> Option<Expr> {
        expr_after(&self.0, ASSIGN)
    }
}

ast_node!(
    /// `name => target`, optionally `NOT name => target`.
    OutputArg: OUTPUT_ARG
);

impl OutputArg {
    /// Formal parameter.
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    /// `NOT` before the name (negated output).
    pub fn is_negated(&self) -> bool {
        token(&self.0, NOT_KW).is_some()
    }
    /// Target (absent for an unconnected output such as `et =>`).
    pub fn target(&self) -> Option<Expr> {
        expr_after(&self.0, ARROW)
    }
}

ast_node!(
    /// `(e)`.
    ParenExpr: PAREN_EXPR
);

impl ParenExpr {
    /// Inner expression.
    pub fn inner(&self) -> Option<Expr> {
        child(&self.0)
    }
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BinaryOp {
    /// `OR`.
    Or,
    /// `XOR`.
    Xor,
    /// `AND` or `&`.
    And,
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
    /// `+`.
    Add,
    /// `-`.
    Sub,
    /// `*`.
    Mul,
    /// `/`.
    Div,
    /// `MOD`.
    Mod,
    /// `**`.
    Pow,
}

ast_node!(
    /// `lhs op rhs`.
    BinExpr: BIN_EXPR
);

impl BinExpr {
    /// Left operand.
    pub fn lhs(&self) -> Option<Expr> {
        child(&self.0)
    }
    /// Operator token.
    pub fn op_token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .find(|t| !t.kind().is_trivia())
    }
    /// Operator.
    pub fn op(&self) -> Option<BinaryOp> {
        Some(match self.op_token()?.kind() {
            OR_KW => BinaryOp::Or,
            XOR_KW => BinaryOp::Xor,
            AND_KW | AMP => BinaryOp::And,
            EQ => BinaryOp::Eq,
            NEQ => BinaryOp::Ne,
            LT => BinaryOp::Lt,
            LE => BinaryOp::Le,
            GT => BinaryOp::Gt,
            GE => BinaryOp::Ge,
            PLUS => BinaryOp::Add,
            MINUS => BinaryOp::Sub,
            STAR => BinaryOp::Mul,
            SLASH => BinaryOp::Div,
            MOD_KW => BinaryOp::Mod,
            POWER => BinaryOp::Pow,
            _ => return None,
        })
    }
    /// Right operand.
    pub fn rhs(&self) -> Option<Expr> {
        let op = self.op_token()?.kind();
        expr_after(&self.0, op)
    }
}

/// Unary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnaryOp {
    /// `-`.
    Neg,
    /// `+`.
    Plus,
    /// `NOT`.
    Not,
}

ast_node!(
    /// `op operand`.
    UnaryExpr: UNARY_EXPR
);

impl UnaryExpr {
    /// Operator.
    pub fn op(&self) -> Option<UnaryOp> {
        Some(match first_significant_token(&self.0)?.kind() {
            MINUS => UnaryOp::Neg,
            PLUS => UnaryOp::Plus,
            NOT_KW => UnaryOp::Not,
            _ => return None,
        })
    }
    /// Operand.
    pub fn operand(&self) -> Option<Expr> {
        child(&self.0)
    }
}

ast_node!(
    /// `p^`.
    DerefExpr: DEREF_EXPR
);

impl DerefExpr {
    /// Dereferenced expression.
    pub fn base(&self) -> Option<Expr> {
        child(&self.0)
    }
}
