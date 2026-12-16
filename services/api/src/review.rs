//! Per-finding dispositions, comments and in-app notifications (ADR-0034; PRD FR-040, FR-052,
//! FR-054, FR-056; `ANALYSIS_SPEC.md` AN-10). `DESIGN_NOTES.md` API-16.
//!
//! - `PUT …/analyses/{aid}/findings/{fid}/disposition` records or changes the disposition of
//!   one finding. Audited as `disposition`; a `product-defect` disposition adds a
//!   `product-defect` entry (FR-040); on an approved analysis the approval is invalidated, the
//!   analysis returns to in review and an `invalidation` entry states what changed (FR-054).
//! - `POST …/analyses/{aid}/findings/{fid}/comments` adds a plain-text comment (audited as
//!   `comment`); `@username` mentions of project members create in-app notifications.
//! - `GET /api/v1/notifications`, `POST /api/v1/notifications/read`.
//!
//! The findings are derived from the stored result on every request
//! ([`lp_evidence::findings_of_result`]); their ids are content hashes, so nothing about them
//! is kept in the state except the dispositions and comments keyed by id.
#![allow(
    clippy::many_single_char_names,
    reason = "handlers use s (state), c (caller), a (analysis), f (finding), d (disposition) and v (violations) consistently, as in api.rs"
)]

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use lp_api_types::{
    API_BASE, AnalysisDetail, CommentInfo, CommentRequest, DispositionInfo, DispositionKind,
    DispositionRequest, FindingInfo, FindingSource, FindingsStatus, MarkNotificationsRead,
    NotificationKind, NotificationList, Role,
};
use lp_canon::{Object, Value, sha256, to_canonical_bytes};
use lp_evidence::{DispositionEntry, Finding};
use lp_workflow::review::{
    after_disposition_change, allowed_kinds, check_comment, check_disposition, comment_role,
    disposition_availability, disposition_role, kinds_needing_justification, mentions,
    undispositioned,
};
use lp_workflow::{Actor, Policy, Subject, Violation};

use crate::api::{
    ApiResult, Shared, analysis_of, audit, caller, detail, internal, person, problem, read_roles,
    save, violations_error,
};
use crate::clock::rfc3339;
use crate::store::{
    Analysis, Comment, Disposition, Invalidation, MAX_NOTIFICATIONS, Notification, Step,
};
use crate::{AppState, Inner};

/// Comments kept per analysis (a bound on the state file; `409 comment.limit` beyond).
const MAX_COMMENTS_PER_ANALYSIS: usize = 1000;
/// Characters of a comment shown in a notification.
const EXCERPT_CHARS: usize = 200;

pub(crate) fn routes() -> Router<Shared> {
    let b = API_BASE;
    Router::new()
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/findings/{{fid}}/disposition"),
            put(put_disposition),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/findings/{{fid}}/comments"),
            post(post_comment),
        )
        .route(&format!("{b}/notifications"), get(list_notifications))
        .route(&format!("{b}/notifications/read"), post(mark_read))
}

// ---------------------------------------------------------------- findings

/// The findings of a stored result (serde form). `Err` when the result cannot be read.
pub(crate) fn findings_from_json(result: &serde_json::Value) -> Result<Vec<Finding>, String> {
    let v = lp_canon::to_value(result).map_err(|e| e.to_string())?;
    lp_evidence::findings_of_result(&v)
}

/// The findings of an analysis, read from the object store.
fn findings_of(s: &AppState, a: &Analysis) -> ApiResult<Result<Vec<Finding>, String>> {
    let bytes = s.objects.get(&a.result_sha256).map_err(internal)?;
    let result: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| internal(e.to_string()))?;
    Ok(findings_from_json(&result))
}

/// Blocking findings without a disposition: their number (1 when the findings cannot be
/// read: fail closed) and the list.
pub(crate) struct OpenFindings {
    pub(crate) count: usize,
    pub(crate) list: Vec<Finding>,
}

pub(crate) fn open_count(findings: Result<&[Finding], &String>, a: &Analysis) -> usize {
    match findings {
        Ok(fs) => undispositioned(fs, |id| a.dispositions.contains_key(id)).len(),
        Err(_) => 1,
    }
}

pub(crate) fn open_findings(s: &AppState, a: &Analysis) -> ApiResult<OpenFindings> {
    Ok(match findings_of(s, a)? {
        Ok(fs) => {
            let list: Vec<Finding> = undispositioned(&fs, |id| a.dispositions.contains_key(id))
                .into_iter()
                .cloned()
                .collect();
            OpenFindings {
                count: list.len(),
                list,
            }
        }
        Err(e) => {
            crate::log_line(&format!(
                "analysis {}: findings cannot be read from the result: {e}",
                a.id
            ));
            OpenFindings {
                count: 1,
                list: Vec::new(),
            }
        }
    })
}

