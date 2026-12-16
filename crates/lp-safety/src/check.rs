//! Checks a register against a project (PRD FR-021..FR-025; `DESIGN_NOTES.md` SB-09).
//!
//! Nothing is silently accepted: unknown references, safety outputs in no confirmed function
//! (orphans, FR-023), functions without outputs or tests, references outside the safety
//! domain, drafts, and unconfirmed F-runtime groups are all listed as findings. The check
//! flags; a person decides.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use lp_canon::{Object, Sha256Digest, Value};
use lp_ir::{Diagnostic, Form, IoDirection, Location, Root, Severity, ToCanonical};

use crate::boundary::Boundary;
use crate::class::ClassRule;
use crate::criteria::{self, Criterion};
use crate::refs::{RefError, Resolver, overlaps};
use crate::register::{Register, SafetyFunction, Status};

/// The `schema` value of the check JSON.
/// (`/2`: findings may carry `rule`, class-isolation findings `CL-nn`, SB-13).
pub const CHECK_SCHEMA: &str = "logicproof.sf-check/2";

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// Safety-function id, if the finding is about one.
    pub sf: Option<String>,
    /// Code (`register.*`, `boundary.*`, `criteria.*`).
    pub code: String,
    /// Severity.
    pub severity: Severity,
    /// The reference concerned, if any.
    pub reference: Option<String>,
    /// Message.
    pub message: String,
    /// Rule id, for rule findings (`CL-nn`).
    pub rule: Option<String>,
}

/// The result of a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// The register hash (`sf.register`).
    pub register_hash: Sha256Digest,
    /// Findings, sorted.
    pub findings: Vec<Finding>,
    /// Criteria of the confirmed functions.
    pub criteria: Vec<Criterion>,
}

impl CheckReport {
    /// `true` if any finding is a warning or blocking (needs a person's decision).
    pub fn needs_review(&self) -> bool {
        self.findings
            .iter()
            .any(|f| matches!(f.severity, Severity::Warning | Severity::Blocking))
    }

