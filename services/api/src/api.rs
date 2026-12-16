//! `/api/v1` handlers.
//!
//! Every handler authenticates from the session cookie; state-changing requests also need the
//! session's CSRF token in `X-CSRF-Token` (login is a JSON-only request, which a cross-site
//! form cannot send). Authorisation is the RBAC matrix of `lp-auth` plus the workflow rules of
//! `lp-workflow`, checked here on the server; the web app only mirrors them for display.
#![allow(
    clippy::many_single_char_names,
    reason = "handlers use s (state), c (caller), a (analysis) and d (details) consistently"
)]

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use lp_api_types::{
    API_BASE, Action, Allowed, AnalysisActions, AnalysisDetail, AnalysisInputs, AnalysisSummary,
    ApprovalInfo, AuditStatus, CSRF_HEADER, CreateAnalysis, CreateProject, DecisionRequest,
    HistoryEntry, KeyInfo, LoginRequest, Member, Person, Problem, ProjectDetail, ProjectSummary,
    Role, SESSION_COOKIE, SessionInfo, SetMemberRoles, Status, UserInfo, VerdictCounts,
};
use lp_auth::Permission;
use lp_canon::{Object, Sha256Digest, Value};
use lp_evidence::audit::EntryInput;
use lp_evidence::{ChangeRecord, Decision, DecisionKind};
use lp_workflow::{Actor, Attempt, Subject, Violation};

use crate::analysis::{self, AnalysisError};
use crate::clock::rfc3339;
use crate::paths::{self, Kind, PathError};
use crate::store::{Analysis, Approval, Project, Step};
use crate::{AppState, Inner};

/// Maximum size of a register or hints file.
const MAX_INPUT_FILE: u64 = 4 * 1024 * 1024;

type Shared = Arc<AppState>;
type ApiResult<T> = Result<T, ApiError>;

// ---------------------------------------------------------------- errors

/// An RFC 9457 problem response.
#[derive(Debug)]
pub(crate) struct ApiError {
    status: StatusCode,
    code: String,
    detail: String,
    violations: Vec<String>,
}

fn problem(status: StatusCode, code: &str, detail: impl Into<String>) -> ApiError {
    ApiError {
        status,
        code: code.to_owned(),
        detail: detail.into(),
        violations: Vec::new(),
    }
}

fn internal(detail: impl Into<String>) -> ApiError {
    problem(StatusCode::INTERNAL_SERVER_ERROR, "server.internal", detail)
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let p = Problem {
            kind: format!("https://logicproof.invalid/problems/{}", self.code),
            title: self.status.canonical_reason().unwrap_or("Error").to_owned(),
            status: self.status.as_u16(),
            code: self.code,
            detail: self.detail,
            violations: self.violations,
        };
        let mut res = (self.status, Json(p)).into_response();
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        res
    }
}

fn path_error(e: &PathError, which: &str) -> ApiError {
    problem(
        StatusCode::UNPROCESSABLE_ENTITY,
        e.code(),
        format!("{which}: {}", e.detail()),
    )
}

fn violations_error(v: &[Violation]) -> ApiError {
    let status = if v.iter().any(|x| x.is_authorisation()) {
        StatusCode::FORBIDDEN
    } else if v.contains(&Violation::Status) {
        StatusCode::CONFLICT
    } else if v.contains(&Violation::Reauthentication) {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    let first = v.first().map_or("workflow.status", |x| x.code());
    ApiError {
        status,
        code: first.to_owned(),
        detail: format!(
            "refused by the four-eyes policy and workflow rules: {}",
            v.iter().map(|x| x.code()).collect::<Vec<_>>().join(", ")
        ),
        violations: v.iter().map(|x| x.code().to_owned()).collect(),
    }
}

// ---------------------------------------------------------------- routes

pub(crate) fn router(state: Shared) -> Router {
    let b = API_BASE;
    Router::new()
        .route(
            &format!("{b}/session"),
            get(session_get).post(login).delete(logout),
        )
        .route(
            &format!("{b}/projects"),
            get(list_projects).post(create_project),
        )
        .route(&format!("{b}/projects/{{pid}}"), get(get_project))
        .route(
            &format!("{b}/projects/{{pid}}/members/{{username}}"),
            put(set_member),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses"),
            post(create_analysis),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}"),
            get(get_analysis),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/decisions"),
            post(decide),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/record"),
            get(download_record),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/result"),
            get(download_result),
        )
        .route(&format!("{b}/keys/server"), get(key_info))
        .route(&format!("{b}/keys/server.pem"), get(key_pem))
        .route(&format!("{b}/audit/status"), get(audit_status))
        .fallback(|| async {
            problem(
                StatusCode::NOT_FOUND,
                "api.not-found",
                "no such API resource",
            )
        })
        .with_state(state)
}