/// `source kind "subject" (id)` for each finding, for problem details and logs.
pub(crate) fn describe(open: &[Finding]) -> String {
    if open.is_empty() {
        return "the findings of the result cannot be read".to_owned();
    }
    open.iter()
        .map(|f| {
            format!(
                "{} {} {:?} ({})",
                f.source.as_str(),
                f.kind,
                f.subject,
                f.id
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn wire_source(s: lp_evidence::FindingSource) -> FindingSource {
    match s {
        lp_evidence::FindingSource::Reconciliation => FindingSource::Reconciliation,
        lp_evidence::FindingSource::Verdict => FindingSource::Verdict,
        lp_evidence::FindingSource::Rule => FindingSource::Rule,
    }
}

/// The disposition list in force, sorted by finding id (what `approval/v3` binds).
pub(crate) fn entries(a: &Analysis) -> Vec<DispositionEntry> {
    a.dispositions.iter().map(|(id, d)| entry(id, d)).collect()
}

fn entry(id: &str, d: &Disposition) -> DispositionEntry {
    DispositionEntry {
        finding_id: id.to_owned(),
        source: d.source.clone(),
        finding_kind: d.finding_kind.clone(),
        disposition: d.kind.as_str().to_owned(),
        justification: d.justification.clone(),
        by: d.by.clone(),
        role: d.role.as_str().to_owned(),
        at: d.at.clone(),
    }
}

/// Refuses an approval when the approver saw other dispositions than those in force
/// (`409 dispositions.changed`). `None`: the client did not say (API clients); the signed
/// statement still lists what it binds.
pub(crate) fn check_seen_dispositions(a: &Analysis, seen: Option<&str>) -> ApiResult<()> {
    let Some(seen) = seen else { return Ok(()) };
    let now = lp_evidence::dispositions_sha256(&entries(a)).to_hex();
    if seen == now {
        Ok(())
    } else {
        Err(problem(
            StatusCode::CONFLICT,
            "dispositions.changed",
            "the dispositions changed after the page was loaded; reload and check them before approving",
        ))
    }
}

pub(crate) fn findings_status(a: &Analysis, fs: &[Finding]) -> FindingsStatus {
    let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    FindingsStatus {
        total: n(fs.len()),
        blocking: n(fs.iter().filter(|f| f.blocking).count()),
        dispositioned: n(fs
            .iter()
            .filter(|f| a.dispositions.contains_key(&f.id))
            .count()),
        open_blocking: undispositioned(fs, |id| a.dispositions.contains_key(id))
            .into_iter()
            .map(|f| f.id.clone())
            .collect(),
        dispositions_sha256: lp_evidence::dispositions_sha256(&entries(a)).to_hex(),
    }
}

pub(crate) fn finding_infos(
    _policy: &Policy,
    inner: &Inner,
    a: &Analysis,
    fs: &[Finding],
) -> Vec<FindingInfo> {
    fs.iter()
        .map(|f| FindingInfo {
            id: f.id.clone(),
            source: wire_source(f.source),
            kind: f.kind.clone(),
            subject: f.subject.clone(),
            text: f.text.clone(),
            candidates: f.candidates.clone(),
            blocking: f.blocking,
            allowed: allowed_kinds(f).to_vec(),
            justification_required: kinds_needing_justification(f),
            disposition: a.dispositions.get(&f.id).map(|d| DispositionInfo {
                kind: d.kind,
                justification: d.justification.clone(),
                by: person(inner, &d.by),
                role: Some(d.role),
                at: d.at.clone(),
                audit_seq: d.audit_seq,
            }),
            comments: a
                .comments
                .iter()
                .filter(|c| c.finding_id == f.id)
                .map(|c| CommentInfo {
                    by: person(inner, &c.by),
                    at: c.at.clone(),
                    text: c.text.clone(),
                    mentions: c.mentions.iter().map(|m| person(inner, m)).collect(),
                    audit_seq: c.audit_seq,
                })
                .collect(),
        })
        .collect()
}

fn finding_not_found() -> crate::api::ApiError {
    problem(
        StatusCode::NOT_FOUND,
        "finding.not-found",
        "the analysis has no finding with this id",
    )
}

/// The finding `fid` of the analysis, or `404 finding.not-found` (also when the result cannot
/// be read: then no finding can be addressed).
fn finding(s: &AppState, a: &Analysis, fid: &str) -> ApiResult<Finding> {
    if !lp_evidence::finding_id_ok(fid) {
        return Err(finding_not_found());
    }
    match findings_of(s, a)? {
        Ok(fs) => fs
            .into_iter()
            .find(|f| f.id == fid)
            .ok_or_else(finding_not_found),
        Err(e) => {
            crate::log_line(&format!(
                "analysis {}: findings cannot be read from the result: {e}",
                a.id
            ));
            Err(finding_not_found())
        }
    }
}

fn object_id(aid: &str, fid: &str) -> String {
    format!("{aid}/{fid}")
}

// ---------------------------------------------------------------- dispositions

#[allow(
    clippy::too_many_lines,
    reason = "checks, audit entries (disposition, product defect, invalidation) and state in order"
)]
async fn put_disposition(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid, fid)): UrlPath<(String, String, String)>,
    Json(req): Json<DispositionRequest>,
) -> ApiResult<Json<AnalysisDetail>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    let roles = read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?.clone();
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles: &roles,
    };
    let subject = Subject {
        status: a.status,
        author_id: &a.author_id,
        reviewer_ids: &a.reviewer_ids,
        undispositioned: 0,
    };
    let v = disposition_availability(&s.policy, actor, subject);
    if !v.is_empty() {
        return Err(violations_error(&v));
    }
    let f = finding(&s, &a, &fid)?;
    let v = check_disposition(&s.policy, &f, req.kind, req.justification.as_deref());
    if !v.is_empty() {
        return Err(violations_error(&v));
    }
    let role = disposition_role(&s.policy, actor, subject)
        .ok_or_else(|| violations_error(&[Violation::Role]))?;
    let justification = req
        .justification
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let previous = a.dispositions.get(&fid).cloned();
    // The same disposition again: nothing changes, nothing is logged, nothing is invalidated.
    if previous
        .as_ref()
        .is_some_and(|p| p.kind == req.kind && p.justification == justification)
    {
        return Ok(Json(detail(&s, &inner, &c, &roles, &a)?));
    }
    let at = rfc3339(s.now());
    let mut d = Disposition {
        source: f.source.as_str().to_owned(),
        finding_kind: f.kind.clone(),
        subject: f.subject.clone(),
        kind: req.kind,
        justification,
        by: c.actor_id.clone(),
        role,
        at: at.clone(),
        audit_seq: 0,
    };
    let e = entry(&fid, &d);
    let content_hash = sha256(&to_canonical_bytes(&e.to_value()));
    let mut details = Object::new();
    details.insert("project", pid.as_str());
    details.insert("analysis", aid.as_str());
    details.insert("finding", fid.as_str());
    details.insert("source", d.source.as_str());
    details.insert("finding_kind", d.finding_kind.as_str());
    details.insert("subject", d.subject.as_str());
    details.insert("disposition", d.kind.as_str());
    details.insert("justification", d.justification.as_str());
    details.insert("role", role.as_str());
    details.insert("status", a.status.as_str());
    details.insert(
        "previous",
        previous.as_ref().map_or(Value::Null, |p| {
            let mut o = Object::new();
            o.insert("disposition", p.kind.as_str());
            o.insert("justification", p.justification.as_str());
            o.insert("by", p.by.as_str());
            o.insert(
                "audit_seq",
                lp_canon::Int::try_from(p.audit_seq).map_or(Value::Null, Value::Int),
            );
            Value::Object(o)
        }),
    );
    let oid = object_id(&aid, &fid);
    d.audit_seq = audit(
        &s,
        &mut inner,
        &c.actor_id,
        "disposition",
        ("finding", &oid, content_hash),
        details,
    )?;
    // FR-040: a finding dispositioned as a LogicProof defect is logged on its own; for R1 (a
    // vendor-listed change LogicProof missed) it is a P0 defect.
    if d.kind == DispositionKind::ProductDefect
        && previous
            .as_ref()
            .is_none_or(|p| p.kind != DispositionKind::ProductDefect)
    {
        let mut x = Object::new();
        x.insert("project", pid.as_str());
        x.insert("analysis", aid.as_str());
        x.insert("finding", fid.as_str());
        x.insert("source", d.source.as_str());
        x.insert("finding_kind", d.finding_kind.as_str());
        x.insert("subject", d.subject.as_str());
        x.insert("text", f.text.as_str());
        x.insert("justification", d.justification.as_str());
        x.insert(
            "priority",
            if f.source == lp_evidence::FindingSource::Reconciliation && f.kind == "R1" {
                "P0"
            } else {
                "unrated"
            },
        );
        x.insert("tool_version", env!("CARGO_PKG_VERSION"));
        x.insert(
            "disposition_seq",
            lp_canon::Int::try_from(d.audit_seq).map_or(Value::Null, Value::Int),
        );
        audit(
            &s,
            &mut inner,
            &c.actor_id,
            "product-defect",
            ("finding", &oid, content_hash),
            x,
        )?;
    }
    // FR-054: a change after approval invalidates the approval.
    let (next, invalidates) = after_disposition_change(a.status);
    let mut invalidation = None;
    if invalidates {
        let mut x = Object::new();
        x.insert("project", pid.as_str());
        x.insert("analysis", aid.as_str());
        x.insert("change", "disposition");
        x.insert("finding", fid.as_str());
        x.insert("subject", d.subject.as_str());
        x.insert(
            "from_disposition",
            previous.as_ref().map_or("none", |p| p.kind.as_str()),
        );
        x.insert("to_disposition", d.kind.as_str());
        x.insert("from", a.status.as_str());
        x.insert("to", next.as_str());
        if let Some(p) = &a.approval {
            x.insert("approver", p.approver_id.as_str());
            if let Some(h) = &p.approval_sha256 {
                x.insert("approval_sha256", h.as_str());
            }
            if let Some(h) = &p.dispositions_sha256 {
                x.insert("approved_dispositions_sha256", h.as_str());
            }
        }
        let record_hash = a
            .record_hash
            .parse()
            .map_err(|_| internal("bad record hash"))?;
        let seq = audit(
            &s,
            &mut inner,
            &c.actor_id,
            "invalidation",
            ("change-record", &aid, record_hash),
            x,
        )?;
        if let Err(e) = s.write_checkpoint(&mut inner) {
            crate::log_line(&format!("audit checkpoint after invalidation: {e}"));
        }
        invalidation = Some(Invalidation {
            at: at.clone(),
            by: c.actor_id.clone(),
            change: "disposition".to_owned(),
            finding_id: Some(fid.clone()),
            audit_seq: seq,
        });
    }
    let reason = invalidation.as_ref().map(|_| {
        format!(
            "{} {}: {} -> {}",
            d.finding_kind,
            d.subject,
            previous.as_ref().map_or("none", |p| p.kind.as_str()),
            d.kind.as_str()
        )
    });
    if let Some(x) = inner.state.analyses.get_mut(&aid) {
        x.dispositions.insert(fid.clone(), d);
        if let Some(inv) = invalidation {
            if let Some(mut old) = x.approval.take() {
                old.invalidated = Some(inv.clone());
                x.superseded_approvals.push(old);
            }
            x.status = next;
            x.history.push(Step {
                at,
                actor_id: c.actor_id.clone(),
                action: "invalidated".to_owned(),
                role: Some(role),
                status: next,
                reason,
                audit_seq: inv.audit_seq,
            });
        }
    }
    save(&s, &mut inner)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    Ok(Json(detail(&s, &inner, &c, &roles, a)?))
}

