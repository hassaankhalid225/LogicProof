//! File-level context: provenance, diagnostics and the attribution of parse errors to the
//! smallest enclosing element (`IR_SPEC.md` IR-40: statement → declaration → unit → file).

use std::collections::BTreeSet;

use lp_canon::sha256;
use lp_ir::{Diagnostic, Severity, Sik, SourceRef, VendorKey};
use lp_st::{SyntaxKind, SyntaxNode, TextRange, TextSize};

use super::{StOptions, TextOrigin};
use crate::lines::LineIndex;

/// Statement node kinds.
pub(crate) fn is_stmt_kind(kind: SyntaxKind) -> bool {
    use SyntaxKind as K;
    matches!(
        kind,
        K::ASSIGN_STMT
            | K::EXPR_STMT
            | K::IF_STMT
            | K::CASE_STMT
            | K::FOR_STMT
            | K::WHILE_STMT
            | K::REPEAT_STMT
            | K::EXIT_STMT
            | K::CONTINUE_STMT
            | K::RETURN_STMT
            | K::GOTO_STMT
            | K::LABEL_STMT
            | K::REGION_STMT
            | K::EMPTY_STMT
    )
}

/// Unit-level node kinds.
pub(crate) fn is_unit_kind(kind: SyntaxKind) -> bool {
    use SyntaxKind as K;
    matches!(
        kind,
        K::FUNCTION_DECL
            | K::FUNCTION_BLOCK_DECL
            | K::PROGRAM_DECL
            | K::ORGANIZATION_BLOCK_DECL
            | K::DATA_BLOCK_DECL
            | K::TYPE_DEF
            | K::TYPE_DECL
    )
}

/// Key of a node range in the error sets.
pub(crate) fn key(range: TextRange) -> (u32, u32) {
    (u32::from(range.start()), u32::from(range.end()))
}

/// Where parse errors were attributed.
#[derive(Debug, Default)]
pub(crate) struct ErrorMap {
    /// Statements whose own syntax is broken (lowered as opaque ops).
    pub stmts: BTreeSet<(u32, u32)>,
    /// Declarations whose syntax is broken (type becomes opaque).
    pub decls: BTreeSet<(u32, u32)>,
    /// Variable sections with errors outside any declaration.
    pub sections: BTreeSet<(u32, u32)>,
    /// Units (POU, type definition or type block) with errors outside statements, sections and
    /// declarations.
    pub units: BTreeSet<(u32, u32)>,
}

impl ErrorMap {
    /// Attributes every error diagnostic and every `ERROR` node of the tree.
    pub(crate) fn build(root: &SyntaxNode, parse: &lp_st::Parse) -> Self {
        let mut map = Self::default();
        for d in parse.diagnostics() {
            if d.severity() != lp_st::Severity::Error {
                continue;
            }
            // Limit diagnostics (e.g. invalid UTF-8) can point past an empty tree.
            let offset = d.range().start().min(root.text_range().end());
            let token = root
                .token_at_offset(offset)
                .right_biased()
                .or_else(|| root.token_at_offset(offset).left_biased())
                .or_else(|| {
                    // Past the end: attribute to the last token.
                    let end = root.text_range().end();
                    (end > TextSize::from(0))
                        .then(|| root.token_at_offset(end - TextSize::from(1)).left_biased())
                        .flatten()
                });
            if let Some(token) = token
                && let Some(parent) = token.parent()
                && !map.attribute(&parent)
            {
                // The error sits on a token that belongs to the unit itself (typically its
                // `END_…` keyword after an unclosed statement): blame the top-level statement
                // that ends just before it, not the whole unit.
                let prev =
                    std::iter::successors(token.prev_token(), lp_st::SyntaxToken::prev_token)
                        .find(|t| !t.kind().is_trivia());
                let unit = parent.ancestors().find(|n| is_unit_kind(n.kind()));
                let stmt = prev.and_then(|t| {
                    t.parent_ancestors()
                        .filter(|n| is_stmt_kind(n.kind()))
                        .last()
                        .filter(|n| n.ancestors().any(|a| Some(&a) == unit.as_ref()))
                });
                match stmt {
                    Some(stmt) => {
                        map.stmts.insert(key(stmt.text_range()));
                    }
                    None => map.attribute_unit(&parent),
                }
            }
        }
        for node in root.descendants() {
            if node.kind() == SyntaxKind::ERROR && !map.attribute(&node) {
                map.attribute_unit(&node);
            }
        }
        map
    }