// ---------------------------------------------------------------- authentication

struct Caller {
    actor_id: String,
    username: String,
    admin: bool,
    token: String,
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == SESSION_COOKIE)
        .map(|(_, v)| v.to_owned())
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Authenticates the request; `mutating` requests also need the CSRF token.
fn caller(
    s: &AppState,
    inner: &mut Inner,
    headers: &HeaderMap,
    mutating: bool,
) -> ApiResult<Caller> {
    let now = s.now();
    let token = session_token(headers)
        .ok_or_else(|| problem(StatusCode::UNAUTHORIZED, "auth.required", "log in first"))?;
    let session = inner.sessions.get(&token, now).ok_or_else(|| {
        problem(
            StatusCode::UNAUTHORIZED,
            "auth.expired",
            "the session has ended; log in again",
        )
    })?;
    if mutating {
        let presented = headers
            .get(CSRF_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if presented.is_empty() || !inner.sessions.check_csrf(&token, presented) {
            return Err(problem(
                StatusCode::FORBIDDEN,
                "csrf.invalid",
                "missing or wrong X-CSRF-Token header",
            ));
        }
    }
    let user = inner
        .state
        .users
        .get(&session.actor_id)
        .ok_or_else(|| problem(StatusCode::UNAUTHORIZED, "auth.expired", "unknown user"))?;
    Ok(Caller {
        actor_id: user.actor_id.clone(),
        username: user.username.clone(),
        admin: user.admin,
        token,
    })
}

fn cookie(s: &AppState, value: &str, expire: bool) -> HeaderValue {
    let secure = if s.config.behind_tls { "; Secure" } else { "" };
    let max_age = if expire { "; Max-Age=0" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict{secure}{max_age}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("lp_session=; Max-Age=0"))
}

fn user_info(inner: &Inner, actor_id: &str) -> Option<UserInfo> {
    inner.state.users.get(actor_id).map(|u| UserInfo {
        actor_id: u.actor_id.clone(),
        username: u.username.clone(),
        display_name: u.display_name.clone(),
        admin: u.admin,
    })
}

async fn verify_password(s: &Shared, password: String, stored: String) -> bool {
    let hasher = Arc::clone(&s.hasher);
    let password = zeroize::Zeroizing::new(password);
    tokio::task::spawn_blocking(move || hasher.verify(&password, &stored))
        .await
        .unwrap_or(false)
}

async fn login(State(s): State<Shared>, Json(req): Json<LoginRequest>) -> ApiResult<Response> {
    let now = s.now();
    let found = {
        let inner = s.lock();
        if inner.lockout.locked(&req.username, now) {
            return Err(problem(
                StatusCode::TOO_MANY_REQUESTS,
                "auth.locked",
                "too many failed logins; try again in a few minutes",
            ));
        }
        inner
            .state
            .user_by_name(&req.username)
            .map(|u| (u.actor_id.clone(), u.password_hash.clone()))
    };
    let stored = found
        .as_ref()
        .map_or_else(|| s.dummy_hash.clone(), |(_, h)| h.clone());
    let ok = verify_password(&s, req.password, stored).await && found.is_some();
    let mut inner = s.lock();
    let Some((actor_id, _)) = found.filter(|_| ok) else {
        inner.lockout.failed(&req.username, now);
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "auth.invalid",
            "user name or password is wrong",
        ));
    };
    inner.lockout.succeeded(&req.username);
    let (token, session) = inner
        .sessions
        .create(&actor_id, now)
        .map_err(|e| internal(e.to_string()))?;
    let user = user_info(&inner, &actor_id).ok_or_else(|| internal("user vanished"))?;
    let body = SessionInfo {
        user,
        csrf_token: session.csrf_token,
        idle_timeout_secs: lp_auth::IDLE_TIMEOUT_SECS,
    };
    let mut res = Json(body).into_response();
    res.headers_mut()
        .insert(header::SET_COOKIE, cookie(&s, &token, false));
    Ok(res)
}

