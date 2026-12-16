//! Versioned safety rule checks (PRD F-037 / FR-041; ARCHITECTURE §5).
//!
//! A rule set (`rulesets/safety-rules.json`, schema `logicproof.rule-set/1`) has an id, a
//! version and rules with id, version, severity and a written specification
//! (`crates/lp-rules/RULES.md`). [`check`] runs the rules on one analysed version and returns a
//! [`RuleReport`]: one status per rule (`checked`, `partial`, `not-checked`) and one
//! [`Finding`] per violation, with a content-derived id, deterministic order and canonical
//! JSON.
//!
//! Rules flag; they never decide. Nothing here feeds a verdict of `lp-impact`. Facts the IR
//! does not hold (which locations an HMI or a communication partner can write) come from the
//! hints file (`external_access`, lp-safety `REGISTER_FORMAT.md`); without them a rule says
//! "not checked" and never guesses.
#![forbid(unsafe_code)]

mod check;
mod names;
mod report;
mod set;

pub use check::{
    FunctionInput, Input, MAX_NOT_CHECKED, TimerChange, check, check_version,
    functions_from_register,
};
pub use names::{matches as name_matches, tokens as name_tokens};
pub use report::{Finding, OpLoc, REPORT_SCHEMA, RuleReport, RuleResult, Status};
pub use set::{BUILTIN, RULE_IDS, RULE_SET_SCHEMA, RuleDef, RuleSet, Severity};