    /// Attributes an error at `start` to the smallest enclosing statement, declaration or
    /// section. Returns `false` (and records nothing) if only a unit or the file encloses it.
    fn attribute(&mut self, start: &SyntaxNode) -> bool {
        for node in start.ancestors() {
            let kind = node.kind();
            if kind == SyntaxKind::ERROR
                && node.parent().is_some_and(|p| {
                    matches!(p.kind(), SyntaxKind::STMT_LIST | SyntaxKind::SOURCE_FILE)
                })
            {
                // A free-standing error node: lowered as its own opaque op / unparsed region.
                return true;
            }
            if is_stmt_kind(kind) {
                self.stmts.insert(key(node.text_range()));
                return true;
            }
            match kind {
                SyntaxKind::VAR_DECL => {
                    self.decls.insert(key(node.text_range()));
                    return true;
                }
                SyntaxKind::VAR_SECTION => {
                    self.sections.insert(key(node.text_range()));
                    return true;
                }
                SyntaxKind::STMT_LIST | SyntaxKind::SOURCE_FILE => return true,
                k if is_unit_kind(k) => return false,
                _ => {}
            }
        }
        true
    }

    /// Records an error on the enclosing unit.
    fn attribute_unit(&mut self, start: &SyntaxNode) {
        if let Some(u) = start.ancestors().find(|n| is_unit_kind(n.kind())) {
            self.units.insert(key(u.text_range()));
        }
    }
}

/// Immutable per-file context.
pub(crate) struct FileCx<'a> {
    pub text: &'a str,
    pub lines: LineIndex,
    pub origin: &'a TextOrigin,
    pub options: &'a StOptions,
    pub device: Sik,
    pub errors: ErrorMap,
}

impl FileCx<'_> {
    /// A source reference for a byte range.
    pub(crate) fn sref(
        &self,
        range: TextRange,
        unit: Option<&Sik>,
        network: Option<u32>,
    ) -> SourceRef {
        let span = self.lines.span(self.text, range);
        let mut r = SourceRef::artefact(
            self.origin.artefact_sha256,
            &self.origin.path,
            self.origin.format,
        );
        r.unit = unit.cloned();
        r.network_ordinal = network;
        r.vendor_key = VendorKey::Line(span.line);
        r.span = Some(span);
        r
    }

    /// A diagnostic at a byte range.
    pub(crate) fn diag(
        &self,
        code: &str,
        severity: Severity,
        message: impl Into<String>,
        range: TextRange,
        unit: Option<&Sik>,
    ) -> Diagnostic {
        Diagnostic {
            code: code.to_owned(),
            severity,
            message: message.into(),
            source: Some(self.sref(range, unit, None)),
        }
    }
}

/// `true` for nodes that hold presentation text only (comments, region titles).
pub(crate) fn is_presentation_node(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::PAREN_COMMENT | SyntaxKind::REGION_NAME | SyntaxKind::REGION_END_NAME
    )
}

/// Significant tokens of a node: no trivia, nothing inside comment or region-title nodes.
pub(crate) fn significant_tokens(node: &SyntaxNode) -> Vec<lp_st::SyntaxToken> {
    node.descendants_with_tokens()
        .filter_map(rowan::NodeOrToken::into_token)
        .filter(|t| {
            !t.kind().is_trivia()
                && !t
                    .parent_ancestors()
                    .take_while(|a| a != node)
                    .any(|a| is_presentation_node(a.kind()))
                && !(is_presentation_node(node.kind()))
        })
        .collect()
}

/// Normalised token text of a node: significant tokens separated by one space, keywords upper
/// case. Comments, whitespace, region titles and keyword case do not change it.
pub(crate) fn normalised_text(node: &SyntaxNode) -> String {
    let mut out = String::new();
    for t in significant_tokens(node) {
        if !out.is_empty() {
            out.push(' ');
        }
        if t.kind().is_keyword() {
            out.push_str(&t.text().to_ascii_uppercase());
        } else {
            out.push_str(t.text());
        }
    }
    out
}

/// A short stable digest of a node's normalised text (16 hex digits of SHA-256).
pub(crate) fn short_digest(node: &SyntaxNode) -> String {
    let hex = sha256(normalised_text(node).as_bytes()).to_hex();
    hex.get(..16).unwrap_or(&hex).to_owned()
}