async fn session_get(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Json<SessionInfo>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let session = inner
        .sessions
        .get(&c.token, s.now())
        .ok_or_else(|| problem(StatusCode::UNAUTHORIZED, "auth.expired", "session ended"))?;
    let user = user_info(&inner, &c.actor_id).ok_or_else(|| internal("user vanished"))?;
    Ok(Json(SessionInfo {
        user,
        csrf_token: session.csrf_token,
        idle_timeout_secs: lp_auth::IDLE_TIMEOUT_SECS,
    }))
}

async fn logout(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    inner.sessions.remove(&c.token);
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut()
        .insert(header::SET_COOKIE, cookie(&s, "", true));
    Ok(res)
}

// ---------------------------------------------------------------- audit helper

fn audit(
    s: &AppState,
    inner: &mut Inner,
    actor_id: &str,
    action: &str,
    object: (&str, &str, Sha256Digest),
    details: Object,
) -> ApiResult<u64> {
    let (object_type, object_id, object_hash) = object;
    let e = inner
        .audit
        .append(EntryInput {
            ts: rfc3339(s.now()),
            actor_id: actor_id.to_owned(),
            action: action.to_owned(),
            object_type: object_type.to_owned(),
            object_id: object_id.to_owned(),
            object_hash,
            details,
        })
        .map_err(|e| internal(e.to_string()))?;
    Ok(e.seq)
}

fn save(s: &AppState, inner: &Inner) -> ApiResult<()> {
    inner.state.save(&s.config.data_dir).map_err(internal)
}

// ---------------------------------------------------------------- projects

fn text_ok(t: &str, max: usize) -> bool {
    !t.trim().is_empty() && t.chars().count() <= max && !t.chars().any(char::is_control)
}

fn project_summary(inner: &Inner, p: &Project, actor_id: &str) -> ProjectSummary {
    let analyses: Vec<&Analysis> = inner
        .state
        .analyses
        .values()
        .filter(|a| a.project_id == p.id)
        .collect();
    ProjectSummary {
        id: p.id.clone(),
        name: p.name.clone(),
        my_roles: inner.state.roles(&p.id, actor_id),
        analyses: u32::try_from(analyses.len()).unwrap_or(u32::MAX),
        in_review: u32::try_from(
            analyses
                .iter()
                .filter(|a| a.status == Status::InReview)
                .count(),
        )
        .unwrap_or(u32::MAX),
    }
}

async fn list_projects(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ProjectSummary>>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let out = inner
        .state
        .projects
        .values()
        .filter(|p| c.admin || p.members.contains_key(&c.actor_id))
        .map(|p| project_summary(&inner, p, &c.actor_id))
        .collect();
    Ok(Json(out))
}

async fn create_project(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<CreateProject>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    if !c.admin {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.admin-only",
            "only an administrator creates projects",
        ));
    }
    if !text_ok(&req.name, 120) {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "input.name",
            "name: 1 to 120 characters without control characters",
        ));
    }
    inner.state.next_project += 1;
    let id = format!("P-{:04}", inner.state.next_project);
    let p = Project {
        id: id.clone(),
        name: req.name.trim().to_owned(),
        members: std::collections::BTreeMap::new(),
    };
    inner.state.projects.insert(id, p.clone());
    save(&s, &inner)?;
    let body = project_summary(&inner, &p, &c.actor_id);
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

fn project_of<'a>(inner: &'a Inner, pid: &str) -> ApiResult<&'a Project> {
    inner.state.projects.get(pid).ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "project.not-found",
            "no such project",
        )
    })
}