// ---------------------------------------------------------------- comments

fn excerpt(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    let mut out: String = flat.chars().take(EXCERPT_CHARS).collect();
    if flat.chars().count() > EXCERPT_CHARS {
        out.push('…');
    }
    out
}

async fn post_comment(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid, fid)): UrlPath<(String, String, String)>,
    Json(req): Json<CommentRequest>,
) -> ApiResult<Json<AnalysisDetail>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    let roles = read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?.clone();
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles: &roles,
    };
    let v = lp_workflow::review::comment_availability(&s.policy, actor);
    if !v.is_empty() {
        return Err(violations_error(&v));
    }
    let f = finding(&s, &a, &fid)?;
    let v = check_comment(&req.text);
    if !v.is_empty() {
        return Err(violations_error(&v));
    }
    if a.comments.len() >= MAX_COMMENTS_PER_ANALYSIS {
        return Err(problem(
            StatusCode::CONFLICT,
            "comment.limit",
            format!("an analysis keeps at most {MAX_COMMENTS_PER_ANALYSIS} comments"),
        ));
    }
    let text = req.text.trim().to_owned();
    // Mentions: project members only (others are left as plain text, so a comment does not
    // reveal which user names exist), not the writer, not disabled accounts.
    let mut mentioned: Vec<String> = mentions(&text)
        .iter()
        .filter_map(|name| inner.state.user_by_name(name))
        .filter(|u| !u.disabled && u.actor_id != c.actor_id)
        .filter(|u| !inner.state.roles(&pid, &u.actor_id).is_empty())
        .map(|u| u.actor_id.clone())
        .collect();
    mentioned.sort();
    mentioned.dedup();
    let role = comment_role(&s.policy, &roles).unwrap_or(Role::Viewer);
    let mut details = Object::new();
    details.insert("project", pid.as_str());
    details.insert("analysis", aid.as_str());
    details.insert("finding", fid.as_str());
    details.insert("source", f.source.as_str());
    details.insert("finding_kind", f.kind.as_str());
    details.insert("subject", f.subject.as_str());
    details.insert("role", role.as_str());
    details.insert("text", text.as_str());
    details.insert(
        "mentions",
        Value::Array(mentioned.iter().map(|m| Value::from(m.as_str())).collect()),
    );
    let oid = object_id(&aid, &fid);
    let seq = audit(
        &s,
        &mut inner,
        &c.actor_id,
        "comment",
        ("finding", &oid, sha256(text.as_bytes())),
        details,
    )?;
    let at = rfc3339(s.now());
    for m in &mentioned {
        inner.state.next_notification += 1;
        let n = Notification {
            id: inner.state.next_notification,
            kind: "mention".to_owned(),
            at: at.clone(),
            by: c.actor_id.clone(),
            project_id: pid.clone(),
            analysis_id: aid.clone(),
            finding_id: Some(fid.clone()),
            excerpt: excerpt(&text),
            read: false,
        };
        let list = inner.state.notifications.entry(m.clone()).or_default();
        list.push(n);
        if list.len() > MAX_NOTIFICATIONS {
            let drop = list.len() - MAX_NOTIFICATIONS;
            list.drain(..drop);
        }
    }
    if let Some(x) = inner.state.analyses.get_mut(&aid) {
        x.comments.push(Comment {
            finding_id: fid,
            by: c.actor_id.clone(),
            at,
            text,
            mentions: mentioned,
            audit_seq: seq,
        });
    }
    save(&s, &mut inner)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    Ok(Json(detail(&s, &inner, &c, &roles, a)?))
}

