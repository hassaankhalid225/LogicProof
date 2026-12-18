//! Execution-context changes of matched code units (`DESIGN_NOTES.md` DF-19).
//!
//! Which tasks and F-runtime groups execute a unit is derived from the call graph
//! (`lp-model` LM-10, LM-17, LM-18). A call change moves a unit into or out of a context, or
//! makes it called / not called. The call op itself is seeded by its own record, but its seeds
//! do not reach the callee's ops that read nothing from the call site, and the callee's
//! cross-task edges start at its own ops (lp-graph G-06). So the unit as a whole is seeded in
//! every version in which it executes (AN-06: the "executed program" changed there).

use std::collections::BTreeSet;

use lp_ir::{Sik, UnitKind};
use lp_model::ProjectModel;
use lp_model::calls::is_code;
use lp_model::tasks::ContextKind;

use crate::change::{Category, ChangeRecord, Edit, ElementRef, SeedRef, Tag};
use crate::engine::unit_name;
use crate::norm::Renames;
use crate::{ChangeSet, UnitMatch};

/// Suffix of the label of a context that executes a unit only if some unknown callee calls
/// it (the unit is in the context's `reach` but not in its `known_reach`; ADR-0057, F-4).
const THROUGH_UNKNOWN: &str = " (only through unknown code)";

/// The contexts that execute `unit`, as version-independent labels: a task by its OB (old OB
/// SIKs mapped through `renames`), a group by its SIK, `$unscheduled` by name; a context that
/// reaches the unit only through unknown code carries the suffix [`THROUGH_UNKNOWN`]. `None`
/// when the unit is not called (LM-18).
fn labels(m: &ProjectModel, unit: &Sik, renames: Option<&Renames>) -> Option<BTreeSet<String>> {
    if m.tasks.not_called.contains(unit) {
        return None;
    }
    let mut out = BTreeSet::new();
    let add = |out: &mut BTreeSet<String>, label: String, known: bool| {
        out.insert(if known {
            label
        } else {
            format!("{label}{THROUGH_UNKNOWN}")
        });
    };
    let units = m.project.devices.get(&m.device).map(|d| &d.units);
    let is_ob = |r: &Sik| {
        units
            .and_then(|u| u.get(r))
            .is_some_and(|u| u.kind == UnitKind::Ob)
    };
    for c in m.tasks.pou_contexts.get(unit).into_iter().flatten() {
        let Some(ctx) = m.tasks.contexts.get(c) else {
            out.insert(c.as_str().to_owned());
            continue;
        };
        let known = ctx.known_reach.contains(unit);
        match ctx.kind {
            // A task declared by the export (L5X `Tasks`, LM-19) is named by its task SIK,
            // not by its roots: a program moving into the task does not change the context of
            // the programs already in it (holdout2 F-5, DF-22).
            ContextKind::Task if !ctx.roots.iter().any(is_ob) => {
                add(&mut out, c.as_str().to_owned(), known);
            }
            ContextKind::Task => {
                for r in &ctx.roots {
                    let r = renames.map_or_else(|| r.clone(), |x| x.unit(r));
                    add(&mut out, format!("task of {}", r.as_str()), known);
                }
            }
            ContextKind::RuntimeGroup | ContextKind::Unscheduled => {
                add(&mut out, c.as_str().to_owned(), known);
            }
        }
    }
    Some(out)
}

/// The labels of contexts that execute the unit through known calls.
fn definite(l: Option<&BTreeSet<String>>) -> Option<BTreeSet<&String>> {
    l.map(|s| s.iter().filter(|x| !x.ends_with(THROUGH_UNKNOWN)).collect())
}

fn text(l: Option<&BTreeSet<String>>) -> String {
    match l {
        None => "not called".to_owned(),
        Some(s) if s.is_empty() => "no context".to_owned(),
        Some(s) => s.iter().cloned().collect::<Vec<_>>().join(", "),
    }
}