/// The caller's roles on the project; 404 (not 403) for non-members so project ids do not
/// leak, except for admins.
fn member_roles(inner: &Inner, c: &Caller, pid: &str) -> ApiResult<Vec<Role>> {
    let p = project_of(inner, pid)?;
    match p.members.get(&c.actor_id) {
        Some(r) => Ok(r.clone()),
        None if c.admin => Ok(Vec::new()),
        None => Err(problem(
            StatusCode::NOT_FOUND,
            "project.not-found",
            "no such project",
        )),
    }
}

async fn get_project(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(pid): UrlPath<String>,
) -> ApiResult<Json<ProjectDetail>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let roles = member_roles(&inner, &c, &pid)?;
    let p = project_of(&inner, &pid)?;
    let read = lp_auth::permits(&roles, Permission::Read);
    let members = p
        .members
        .iter()
        .filter_map(|(id, r)| {
            inner.state.users.get(id).map(|u| Member {
                person: Person {
                    actor_id: id.clone(),
                    display_name: u.display_name.clone(),
                },
                username: u.username.clone(),
                roles: r.clone(),
            })
        })
        .collect();
    let mut analyses: Vec<AnalysisSummary> = if read {
        inner
            .state
            .analyses
            .values()
            .filter(|a| a.project_id == pid)
            .map(|a| summary(&inner, a))
            .collect()
    } else {
        Vec::new()
    };
    analyses.reverse();
    Ok(Json(ProjectDetail {
        id: p.id.clone(),
        name: p.name.clone(),
        my_roles: roles.clone(),
        members,
        analyses,
        can_create_analysis: !c.admin && lp_auth::permits(&roles, Permission::Author),
        input_root_label: s.config.input_root_label.clone(),
    }))
}

async fn set_member(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, username)): UrlPath<(String, String)>,
    Json(req): Json<SetMemberRoles>,
) -> ApiResult<StatusCode> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    if !c.admin {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.admin-only",
            "only an administrator assigns roles",
        ));
    }
    project_of(&inner, &pid)?;
    let target = inner
        .state
        .user_by_name(&username)
        .map(|u| u.actor_id.clone())
        .ok_or_else(|| problem(StatusCode::NOT_FOUND, "user.not-found", "no such user"))?;
    let mut roles = req.roles;
    roles.sort();
    roles.dedup();
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("person", target.as_str());
    d.insert(
        "roles",
        Value::Array(roles.iter().map(|r| Value::from(r.as_str())).collect()),
    );
    let hash = lp_canon::hash_value(lp_canon::HashKind::AuditEntry, &Value::Object(d.clone()));
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "role-change",
        ("project-member", &format!("{pid}/{target}"), hash),
        d,
    )?;
    if let Some(p) = inner.state.projects.get_mut(&pid) {
        if roles.is_empty() {
            p.members.remove(&target);
        } else {
            p.members.insert(target, roles);
        }
    }
    save(&s, &inner)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- analyses

fn person(inner: &Inner, actor_id: &str) -> Person {
    Person {
        actor_id: actor_id.to_owned(),
        display_name: inner.state.display_name(actor_id),
    }
}

fn summary(inner: &Inner, a: &Analysis) -> AnalysisSummary {
    AnalysisSummary {
        id: a.id.clone(),
        project_id: a.project_id.clone(),
        title: a.title.clone(),
        status: a.status,
        author: person(inner, &a.author_id),
        created_at: a.created_at.clone(),
        counts: VerdictCounts {
            affected: a.counts.0,
            not_affected: a.counts.1,
            unknown: a.counts.2,
        },
        unresolved_calls: a.unresolved_calls,
    }
}

fn allowed(v: &[Violation]) -> Allowed {
    Allowed {
        allowed: v.is_empty(),
        reason: v.first().map(|x| x.code().to_owned()),
    }
}