    /// The canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", CHECK_SCHEMA);
        o.insert("register_hash", self.register_hash.to_hex());
        o.insert(
            "findings",
            Value::Array(
                self.findings
                    .iter()
                    .map(|f| {
                        let mut o = Object::new();
                        if let Some(s) = &f.sf {
                            o.insert("sf", s.as_str());
                        }
                        o.insert("code", f.code.as_str());
                        o.insert("severity", f.severity.as_str());
                        if let Some(r) = &f.reference {
                            o.insert("ref", r.as_str());
                        }
                        o.insert("message", f.message.as_str());
                        if let Some(r) = &f.rule {
                            o.insert("rule", r.as_str());
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
        o.insert("criteria", criteria::to_value(&self.criteria));
        Value::Object(o)
    }

    /// A human-readable listing.
    pub fn text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "register sf.register {}", self.register_hash);
        s.push_str("# findings\n");
        for f in &self.findings {
            let _ = writeln!(
                s,
                "{} {}{}{} {}",
                f.severity.as_str(),
                f.code,
                f.sf.as_ref().map_or(String::new(), |x| format!(" [{x}]")),
                f.reference
                    .as_ref()
                    .map_or(String::new(), |r| format!(" {r}")),
                f.message
            );
        }
        s.push_str("# criteria (confirmed functions only)\n");
        for c in &self.criteria {
            let locs: Vec<String> = c
                .locations
                .iter()
                .map(|l| lp_canon::to_canonical_string(&l.to_canonical(Form::Semantic)))
                .collect();
            let _ = writeln!(s, "{} {} {}", c.id, c.kind.as_str(), locs.join(" "));
        }
        s
    }
}

fn finding(
    sf: Option<&SafetyFunction>,
    code: &str,
    severity: Severity,
    reference: Option<&str>,
    message: String,
) -> Finding {
    Finding {
        sf: sf.map(|s| s.id.clone()),
        code: code.to_owned(),
        severity,
        reference: reference.map(str::to_owned),
        message,
        rule: None,
    }
}

/// `true` if the location is in the safety domain or reaches it: an F-I/O channel, a safety
/// tag, an F-DB member, or standard data written by safety code.
fn safety_output_like(b: &Boundary, loc: &Location) -> bool {
    match &loc.root {
        Root::Decl { sik } => {
            b.f_io.contains_key(sik)
                || b.safety_writes_to_standard.keys().any(|w| overlaps(w, loc))
                // SB-16: a safety-class tag written by safety code.
                || b.safety_class_writes.keys().any(|w| overlaps(w, loc))
        }
        Root::Db { sik } => {
            b.f_dbs.contains_key(sik)
                || b.safety_writes_to_standard.keys().any(|w| overlaps(w, loc))
        }
        _ => false,
    }
}

/// `true` if safety code reads the location (F-I/O read, `B`, or an F-DB member).
fn read_by_safety(b: &Boundary, loc: &Location) -> bool {
    match &loc.root {
        Root::Decl { sik } if b.f_io.get(sik).is_some_and(|f| !f.read_by.is_empty()) => true,
        Root::Db { sik } if b.f_dbs.contains_key(sik) => true,
        _ => {
            b.standard_reads
                .keys()
                .any(|k| k.frame.is_none() && overlaps(&k.location, loc))
                // SB-16: safety-class tags read by safety code (also as call actuals).
                || b.safety_class_reads.keys().any(|l| overlaps(l, loc))
        }
    }
}

/// Checks one input or output reference; returns its location when it resolves.
fn check_signal(
    sf: &SafetyFunction,
    r: &str,
    is_output: bool,
    boundary: &Boundary,
    resolver: &Resolver<'_>,
    out: &mut Vec<Finding>,
) -> Option<Location> {
    let res = match resolver.resolve_text(r) {
        Ok(res) => res,
        Err(e) => {
            let severity = if sf.status == Status::Confirmed {
                Severity::Blocking
            } else {
                Severity::Warning
            };
            if let RefError::AliasUnresolved(m) = &e {
                // CL-10, blocking: the alias cannot be rewritten to a base (SB-15).
                let rule = ClassRule::RegisterRefIsAlias;
                let mut f = finding(
                    Some(sf),
                    rule.code(),
                    severity,
                    Some(r),
                    format!("{} {m}", rule.id()),
                );
                f.rule = Some(rule.id().to_owned());
                out.push(f);
                return None;
            }
            out.push(finding(
                Some(sf),
                &format!("register.ref-{}", e.code()),
                severity,
                Some(r),
                e.message().to_owned(),
            ));
            return None;
        }
    };
    if let Some(why) = &res.unchecked {
        out.push(finding(
            Some(sf),
            "register.ref-member-unchecked",
            Severity::Info,
            Some(r),
            format!("member path not checked against a type ({why})"),
        ));
    }
    let loc = res.location;
    if let Some(chain) = &res.alias_chain {
        // CL-10, warning: the reference was rewritten to the alias's base (SB-15).
        let rule = ClassRule::RegisterRefIsAlias;
        let mut f = finding(
            Some(sf),
            rule.code(),
            rule.severity(),
            Some(r),
            format!(
                "{} {} | alias chain {}; analysed as {}",
                rule.id(),
                rule.message(),
                chain.join(" -> "),
                resolver.display_or_fmt(&loc)
            ),
        );
        f.rule = Some(rule.id().to_owned());
        out.push(f);
    }
    let f_io = match &loc.root {
        Root::Decl { sik } => boundary.f_io.get(sik),
        _ => None,
    };
    if is_output {
        if !safety_output_like(boundary, &loc) {
            out.push(finding(
                Some(sf),
                "register.output-outside-safety-domain",
                Severity::Warning,
                Some(r),
                "not an F-I/O channel, F-DB member or data written by safety code".to_owned(),
            ));
        } else if f_io.is_some_and(|f| f.direction == Some(IoDirection::In)) {
            out.push(finding(
                Some(sf),
                "register.output-is-input",
                Severity::Warning,
                Some(r),
                "listed as an output but it is an F-I/O input".to_owned(),
            ));
        }
    } else if !read_by_safety(boundary, &loc) {
        out.push(finding(
            Some(sf),
            "register.input-not-read-by-safety",
            Severity::Warning,
            Some(r),
            "no op of the safety program reads it".to_owned(),
        ));
    }
    if f_io.is_some_and(|f| !f.status.confirmed()) {
        out.push(finding(
            Some(sf),
            "register.ref-f-io-candidate",
            Severity::Info,
            Some(r),
            "F-I/O candidate (not confirmed in the hints file)".to_owned(),
        ));
    }
    Some(loc)
}

/// Checks `register` against the project behind `resolver` and its boundary.
pub fn check(register: &Register, boundary: &Boundary, resolver: &Resolver<'_>) -> CheckReport {
    let mut out: Vec<Finding> = Vec::new();
    let mut confirmed_outputs: Vec<Location> = Vec::new();
    for sf in &register.safety_functions {
        if sf.status == Status::Rejected {
            continue;
        }
        let confirmed = sf.status == Status::Confirmed;
        if !confirmed {
            out.push(finding(
                Some(sf),
                "register.not-confirmed",
                Severity::Info,
                None,
                "draft: not used as a slicing criterion until a person confirms it (FR-022)"
                    .to_owned(),
            ));
        }
        for (list, is_output) in [(&sf.inputs, false), (&sf.outputs, true)] {
            for s in list {
                if let Some(loc) =
                    check_signal(sf, &s.reference, is_output, boundary, resolver, &mut out)
                    && is_output
                    && confirmed
                {
                    confirmed_outputs.push(loc);
                }
            }
        }
        if confirmed && sf.outputs.is_empty() {
            out.push(finding(
                Some(sf),
                "register.sf-without-outputs",
                Severity::Warning,
                None,
                "confirmed safety function with no output (FR-023)".to_owned(),
            ));
        }
        if sf.tests.is_empty() {
            out.push(finding(
                Some(sf),
                "register.sf-without-tests",
                Severity::Warning,
                None,
                "no validation test linked (FR-025)".to_owned(),
            ));
        }
        if confirmed && sf.owner.is_none() {
            out.push(finding(
                Some(sf),
                "register.sf-without-owner",
                Severity::Info,
                None,
                "no owner entered".to_owned(),
            ));
        }
    }
    for (tag, f) in boundary.outputs() {
        let loc = Location::decl(tag.clone(), &[]);
        if !confirmed_outputs.iter().any(|o| overlaps(o, &loc)) {
            out.push(finding(
                None,
                "register.orphan-safety-output",
                Severity::Warning,
                Some(&resolver.display_or_fmt(&loc)),
                format!(
                    "safety output ({}, F-I/O {}) is in no confirmed safety function (FR-023)",
                    f.address.as_deref().unwrap_or("no address"),
                    f.status.as_str()
                ),
            ));
        }
    }
    for d in &boundary.diagnostics {
        if d.code == "boundary.rtg-unconfirmed" || d.code == "boundary.incomplete" {
            out.push(diag_finding(d));
        }
    }
    for f in &boundary.class_findings {
        out.push(Finding {
            sf: None,
            code: f.rule.code().to_owned(),
            severity: f.rule.severity(),
            reference: Some(f.subject(resolver)),
            message: format!("{} {} | {}", f.rule.id(), f.rule.message(), f.evidence()),
            rule: Some(f.rule.id().to_owned()),
        });
    }
    let (criteria, diags) = criteria::from_register(register, resolver);
    out.extend(diags.iter().map(diag_finding));
    out.sort();
    out.dedup();
    CheckReport {
        register_hash: register.hash(),
        findings: out,
        criteria,
    }
}

fn diag_finding(d: &Diagnostic) -> Finding {
    Finding {
        sf: None,
        code: d.code.clone(),
        severity: d.severity,
        reference: None,
        message: d.message.clone(),
        rule: None,
    }
}

/// References used by a register, normalised (for tests and tools).
pub fn references(register: &Register) -> BTreeSet<String> {
    register
        .safety_functions
        .iter()
        .flat_map(|s| s.inputs.iter().chain(&s.outputs))
        .map(|s| crate::register::normal_ref(&s.reference))
        .collect()
}