// ---------------------------------------------------------------- notifications

fn notification_list(inner: &Inner, actor_id: &str) -> NotificationList {
    // Only notifications of projects the person can still read: a removed member does not
    // keep seeing excerpts.
    let items: Vec<lp_api_types::Notification> = inner
        .state
        .notifications
        .get(actor_id)
        .map(|v| {
            v.iter()
                .rev()
                .filter(|n| !inner.state.roles(&n.project_id, actor_id).is_empty())
                .map(|n| lp_api_types::Notification {
                    id: n.id,
                    kind: NotificationKind::Mention,
                    at: n.at.clone(),
                    by: person(inner, &n.by),
                    project_id: n.project_id.clone(),
                    analysis_id: n.analysis_id.clone(),
                    finding_id: n.finding_id.clone(),
                    excerpt: n.excerpt.clone(),
                    read: n.read,
                })
                .collect()
        })
        .unwrap_or_default();
    NotificationList {
        unread: u32::try_from(items.iter().filter(|n| !n.read).count()).unwrap_or(u32::MAX),
        items,
    }
}

async fn list_notifications(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> ApiResult<Json<NotificationList>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    Ok(Json(notification_list(&inner, &c.actor_id)))
}

async fn mark_read(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<MarkNotificationsRead>,
) -> ApiResult<Json<NotificationList>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    let mut changed = false;
    if let Some(list) = inner.state.notifications.get_mut(&c.actor_id) {
        for n in list.iter_mut() {
            if !n.read && (req.all || req.ids.contains(&n.id)) {
                n.read = true;
                changed = true;
            }
        }
    }
    if changed {
        save(&s, &mut inner)?;
    }
    Ok(Json(notification_list(&inner, &c.actor_id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_api_types::Status;

    /// `true` when a disposition change in this status returns the analysis to review.
    const fn returns_to_review(status: Status) -> bool {
        after_disposition_change(status).1
    }

    #[test]
    fn excerpts_are_flat_and_bounded() {
        assert_eq!(excerpt("a\nb"), "a b");
        let long = "x".repeat(EXCERPT_CHARS + 5);
        let e = excerpt(&long);
        assert_eq!(e.chars().count(), EXCERPT_CHARS + 1);
        assert!(e.ends_with('…'));
        assert!(returns_to_review(Status::Approved));
        assert!(!returns_to_review(Status::InReview));
    }
}