fn detail(
    s: &AppState,
    inner: &Inner,
    c: &Caller,
    roles: &[Role],
    a: &Analysis,
) -> ApiResult<AnalysisDetail> {
    let bytes = s.objects.get(&a.result_sha256).map_err(internal)?;
    let result: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| internal(e.to_string()))?;
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles,
    };
    let subject = Subject {
        status: a.status,
        author_id: &a.author_id,
        reviewer_ids: &a.reviewer_ids,
    };
    let av = |action| {
        allowed(&lp_workflow::availability(
            &s.policy, actor, subject, action,
        ))
    };
    Ok(AnalysisDetail {
        summary: summary(inner, a),
        inputs: AnalysisInputs {
            old_path: a.old_path.clone(),
            new_path: a.new_path.clone(),
            register_path: a.register_path.clone(),
            hints_path: a.hints_path.clone(),
            old_snapshot: a.old_snapshot.clone(),
            new_snapshot: a.new_snapshot.clone(),
            old_files: a.old_files,
            new_files: a.new_files,
            old_blocking: a.old_blocking,
            new_blocking: a.new_blocking,
        },
        result,
        result_sha256: a.result_sha256.clone(),
        record_hash: a.record_hash.clone(),
        history: a
            .history
            .iter()
            .map(|h| HistoryEntry {
                at: h.at.clone(),
                actor: person(inner, &h.actor_id),
                action: h.action.clone(),
                role: h.role,
                status: h.status,
                reason: h.reason.clone(),
                audit_seq: h.audit_seq,
            })
            .collect(),
        actions: AnalysisActions {
            submit: av(Action::Submit),
            approve: av(Action::Approve),
            reject: av(Action::Reject),
            needs_analysis: av(Action::NeedsAnalysis),
        },
        policy: s.policy.info(),
        approval: a.approval.as_ref().map(|p| ApprovalInfo {
            approver: person(inner, &p.approver_id),
            role: p.role,
            at: p.at.clone(),
            reason: p.reason.clone(),
            record_hash: p.record_hash.clone(),
            record_sha256: p.record_sha256.clone(),
            key_id: p.key_id.clone(),
            policy: p.policy.clone(),
        }),
    })
}

/// Resolved inputs of an analysis request.
struct Resolved {
    old: std::path::PathBuf,
    new: std::path::PathBuf,
    register: Vec<u8>,
    hints: Option<Vec<u8>>,
}

fn resolve_inputs(
    s: &AppState,
    old: &str,
    new: &str,
    register: &str,
    hints: Option<&str>,
) -> ApiResult<Resolved> {
    let root = &s.input_root;
    Ok(Resolved {
        old: paths::resolve(root, old, Kind::Dir).map_err(|e| path_error(&e, "old folder"))?,
        new: paths::resolve(root, new, Kind::Dir).map_err(|e| path_error(&e, "new folder"))?,
        register: paths::read_file(root, register, MAX_INPUT_FILE)
            .map_err(|e| path_error(&e, "register file"))?,
        hints: hints
            .map(|h| paths::read_file(root, h, MAX_INPUT_FILE))
            .transpose()
            .map_err(|e| path_error(&e, "hints file"))?,
    })
}