/// Appends one record per matched code unit whose execution contexts differ.
pub(crate) fn execution_changes(old: &ProjectModel, new: &ProjectModel, cs: &mut ChangeSet) {
    let (Some(od), Some(nd)) = (
        old.project.devices.get(&old.device),
        new.project.devices.get(&new.device),
    ) else {
        return;
    };
    let pairs: Vec<&UnitMatch> = cs.units.iter().collect();
    let mut added = Vec::new();
    for m in pairs {
        let (Some(o), Some(n)) = (&m.old, &m.new) else {
            continue;
        };
        let (Some(uo), Some(un)) = (od.units.get(o), nd.units.get(n)) else {
            continue;
        };
        if !is_code(uo.kind) || !is_code(un.kind) || uo.kind == UnitKind::Ob {
            continue;
        }
        let lo = labels(old, o, Some(&cs.renames));
        let ln = labels(new, n, None);
        if lo == ln {
            continue;
        }
        let mut r = ChangeRecord::new(
            Some(ElementRef::Unit {
                unit: o.clone(),
                name: unit_name(uo),
            }),
            Some(ElementRef::Unit {
                unit: n.clone(),
                name: unit_name(un),
            }),
        );
        r.categories.insert(Category::Attribute);
        r.edits.push(Edit {
            at: "execution".to_owned(),
            category: Category::Attribute,
            old: Some(text(lo.as_ref())),
            new: Some(text(ln.as_ref())),
        });
        if definite(lo.as_ref()) == definite(ln.as_ref()) {
            // Only contexts that may run the unit through unknown code changed (an unknown
            // call was added or removed in their reach). That call has its own record, and
            // paths through it are widened (unknown code reads and writes `Top`); seeding the
            // whole unit here gave unwidened one-hop paths, i.e. "affected" for every
            // function of an F-block (holdout3 F-4). Informational, no seeds (DF-26).
            r.semantic = false;
            r.note = Some(
                "only the tasks that may execute this unit through unknown code changed; the \
                 unknown call is its own change, and paths through it are widened"
                    .to_owned(),
            );
            added.push(r.seal());
            continue;
        }
        r.note = Some(
            "the tasks or F-runtime groups that execute this unit changed (derived from the \
             call graph); the unit is seeded in every version in which it executes"
                .to_owned(),
        );
        if lo.is_some() {
            r.seeds_old.insert(SeedRef::Unit { unit: o.clone() });
        }
        if ln.is_some() {
            r.seeds_new.insert(SeedRef::Unit { unit: n.clone() });
        }
        added.push(r.seal());
    }
    if !added.is_empty() {
        cs.records.extend(added);
        cs.records.sort_by_key(ChangeRecord::sort_key);
    }
}

/// `true` if every context that executes `unit` is a task that runs only at restart (a
/// startup OB, IR §4.5 `restart_only`, from the hints). Such code writes through restart edges
/// only (`ANALYSIS_SPEC.md` A-04).
fn restart_only_unit(m: &ProjectModel, unit: &Sik) -> bool {
    let Some(cs) = m.tasks.pou_contexts.get(unit) else {
        return false;
    };
    !cs.is_empty()
        && cs
            .iter()
            .all(|c| m.tasks.tasks.get(c).is_some_and(|t| t.restart_only))
}

fn element_unit(e: &ElementRef) -> Option<&Sik> {
    match e {
        ElementRef::Unit { unit, .. }
        | ElementRef::Member { unit, .. }
        | ElementRef::Network { unit, .. }
        | ElementRef::Op { unit, .. } => Some(unit),
        _ => None,
    }
}

/// DF-23 (holdout2 F-7): a change in code that only startup tasks execute (in every version
/// in which the element exists) takes effect at a restart only, like a start-value change
/// (A-04): tag it `restart-only`.
pub(crate) fn restart_only_changes(old: &ProjectModel, new: &ProjectModel, cs: &mut ChangeSet) {
    let mut changed = false;
    for r in &mut cs.records {
        if !r.semantic || r.tags.contains(&Tag::RestartOnly) {
            continue;
        }
        let sides = [(r.element_old.as_ref(), old), (r.element_new.as_ref(), new)];
        let mut any = false;
        let mut all = true;
        for (e, m) in sides {
            let Some(e) = e else { continue };
            any = true;
            all &= element_unit(e).is_some_and(|u| restart_only_unit(m, u));
        }
        if any && all {
            r.tags.insert(Tag::RestartOnly);
            *r = std::mem::replace(r, ChangeRecord::new(None, None)).seal();
            changed = true;
        }
    }
    if changed {
        cs.records.sort_by_key(ChangeRecord::sort_key);
    }
}