async fn run_analysis(r: Resolved) -> ApiResult<analysis::Output> {
    tokio::task::spawn_blocking(move || {
        analysis::run(&analysis::Inputs {
            old: &r.old,
            new: &r.new,
            register: &r.register,
            hints: r.hints.as_deref(),
        })
    })
    .await
    .map_err(|e| internal(e.to_string()))?
    .map_err(|e: AnalysisError| {
        let status = if matches!(e, AnalysisError::Internal(_)) {
            StatusCode::INTERNAL_SERVER_ERROR
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        problem(status, e.code(), e.detail())
    })
}

#[allow(
    clippy::too_many_lines,
    reason = "checks, analysis, logging and state in order"
)]
async fn create_analysis(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(pid): UrlPath<String>,
    Json(req): Json<CreateAnalysis>,
) -> ApiResult<Response> {
    let author = {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        let roles = member_roles(&inner, &c, &pid)?;
        if c.admin {
            return Err(problem(
                StatusCode::FORBIDDEN,
                "rbac.admin",
                "administrators do not author change analyses",
            ));
        }
        if !lp_auth::permits(&roles, Permission::Author) {
            return Err(problem(
                StatusCode::FORBIDDEN,
                "rbac.role",
                "the Author role is needed to create a change analysis",
            ));
        }
        c
    };
    if !text_ok(&req.title, 200) {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "input.title",
            "title: 1 to 200 characters without control characters",
        ));
    }
    let hints = req.hints_path.as_deref().filter(|h| !h.trim().is_empty());
    let r = resolve_inputs(&s, &req.old_path, &req.new_path, &req.register_path, hints)?;
    let out = run_analysis(r).await?;
    let result_sha256 = s.objects.put(&out.result).map_err(internal)?;
    let mut inner = s.lock();
    // The caller may have been removed from the project meanwhile.
    let roles = member_roles(&inner, &author, &pid)?;
    if !lp_auth::permits(&roles, Permission::Author) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.role",
            "the Author role is needed",
        ));
    }
    inner.state.next_analysis += 1;
    let id = format!("CA-{:04}", inner.state.next_analysis);
    let record_hash = out.binding.record_hash().to_hex();
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("record_hash", record_hash.as_str());
    d.insert("result_sha256", result_sha256.as_str());
    d.insert("old_snapshot", out.binding.old.snapshot_id.to_hex());
    d.insert("new_snapshot", out.binding.new.snapshot_id.to_hex());
    let hash: Sha256Digest = result_sha256
        .parse()
        .map_err(|_| internal("bad result hash"))?;
    let seq = audit(
        &s,
        &mut inner,
        &author.actor_id,
        "import",
        ("change-analysis", &id, hash),
        d,
    )?;
    let now = rfc3339(s.now());
    let b = &out.binding;
    let files = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let a = Analysis {
        id: id.clone(),
        project_id: pid.clone(),
        title: req.title.trim().to_owned(),
        author_id: author.actor_id.clone(),
        created_at: now.clone(),
        status: Status::Draft,
        old_path: req.old_path.clone(),
        new_path: req.new_path.clone(),
        register_path: req.register_path.clone(),
        hints_path: hints.map(str::to_owned),
        old_snapshot: b.old.snapshot_id.to_hex(),
        new_snapshot: b.new.snapshot_id.to_hex(),
        old_files: files(b.old.files.len()),
        new_files: files(b.new.files.len()),
        old_blocking: b.old.blocking,
        new_blocking: b.new.blocking,
        result_sha256,
        record_hash,
        counts: out.counts,
        unresolved_calls: out.unresolved_calls,
        reviewer_ids: Vec::new(),
        history: vec![Step {
            at: now,
            actor_id: author.actor_id.clone(),
            action: "created".to_owned(),
            role: Some(Role::Author),
            status: Status::Draft,
            reason: None,
            audit_seq: seq,
        }],
        approval: None,
    };
    inner.state.analyses.insert(id, a.clone());
    save(&s, &inner)?;
    let body = detail(&s, &inner, &author, &roles, &a)?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

fn analysis_of<'a>(inner: &'a Inner, pid: &str, aid: &str) -> ApiResult<&'a Analysis> {
    inner
        .state
        .analyses
        .get(aid)
        .filter(|a| a.project_id == pid)
        .ok_or_else(|| {
            problem(
                StatusCode::NOT_FOUND,
                "analysis.not-found",
                "no such change analysis",
            )
        })
}

fn read_roles(inner: &Inner, c: &Caller, pid: &str) -> ApiResult<Vec<Role>> {
    let roles = member_roles(inner, c, pid)?;
    if !lp_auth::permits(&roles, Permission::Read) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.role",
            "a role on the project is needed to read its analyses",
        ));
    }
    Ok(roles)
}

async fn get_analysis(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
) -> ApiResult<Json<AnalysisDetail>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let roles = read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    Ok(Json(detail(&s, &inner, &c, &roles, a)?))
}

#[allow(
    clippy::too_many_lines,
    reason = "checks, re-authentication, re-run, signing, logging in order"
)]
async fn decide(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
    Json(req): Json<DecisionRequest>,
) -> ApiResult<Json<AnalysisDetail>> {
    // 1. Who may act at all (before any password check).
    let (c, password_hash) = {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        let roles = read_roles(&inner, &c, &pid)?;
        let a = analysis_of(&inner, &pid, &aid)?;
        let v = lp_workflow::availability(
            &s.policy,
            Actor {
                actor_id: &c.actor_id,
                admin: c.admin,
                roles: &roles,
            },
            Subject {
                status: a.status,
                author_id: &a.author_id,
                reviewer_ids: &a.reviewer_ids,
            },
            req.action,
        );
        if !v.is_empty() {
            return Err(violations_error(&v));
        }
        if req.action == Action::Approve && inner.lockout.locked(&c.username, s.now()) {
            return Err(problem(
                StatusCode::TOO_MANY_REQUESTS,
                "auth.locked",
                "too many failed password checks; try again in a few minutes",
            ));
        }
        let h = inner
            .state
            .users
            .get(&c.actor_id)
            .map(|u| u.password_hash.clone())
            .unwrap_or_default();
        (c, h)
    };
    // 2. Re-authentication for approval (password in this request, ADR-0011).
    let reauthenticated = match (&req.action, &req.password) {
        (Action::Approve, Some(pw)) if !pw.is_empty() => {
            let ok = verify_password(&s, pw.clone(), password_hash).await;
            let mut inner = s.lock();
            if ok {
                inner.lockout.succeeded(&c.username);
            } else {
                inner.lockout.failed(&c.username, s.now());
            }
            ok
        }
        _ => false,
    };
    // 3. For approval: re-run the analysis; the inputs must still give the record hash the
    //    reviewer saw (FR-054). The record is built from this run.
    let rerun = if req.action == Action::Approve {
        let (old, new, reg, hints) = {
            let inner = s.lock();
            let a = analysis_of(&inner, &pid, &aid)?;
            (
                a.old_path.clone(),
                a.new_path.clone(),
                a.register_path.clone(),
                a.hints_path.clone(),
            )
        };
        let attempt = Attempt {
            reason: req.reason.as_deref(),
            reauthenticated,
            statement_confirmed: req.statement_confirmed,
        };
        // Report input errors before the (slower) re-run.
        {
            let inner = s.lock();
            let roles = inner.state.roles(&pid, &c.actor_id);
            let a = analysis_of(&inner, &pid, &aid)?;
            let v = lp_workflow::evaluate(
                &s.policy,
                Actor {
                    actor_id: &c.actor_id,
                    admin: c.admin,
                    roles: &roles,
                },
                Subject {
                    status: a.status,
                    author_id: &a.author_id,
                    reviewer_ids: &a.reviewer_ids,
                },
                req.action,
                attempt,
            );
            if !v.is_empty() {
                return Err(violations_error(&v));
            }
        }
        let r = resolve_inputs(&s, &old, &new, &reg, hints.as_deref())
            .map_err(|e| problem(StatusCode::CONFLICT, "inputs.changed", e.detail))?;
        Some(run_analysis(r).await?)
    } else {
        None
    };
    // 4. Decide under the lock (status re-checked: two approvers cannot both win).
    let mut inner = s.lock();
    let roles = inner.state.roles(&pid, &c.actor_id);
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
    };
    let attempt = Attempt {
        reason: req.reason.as_deref(),
        reauthenticated,
        statement_confirmed: req.statement_confirmed,
    };
    let v = lp_workflow::evaluate(&s.policy, actor, subject, req.action, attempt);
    if !v.is_empty() {
        return Err(violations_error(&v));
    }
    let next = lp_workflow::next_status(a.status, req.action)
        .ok_or_else(|| violations_error(&[Violation::Status]))?;
    let role = lp_workflow::acting_role(&s.policy, &roles, req.action);
    let reason = req.reason.as_deref().map(|r| r.trim().to_owned());
    let at = rfc3339(s.now());
    let mut details = Object::new();
    details.insert("project", pid.as_str());
    details.insert("action", req.action.as_str());
    details.insert("from", a.status.as_str());
    details.insert("to", next.as_str());
    if let Some(r) = role {
        details.insert("role", r.as_str());
    }
    if let Some(r) = &reason {
        details.insert("reason", r.as_str());
    }
    details.insert("policy", s.policy.label());
    let mut approval = None;
    let (audit_action, object) = if let Some(out) = rerun {
        let record_hash = out.binding.record_hash();
        if record_hash.to_hex() != a.record_hash {
            return Err(problem(
                StatusCode::CONFLICT,
                "inputs.changed",
                "the inputs no longer give the analysed result (record hash differs); create a new change analysis",
            ));
        }
        let rec = ChangeRecord {
            binding: out.binding,
            decision: Decision {
                reviewer: c.actor_id.clone(),
                decision: DecisionKind::Approved,
                reason: reason.clone().unwrap_or_default(),
                at: at.clone(),
            },
        };
        let envelope = rec.sign(&s.signer).map_err(|e| internal(e.to_string()))?;
        let record_sha256 = s.objects.put(&envelope).map_err(internal)?;
        details.insert("record_sha256", record_sha256.as_str());
        details.insert("key_id", s.key_id());
        details.insert("reauthenticated", true);
        approval = Some(Approval {
            approver_id: c.actor_id.clone(),
            role: role.unwrap_or(s.policy.approver_role),
            at: at.clone(),
            reason: reason.clone().unwrap_or_default(),
            record_hash: record_hash.to_hex(),
            record_sha256,
            key_id: s.key_id(),
            policy: s.policy.label(),
        });
        ("approval", ("change-record", aid.as_str(), record_hash))
    } else {
        let h: Sha256Digest = a
            .result_sha256
            .parse()
            .map_err(|_| internal("bad result hash"))?;
        ("decision", ("change-analysis", aid.as_str(), h))
    };
    let seq = audit(&s, &mut inner, &c.actor_id, audit_action, object, details)?;
    if let Some(x) = inner.state.analyses.get_mut(&aid) {
        x.status = next;
        if matches!(req.action, Action::Reject | Action::NeedsAnalysis)
            && !x.reviewer_ids.contains(&c.actor_id)
        {
            x.reviewer_ids.push(c.actor_id.clone());
        }
        x.history.push(Step {
            at,
            actor_id: c.actor_id.clone(),
            action: req.action.as_str().to_owned(),
            role,
            status: next,
            reason,
            audit_seq: seq,
        });
        if approval.is_some() {
            x.approval = approval;
        }
    }
    save(&s, &inner)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    Ok(Json(detail(&s, &inner, &c, &roles, a)?))
}

fn download(bytes: Vec<u8>, filename: &str) -> Response {
    let disp = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    let mut res = Body::from(bytes).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    h.insert(header::CONTENT_DISPOSITION, disp);
    res
}

async fn download_record(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    let Some(ap) = a.approval.clone() else {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "record.not-found",
            "no signed record: the analysis is not approved",
        ));
    };
    let bytes = s.objects.get(&ap.record_sha256).map_err(internal)?;
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("what", "signed change record");
    let h = lp_canon::sha256(&bytes);
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "export",
        ("change-record", &aid, h),
        d,
    )?;
    Ok(download(bytes, &format!("{aid}.record.json")))
}

async fn download_result(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    let key = a.result_sha256.clone();
    let bytes = s.objects.get(&key).map_err(internal)?;
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("what", "analysis result");
    let h = lp_canon::sha256(&bytes);
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "export",
        ("change-analysis", &aid, h),
        d,
    )?;
    Ok(download(bytes, &format!("{aid}.result.json")))
}

// ---------------------------------------------------------------- keys and audit

async fn key_info(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Json<KeyInfo>> {
    let mut inner = s.lock();
    caller(&s, &mut inner, &headers, false)?;
    Ok(Json(KeyInfo {
        key_id: s.key_id(),
        public_key_pem: s.public_key.to_pem(),
    }))
}

async fn key_pem(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Response> {
    let mut inner = s.lock();
    caller(&s, &mut inner, &headers, false)?;
    let mut res = Body::from(s.public_key.to_pem()).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-pem-file"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"logicproof-server.pub\""),
    );
    Ok(res)
}

async fn audit_status(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Json<AuditStatus>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let auditor = inner.state.projects.values().any(|p| {
        p.members
            .get(&c.actor_id)
            .is_some_and(|r| r.contains(&Role::Auditor))
    });
    if !c.admin && !auditor {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.role",
            "the Auditor role or an administrator account is needed",
        ));
    }
    Ok(Json(inner.audit.status()))
}
