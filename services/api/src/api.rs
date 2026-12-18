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
    API_BASE, Action, Allowed, AnalysisActions, AnalysisDetail, AnalysisInputs, AnalysisJob,
    AnalysisSandbox, AnalysisSummary, ApprovalInfo, AuditStatus, CSRF_HEADER, ChangePassword,
    CreateAnalysis, CreateProject, CreateUser, Dashboard, DecisionRequest, FlaggedVerdict,
    HistoryEntry, JobError, JobState, KeyInfo, LoginRequest, Member, Person, Problem,
    ProjectDashboard, ProjectDetail, ProjectSummary, ResetPassword, Role, SESSION_COOKIE,
    SESSION_COOKIE_TLS, SessionInfo, SetMemberRoles, Status, StatusCounts, UpdateUser, UserInfo,
    VerdictCounts,
};
use lp_auth::Permission;
use lp_canon::{Object, Sha256Digest, Value};
use lp_evidence::audit::EntryInput;
use lp_evidence::{ChangeRecord, Decision, DecisionKind, Reviewer};
use lp_workflow::{Actor, Attempt, Subject, Violation};

use crate::analyzer::{self, AnalysisError};
use crate::clock::rfc3339;
use crate::paths::{self, PathError};
use crate::store::{AccountHistory, Analysis, Approval, Flagged, Project, Step, User};
use crate::{AppState, Inner, JobEntry, MAX_FINISHED_JOBS};

#[path = "report.rs"]
mod report;

/// Maximum size of a register or hints file.
const MAX_INPUT_FILE: u64 = 4 * 1024 * 1024;

pub(crate) type Shared = Arc<AppState>;
pub(crate) type ApiResult<T> = Result<T, ApiError>;

// ---------------------------------------------------------------- errors

/// An RFC 9457 problem response.
#[derive(Debug)]
pub(crate) struct ApiError {
    status: StatusCode,
    code: String,
    detail: String,
    violations: Vec<String>,
    /// Finding ids the refusal is about (`disposition.missing`).
    findings: Vec<String>,
}

pub(crate) fn problem(status: StatusCode, code: &str, detail: impl Into<String>) -> ApiError {
    ApiError {
        status,
        code: code.to_owned(),
        detail: detail.into(),
        violations: Vec::new(),
        findings: Vec::new(),
    }
}

/// A problem with a list of items (e.g. every missing release precondition).
pub(crate) fn problem_list(
    status: StatusCode,
    code: &str,
    detail: impl Into<String>,
    items: Vec<String>,
) -> ApiError {
    let mut e = problem(status, code, detail);
    e.violations = items;
    e
}

/// An internal error: the detail (which may name server paths) goes to the server log under
/// an error id; the client gets the id only (M8 review F-16).
pub(crate) fn internal(detail: impl Into<String>) -> ApiError {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::log_line(&format!("internal error E{id}: {}", detail.into()));
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "server.internal",
        format!("internal error E{id}; the details are in the server log"),
    )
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
            findings: self.findings,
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

pub(crate) fn violations_error(v: &[Violation]) -> ApiError {
    let status = if v.iter().any(|x| x.is_authorisation()) {
        StatusCode::FORBIDDEN
    } else if v.contains(&Violation::Status)
        || v.contains(&Violation::Dispositions)
        || v.contains(&Violation::RuleSetChanged)
    {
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
        findings: Vec::new(),
    }
}

/// [`violations_error`] that also names the blocking findings without a disposition when
/// [`Violation::Dispositions`] is among the violations.
fn workflow_error(v: &[Violation], open: &[lp_evidence::Finding]) -> ApiError {
    let mut e = violations_error(v);
    if v.contains(&Violation::Dispositions) {
        e.findings = open.iter().map(|f| f.id.clone()).collect();
        e.detail = format!(
            "{}; blocking findings without a disposition: {}",
            e.detail,
            crate::review::describe(open)
        );
    }
    e
}

// ---------------------------------------------------------------- routes

/// A router that remembers the paths it registers, so that the published OpenAPI document
/// (`services/api/openapi.json`, API-03) can be checked against the routes the server really
/// has (`tests/openapi.rs`). Used like `Router::route` / `Router::merge`.
pub(crate) struct Routes {
    router: Router<Shared>,
    paths: Vec<String>,
}

impl Routes {
    pub(crate) fn new() -> Self {
        Self {
            router: Router::new(),
            paths: Vec::new(),
        }
    }

    pub(crate) fn route(
        mut self,
        path: &str,
        method_router: axum::routing::MethodRouter<Shared>,
    ) -> Self {
        self.router = self.router.route(path, method_router);
        self.paths.push(path.to_owned());
        self
    }

    pub(crate) fn merge(mut self, other: Self) -> Self {
        self.router = self.router.merge(other.router);
        self.paths.extend(other.paths);
        self
    }
}

/// Every `/api/v1` path the router registers (path templates with `{param}`), sorted.
pub(crate) fn api_paths() -> Vec<String> {
    let mut p = api_routes().paths;
    p.sort();
    p
}

fn api_routes() -> Routes {
    let b = API_BASE;
    Routes::new()
        .route(
            &format!("{b}/session"),
            get(session_get)
                .post(login)
                .layer(axum::extract::DefaultBodyLimit::max(MAX_LOGIN_BODY))
                .delete(logout),
        )
        .route(
            &format!("{b}/projects"),
            get(list_projects).post(create_project),
        )
        .route(&format!("{b}/projects/{{pid}}"), get(get_project))
        .route(
            &format!("{b}/session/password"),
            put(change_password).layer(axum::extract::DefaultBodyLimit::max(MAX_LOGIN_BODY)),
        )
        .route(&format!("{b}/users"), get(list_users).post(create_user))
        .route(&format!("{b}/users/{{username}}"), put(update_user))
        .route(
            &format!("{b}/users/{{username}}/password"),
            put(reset_password).layer(axum::extract::DefaultBodyLimit::max(MAX_LOGIN_BODY)),
        )
        .route(&format!("{b}/dashboard"), get(dashboard))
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
        .route(&format!("{b}/projects/{{pid}}/jobs/{{jid}}"), get(get_job))
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/decisions"),
            post(decide),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/record"),
            get(download_record),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/approval"),
            get(download_approval),
        )
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/result"),
            get(download_result),
        )
        .merge(crate::review::routes())
        .merge(crate::release::routes())
        .merge(crate::sso::routes())
        .route(
            &format!("{b}/projects/{{pid}}/analyses/{{aid}}/report"),
            get(report::download_report),
        )
        .merge(crate::trace::routes())
        .route(&format!("{b}/keys/server"), get(key_info))
        .route(&format!("{b}/keys/server.pem"), get(key_pem))
        .route(&format!("{b}/audit/status"), get(audit_status))
}

pub(crate) fn router(state: Shared) -> Router {
    api_routes()
        .router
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

pub(crate) struct Caller {
    pub(crate) actor_id: String,
    pub(crate) username: String,
    pub(crate) admin: bool,
    /// How the session was authenticated (ADR-0041).
    pub(crate) method: lp_auth::AuthMethod,
    pub(crate) token: String,
}

/// The session cookie's name: `__Host-lp_session` behind TLS (F-14), else `lp_session`.
fn cookie_name(s: &AppState) -> &'static str {
    if s.config.behind_tls {
        SESSION_COOKIE_TLS
    } else {
        SESSION_COOKIE
    }
}

/// The session token; none when the request carries the cookie more than once (a planted
/// second cookie must not decide which session is used; M8 review F-14).
fn session_token(s: &AppState, headers: &HeaderMap) -> Option<String> {
    let name = cookie_name(s);
    let mut found = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .filter(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned());
    let first = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some(first).filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `503 store.unavailable` when the store could not be reached as the lock was taken
/// (PostgreSQL down, or another server process held its critical section longer than
/// `store.lock_timeout_secs`; ADR-0044). The detail never names the connection.
pub(crate) fn store_available(inner: &Inner) -> ApiResult<()> {
    match &inner.tx.unavailable {
        None => Ok(()),
        Some(_) => Err(problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "store.unavailable",
            "the database cannot be reached right now; try again in a minute",
        )),
    }
}

/// Authenticates the request; `mutating` requests also need the CSRF token.
pub(crate) fn caller(
    s: &AppState,
    inner: &mut Inner,
    headers: &HeaderMap,
    mutating: bool,
) -> ApiResult<Caller> {
    store_available(inner)?;
    let now = s.now();
    let token = session_token(s, headers)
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
        .filter(|u| !u.disabled)
        .ok_or_else(|| problem(StatusCode::UNAUTHORIZED, "auth.expired", "unknown user"))?;
    Ok(Caller {
        actor_id: user.actor_id.clone(),
        username: user.username.clone(),
        admin: user.admin,
        method: session.method,
        token,
    })
}

pub(crate) fn cookie(s: &AppState, value: &str, expire: bool) -> HeaderValue {
    let secure = if s.config.behind_tls { "; Secure" } else { "" };
    let max_age = if expire { "; Max-Age=0" } else { "" };
    let name = cookie_name(s);
    HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Strict{secure}{max_age}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("lp_session=; Max-Age=0"))
}

pub(crate) fn user_info(inner: &Inner, actor_id: &str) -> Option<UserInfo> {
    inner.state.users.get(actor_id).map(user_info_of)
}

/// Password hashes waiting for a free hashing slot at most (M8 review F-03); more are refused
/// at once with `503 server.busy`.
const MAX_HASH_WAITERS: usize = 64;

/// Longest wait for a hashing slot.
const HASH_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

fn busy() -> ApiError {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "server.busy",
        "too many password checks at once; try again in a moment",
    )
}

/// Runs a password hash or verification off the async runtime, at most
/// `AppState::hash_slots` at a time (each Argon2id call holds 19 MiB; M8 review F-03).
async fn hashing<T: Send + 'static>(
    s: &Shared,
    f: impl FnOnce() -> T + Send + 'static,
) -> ApiResult<T> {
    struct Waiting<'a>(&'a std::sync::atomic::AtomicUsize);
    impl Drop for Waiting<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let before = s
        .hash_waiting
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let waiting = Waiting(&s.hash_waiting);
    if before >= MAX_HASH_WAITERS {
        return Err(busy());
    }
    let permit = tokio::time::timeout(HASH_WAIT, Arc::clone(&s.hash_slots).acquire_owned())
        .await
        .map_err(|_| busy())?
        .map_err(|e| internal(e.to_string()))?;
    drop(waiting);
    tokio::task::spawn_blocking(move || {
        let _slot = permit;
        f()
    })
    .await
    .map_err(|e| internal(e.to_string()))
}

async fn verify_password(s: &Shared, password: String, stored: String) -> ApiResult<bool> {
    let hasher = Arc::clone(&s.hasher);
    let password = zeroize::Zeroizing::new(password);
    hashing(s, move || hasher.verify(&password, &stored)).await
}

/// A reserved password attempt (M8 review F-02): settled with the result, or given back
/// uncounted if the request ends before the password was checked (busy, client gone).
struct Reserved {
    s: Shared,
    ticket: Option<lp_auth::AttemptTicket>,
}

impl Reserved {
    fn settle(mut self, ok: bool) {
        if let Some(t) = self.ticket.take() {
            let now = self.s.now();
            self.s.lock().lockout.settle(t, ok, now);
        }
    }
}

impl Drop for Reserved {
    fn drop(&mut self) {
        if let Some(t) = self.ticket.take() {
            self.s.lock().lockout.cancel(t);
        }
    }
}

/// Checks the signed-in person's own password like a login (lockout reservation, M8 review
/// F-02) and answers the caller. `403 reauth.failed` for a wrong password, `429 auth.locked`
/// while the name is locked. Used before an identity link starts (ADR-0056 §2).
pub(crate) async fn prove_password(
    s: &Shared,
    headers: &HeaderMap,
    password: String,
) -> ApiResult<Caller> {
    let password = zeroize::Zeroizing::new(password);
    let (c, stored, ticket) = {
        let mut inner = s.lock();
        let c = caller(s, &mut inner, headers, true)?;
        let Some(t) = inner.lockout.begin(&c.username, s.now()) else {
            return Err(locked_error("password checks"));
        };
        let stored = inner
            .state
            .users
            .get(&c.actor_id)
            .map(|u| u.password_hash.clone())
            .unwrap_or_default();
        (c, stored, t)
    };
    let attempt = Reserved {
        s: Arc::clone(s),
        ticket: Some(ticket),
    };
    let stored = if stored.is_empty() {
        s.dummy_hash.clone()
    } else {
        stored
    };
    let ok = verify_password(s, password.to_string(), stored).await?;
    attempt.settle(ok);
    if !ok {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "reauth.failed",
            "the current password is wrong",
        ));
    }
    Ok(c)
}

fn locked_error(what: &str) -> ApiError {
    problem(
        StatusCode::TOO_MANY_REQUESTS,
        "auth.locked",
        format!("too many failed {what}; try again in a few minutes"),
    )
}

fn invalid_login() -> ApiError {
    problem(
        StatusCode::UNAUTHORIZED,
        "auth.invalid",
        "user name or password is wrong",
    )
}

/// Largest login request body (a user name of at most 64 bytes and a password of at most
/// 1024; M8 review F-04).
pub(crate) const MAX_LOGIN_BODY: usize = 16 * 1024;

async fn login(State(s): State<Shared>, Json(req): Json<LoginRequest>) -> ApiResult<Response> {
    let now = s.now();
    // No account has a longer name: refused before any lookup, hash or lockout entry (F-04).
    if req.username.is_empty() || req.username.len() > lp_auth::MAX_USERNAME_BYTES {
        return Err(invalid_login());
    }
    // Check and reservation in one step under the lock (F-02).
    let (ticket, found) = {
        let mut inner = s.lock();
        let Some(t) = inner.lockout.begin(&req.username, now) else {
            return Err(locked_error("logins"));
        };
        let found = inner
            .state
            .user_by_name(&req.username)
            .filter(|u| !u.disabled)
            // An account without a password (single sign-on only, ADR-0041) is checked like
            // an unknown name, against the dummy hash: same answer, same time.
            .filter(|u| !u.password_hash.is_empty())
            .map(|u| (u.actor_id.clone(), u.password_hash.clone()));
        (t, found)
    };
    let attempt = Reserved {
        s: Arc::clone(&s),
        ticket: Some(ticket),
    };
    let stored = found
        .as_ref()
        .map_or_else(|| s.dummy_hash.clone(), |(_, h)| h.clone());
    let ok = verify_password(&s, req.password, stored).await? && found.is_some();
    attempt.settle(ok);
    let mut inner = s.lock();
    let Some((actor_id, _)) = found.filter(|_| ok) else {
        return Err(invalid_login());
    };
    let (token, session) = inner
        .sessions
        .create(&actor_id, now)
        .map_err(|e| internal(e.to_string()))?;
    let user = user_info(&inner, &actor_id).ok_or_else(|| internal("user vanished"))?;
    let body = SessionInfo {
        user,
        csrf_token: session.csrf_token,
        idle_timeout_secs: lp_auth::IDLE_TIMEOUT_SECS,
        two_admin_rule: s.config.two_admin_rule,
        auth_method: session.method.as_str().to_owned(),
        clear_drafts_on_sign_out: s.config.clear_drafts_on_sign_out,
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
        two_admin_rule: s.config.two_admin_rule,
        auth_method: session.method.as_str().to_owned(),
        clear_drafts_on_sign_out: s.config.clear_drafts_on_sign_out,
    }))
}

/// `DELETE /api/v1/session`: ends the session here. A single sign-on session whose provider
/// offers RP-initiated logout gets `200` with the provider's logout URL for the browser
/// (ADR-0041); otherwise `204`.
async fn logout(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    let hint = inner
        .sessions
        .get(&c.token, s.now())
        .and_then(|x| x.id_token)
        .map(|h| h.0);
    inner.sessions.remove(&c.token);
    drop(inner);
    let idp = (c.method == lp_auth::AuthMethod::Sso)
        .then(|| s.sso.as_ref())
        .flatten()
        .and_then(|o| o.logout_url(hint.as_deref().map(String::as_str)));
    let mut res = match idp {
        Some(url) => Json(lp_api_types::LogoutInfo {
            idp_logout_url: url,
        })
        .into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    };
    res.headers_mut()
        .insert(header::SET_COOKIE, cookie(&s, "", true));
    Ok(res)
}

// ---------------------------------------------------------------- audit helper

pub(crate) fn audit(
    s: &AppState,
    inner: &mut Inner,
    actor_id: &str,
    action: &str,
    object: (&str, &str, Sha256Digest),
    details: Object,
) -> ApiResult<u64> {
    store_available(inner)?;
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
        .map_err(internal)?;
    if e.seq % crate::integrity::CHECKPOINT_EVERY == 0
        && let Err(err) = s.write_checkpoint(inner)
    {
        crate::log_line(&format!("periodic audit checkpoint: {err}"));
    }
    Ok(e.seq)
}

pub(crate) fn save(s: &AppState, inner: &mut Inner) -> ApiResult<()> {
    store_available(inner)?;
    s.persist(inner).map_err(internal)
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
    let input_folder = req
        .input_folder
        .as_deref()
        .map(|f| f.trim().trim_end_matches('/'))
        .filter(|f| !f.is_empty())
        .map(str::to_owned);
    if let Some(f) = &input_folder {
        // An existing folder beneath the root, reached without links (as analyses will be).
        paths::open_dir(&s.input_root, f).map_err(|e| path_error(&e, "input folder"))?;
    }
    let id = format!("P-{:04}", inner.state.next_project + 1);
    let p = Project {
        id: id.clone(),
        name: req.name.trim().to_owned(),
        members: std::collections::BTreeMap::new(),
        granted_by: std::collections::BTreeMap::new(),
        input_folder: input_folder.clone(),
    };
    // Logged before the state changes (API-09). The project name stays out of the chain like
    // every other free text that may name people; the hash covers the id only.
    let mut d = Object::new();
    d.insert("project", id.as_str());
    if let Some(f) = &input_folder {
        d.insert("input_folder", f.as_str());
    }
    let hash = lp_canon::hash_value(lp_canon::HashKind::AuditEntry, &Value::Object(d.clone()));
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "project-create",
        ("project", &id, hash),
        d,
    )?;
    inner.state.next_project += 1;
    inner.state.projects.insert(id, p.clone());
    save(&s, &mut inner)?;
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
        input_root_label: match &p.input_folder {
            Some(f) => format!("{} / {f}", s.config.input_root_label),
            None => s.config.input_root_label.clone(),
        },
        input_folder: p.input_folder.clone(),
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
            p.granted_by.remove(&target);
        } else {
            p.granted_by.insert(target.clone(), c.actor_id.clone());
            p.members.insert(target, roles);
        }
    }
    save(&s, &mut inner)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- users

fn admin_only(c: &Caller, what: &str) -> ApiResult<()> {
    if c.admin {
        Ok(())
    } else {
        Err(problem(
            StatusCode::FORBIDDEN,
            "rbac.admin-only",
            format!("only an administrator {what}"),
        ))
    }
}

pub(crate) fn user_info_of(u: &User) -> UserInfo {
    UserInfo {
        actor_id: u.actor_id.clone(),
        username: u.username.clone(),
        display_name: u.display_name.clone(),
        admin: u.admin,
        disabled: u.disabled,
        password_set_by_other: u
            .password_set_by
            .as_deref()
            .is_some_and(|by| by != u.actor_id),
        admin_requested_by: u.admin_requested_by.clone(),
        sso_linked: u.sso.is_some(),
        has_password: u.password_hash.starts_with("$argon2id$"),
    }
}

async fn list_users(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Vec<UserInfo>>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    admin_only(&c, "lists accounts")?;
    let mut out: Vec<UserInfo> = inner.state.users.values().map(user_info_of).collect();
    out.sort_by(|a, b| {
        a.username
            .to_ascii_lowercase()
            .cmp(&b.username.to_ascii_lowercase())
    });
    Ok(Json(out))
}

fn new_user_error(e: &crate::NewUserError) -> ApiError {
    let status = if matches!(e, crate::NewUserError::Exists) {
        StatusCode::CONFLICT
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    problem(status, e.code(), e.detail())
}

/// `POST /api/v1/users` (admin): adds a local account. The password is hashed (Argon2id) off
/// the async runtime and never stored, logged or returned; the audit entry names only the new
/// pseudonymous id and the admin flag.
async fn create_user(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<CreateUser>,
) -> ApiResult<Response> {
    let CreateUser {
        username,
        display_name,
        password,
        admin,
    } = req;
    let password = zeroize::Zeroizing::new(password);
    {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        admin_only(&c, "adds accounts")?;
        crate::check_new_user(&inner.state, &username, &display_name, &password)
            .map_err(|e| new_user_error(&e))?;
    }
    let hasher = Arc::clone(&s.hasher);
    let pw = password.clone();
    let password_hash = hashing(&s, move || hasher.hash(&pw))
        .await?
        .map_err(|e| internal(e.to_string()))?;
    drop(password);
    let actor_id = lp_auth::new_actor_id().map_err(|e| internal(e.to_string()))?;
    let mut inner = s.lock();
    // Checked again under the lock: the caller's session, and a name taken meanwhile.
    let c = caller(&s, &mut inner, &headers, true)?;
    admin_only(&c, "adds accounts")?;
    if inner.state.user_by_name(&username).is_some() {
        return Err(new_user_error(&crate::NewUserError::Exists));
    }
    let dn = display_name.trim().to_owned();
    // Under the two-admin rule a new administrator needs a second administrator's
    // confirmation (M8 re-check N-04): the account starts without the flag, with the
    // request recorded; `PUT /users/{name}` by another admin confirms it.
    let pending = admin && s.config.two_admin_rule;
    let mut d = Object::new();
    d.insert("person", actor_id.as_str());
    d.insert("admin", admin && !pending);
    if pending {
        d.insert("admin_requested", true);
    }
    let hash = lp_canon::hash_value(lp_canon::HashKind::AuditEntry, &Value::Object(d.clone()));
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "user-create",
        ("person", &actor_id, hash),
        d,
    )?;
    let user = User {
        username,
        actor_id: actor_id.clone(),
        display_name: dn,
        password_hash,
        admin: admin && !pending,
        disabled: false,
        created_by: Some(c.actor_id.clone()),
        password_set_by: Some(c.actor_id.clone()),
        admin_granted_by: if admin && !pending {
            vec![c.actor_id.clone()]
        } else {
            Vec::new()
        },
        admin_requested_by: pending.then(|| c.actor_id.clone()),
        sso: None,
    };
    let body = user_info_of(&user);
    inner.state.users.insert(actor_id, user);
    save(&s, &mut inner)?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

/// The account `username` for an admin's change; never the caller's own (M8 review F-11: an
/// admin cannot lock themselves out, so at least one active admin always remains).
fn other_account(inner: &Inner, c: &Caller, username: &str) -> ApiResult<String> {
    let u = inner
        .state
        .user_by_name(username)
        .ok_or_else(|| problem(StatusCode::NOT_FOUND, "user.not-found", "no such user"))?;
    if u.actor_id == c.actor_id {
        return Err(problem(
            StatusCode::CONFLICT,
            "user.self",
            "change your own account through another administrator",
        ));
    }
    Ok(u.actor_id.clone())
}

fn user_update_entry(
    s: &AppState,
    inner: &mut Inner,
    actor_id: &str,
    person: &str,
    d: Object,
) -> ApiResult<()> {
    let mut d = d;
    d.insert("person", person);
    let hash = lp_canon::hash_value(lp_canon::HashKind::AuditEntry, &Value::Object(d.clone()));
    audit(
        s,
        inner,
        actor_id,
        "user-update",
        ("person", person, hash),
        d,
    )?;
    Ok(())
}

/// `PUT /api/v1/users/{username}` (admin): disable or enable an account, grant or revoke the
/// admin flag (M8 review F-11). Audited as `user-update` before the change; the account's
/// sessions end.
///
/// Under the two-admin rule granting the admin flag takes two independent administrators
/// (M8 re-check N-04): the first request is recorded (`202 Accepted`, `admin_requested_by`); a
/// second, pre-existing administrator who is not controlled by the first (and does not
/// control them) confirms it with the same request. A site with one administrator adds the
/// second one offline (`lp-server user-add --admin`).
#[allow(
    clippy::too_many_lines,
    reason = "checks, audit entry and change in order"
)]
async fn update_user(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(username): UrlPath<String>,
    Json(req): Json<UpdateUser>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    admin_only(&c, "changes accounts")?;
    let target = other_account(&inner, &c, &username)?;
    if req.disabled.is_none() && req.admin.is_none() {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "input.missing",
            "nothing to change",
        ));
    }
    let two = s.config.two_admin_rule;
    let (is_admin, requested) = inner
        .state
        .users
        .get(&target)
        .map(|u| (u.admin, u.admin_requested_by.clone()))
        .unwrap_or_default();
    // The admin grant under the two-admin rule: a request, or a confirmation.
    let mut grant: Option<Vec<String>> = None;
    let mut request = false;
    if req.admin == Some(true) && !is_admin {
        if two {
            let active_admin = |id: &str| {
                inner
                    .state
                    .users
                    .get(id)
                    .is_some_and(|u| u.admin && !u.disabled)
            };
            match requested.filter(|r| r != &c.actor_id && active_admin(r)) {
                Some(r) => {
                    let mine = controllers(&inner, None, &c.actor_id, true);
                    let theirs = controllers(&inner, None, &r, true);
                    if mine.contains(&r)
                        || theirs.contains(&c.actor_id)
                        || !mine.is_disjoint(&theirs)
                        || mine.contains(&target)
                    {
                        return Err(problem(
                            StatusCode::CONFLICT,
                            "user.admin-confirm-same",
                            "the administrator who asked for this grant controls your account, or you control theirs (one set the other's password or created it): ask an administrator who is independent of both",
                        ));
                    }
                    grant = Some(vec![r, c.actor_id.clone()]);
                }
                None => request = true,
            }
        } else {
            grant = Some(vec![c.actor_id.clone()]);
        }
    }
    let mut d = Object::new();
    if let Some(x) = req.disabled {
        d.insert("disabled", x);
    }
    match (req.admin, &grant, request) {
        (Some(true), _, true) => {
            d.insert("admin", "requested");
        }
        (Some(true), Some(by), _) if by.len() == 2 => {
            d.insert("admin", true);
            d.insert("admin_requested_by", by[0].as_str());
        }
        (Some(x), _, _) => {
            d.insert("admin", x);
        }
        (None, _, _) => {}
    }
    user_update_entry(&s, &mut inner, &c.actor_id, &target, d)?;
    if let Some(u) = inner.state.users.get_mut(&target) {
        if let Some(x) = req.disabled {
            u.disabled = x;
        }
        if request {
            u.admin_requested_by = Some(c.actor_id.clone());
        } else if let Some(by) = grant {
            u.admin = true;
            u.admin_granted_by = by;
            u.admin_requested_by = None;
        } else if req.admin == Some(false) {
            u.admin = false;
            u.admin_granted_by.clear();
            u.admin_requested_by = None;
        }
    }
    inner.sessions.remove_user(&target);
    save(&s, &mut inner)?;
    let info = user_info(&inner, &target).ok_or_else(|| internal("user vanished"))?;
    let status = if request {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(info)).into_response())
}

/// `PUT /api/v1/users/{username}/password` (admin): a password reset. Audited; the account's
/// sessions end; the password counts as set by this admin (F-05) until the holder changes it.
async fn reset_password(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(username): UrlPath<String>,
    Json(req): Json<ResetPassword>,
) -> ApiResult<StatusCode> {
    let password = zeroize::Zeroizing::new(req.password);
    {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        admin_only(&c, "resets passwords")?;
        other_account(&inner, &c, &username)?;
        lp_auth::check_new_password(&username, &password).map_err(|e| {
            problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "input.password",
                e.to_string(),
            )
        })?;
    }
    let hasher = Arc::clone(&s.hasher);
    let pw = password.clone();
    let password_hash = hashing(&s, move || hasher.hash(&pw))
        .await?
        .map_err(|e| internal(e.to_string()))?;
    drop(password);
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    admin_only(&c, "resets passwords")?;
    let target = other_account(&inner, &c, &username)?;
    let mut d = Object::new();
    d.insert("password", "reset");
    user_update_entry(&s, &mut inner, &c.actor_id, &target, d)?;
    if let Some(u) = inner.state.users.get_mut(&target) {
        u.password_hash = password_hash;
        u.password_set_by = Some(c.actor_id.clone());
    }
    crate::sso::unlink_on_password(&s, &mut inner, &c.actor_id, &target, "password-reset")?;
    inner.sessions.remove_user(&target);
    save(&s, &mut inner)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/session/password`: the signed-in user changes their own password. The current
/// password is checked like a login (lockout reservation, F-02); audited; the user's other
/// sessions end.
async fn change_password(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<ChangePassword>,
) -> ApiResult<StatusCode> {
    let current = zeroize::Zeroizing::new(req.current_password);
    let new = zeroize::Zeroizing::new(req.new_password);
    let (c, stored, ticket) = {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        lp_auth::check_new_password(&c.username, &new).map_err(|e| {
            problem(
                StatusCode::UNPROCESSABLE_ENTITY,
                "input.password",
                e.to_string(),
            )
        })?;
        let Some(t) = inner.lockout.begin(&c.username, s.now()) else {
            return Err(locked_error("password checks"));
        };
        let stored = inner
            .state
            .users
            .get(&c.actor_id)
            .map(|u| u.password_hash.clone())
            .unwrap_or_default();
        (c, stored, t)
    };
    let attempt = Reserved {
        s: Arc::clone(&s),
        ticket: Some(ticket),
    };
    let ok = verify_password(&s, current.to_string(), stored).await?;
    attempt.settle(ok);
    if !ok {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "reauth.failed",
            "the current password is wrong",
        ));
    }
    let hasher = Arc::clone(&s.hasher);
    let pw = new.clone();
    let password_hash = hashing(&s, move || hasher.hash(&pw))
        .await?
        .map_err(|e| internal(e.to_string()))?;
    drop(new);
    let mut inner = s.lock();
    // The session may have ended meanwhile.
    let c2 = caller(&s, &mut inner, &headers, true)?;
    if c2.actor_id != c.actor_id {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "auth.expired",
            "session changed",
        ));
    }
    let mut d = Object::new();
    d.insert("password", "changed");
    user_update_entry(&s, &mut inner, &c.actor_id, &c.actor_id, d)?;
    if let Some(u) = inner.state.users.get_mut(&c.actor_id) {
        u.password_hash = password_hash;
        u.password_set_by = Some(c.actor_id.clone());
    }
    // A link made with a stolen session must not outlive the password change (ADR-0056 §2).
    crate::sso::unlink_on_password(&s, &mut inner, &c.actor_id, &c.actor_id, "password-change")?;
    inner.sessions.remove_user_except(&c.actor_id, &c.token);
    save(&s, &mut inner)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- independence (F-05)

/// Administrators who control the account `who` (M8 review F-05, re-check N-04): whoever set
/// its password in force (always), created it or granted its roles on project `pid` (under
/// the two-admin rule), and then, transitively, whoever set the password of (or, under the
/// rule, created) each of those administrators, up to the root administrators added by the
/// host operator. The host operator and `who` itself do not count. A puppet administrator
/// created by admin A therefore carries A in every chain it produces.
fn controllers(
    inner: &Inner,
    pid: Option<&str>,
    who: &str,
    two: bool,
) -> std::collections::BTreeSet<String> {
    let edges = |id: &str, leaf: bool| -> Vec<String> {
        let u = inner.state.users.get(id);
        let mut v: Vec<String> = u
            .and_then(|u| u.password_set_by.clone())
            .into_iter()
            .collect();
        // Binding an SSO identity to an account is setting its credential (ADR-0041).
        v.extend(u.and_then(|u| u.sso.as_ref()?.linked_by.clone()));
        if two {
            v.extend(u.and_then(|u| u.created_by.clone()));
            if leaf && let Some(p) = pid.and_then(|p| inner.state.projects.get(p)) {
                v.extend(p.granted_by.get(id).cloned());
            }
        }
        v
    };
    let mut out = std::collections::BTreeSet::new();
    let mut stack = edges(who, true);
    while let Some(y) = stack.pop() {
        if y == crate::LOCAL_OPERATOR || y == crate::SSO_ACTOR || y == who || !out.insert(y.clone())
        {
            continue;
        }
        stack.extend(edges(&y, false));
    }
    out
}

/// Who set up an account, as far as the server knows, with the controlling chain.
fn account_history(s: &AppState, inner: &Inner, pid: &str, actor_id: &str) -> AccountHistory {
    let u = inner.state.users.get(actor_id);
    AccountHistory {
        created_by: u.and_then(|u| u.created_by.clone()),
        password_set_by: u.and_then(|u| u.password_set_by.clone()),
        roles_granted_by: inner
            .state
            .projects
            .get(pid)
            .and_then(|p| p.granted_by.get(actor_id).cloned()),
        controlled_by: controllers(inner, Some(pid), actor_id, s.config.two_admin_rule)
            .into_iter()
            .collect(),
    }
}

/// `true` when one administrator controls both accounts (M8 review F-05, re-check N-04): the
/// controlling chains of [`controllers`] meet, or one person is in the other's chain. Without
/// the two-admin rule only password settings count; with it creations and role grants too.
fn same_admin(s: &AppState, inner: &Inner, pid: &str, author: &str, approver: &str) -> bool {
    let two = s.config.two_admin_rule;
    let a = controllers(inner, Some(pid), author, two);
    let p = controllers(inner, Some(pid), approver, two);
    a.contains(approver) || p.contains(author) || !a.is_disjoint(&p)
}

/// Adds [`Violation::SameAdmin`] for an approval when [`same_admin`] holds.
fn independence(
    s: &AppState,
    inner: &Inner,
    a: &Analysis,
    approver: &str,
    action: Action,
    v: &mut Vec<Violation>,
) {
    if action == Action::Approve && same_admin(s, inner, &a.project_id, &a.author_id, approver) {
        v.push(Violation::SameAdmin);
        v.sort();
        v.dedup();
    }
}

fn history_object(h: &AccountHistory) -> Object {
    let mut o = Object::new();
    let mut put = |k: &str, v: &Option<String>| {
        o.insert(k, v.as_deref().unwrap_or("unknown"));
    };
    put("created_by", &h.created_by);
    put("password_set_by", &h.password_set_by);
    put("roles_granted_by", &h.roles_granted_by);
    o.insert(
        "controlled_by",
        Value::Array(
            h.controlled_by
                .iter()
                .map(|x| Value::from(x.as_str()))
                .collect(),
        ),
    );
    o
}

fn history_info(inner: &Inner, h: &AccountHistory) -> lp_api_types::AccountHistory {
    let p = |x: &Option<String>| x.as_deref().map(|id| person(inner, id));
    lp_api_types::AccountHistory {
        created_by: p(&h.created_by),
        password_set_by: p(&h.password_set_by),
        roles_granted_by: p(&h.roles_granted_by),
        controlled_by: h.controlled_by.iter().map(|id| person(inner, id)).collect(),
    }
}

// ---------------------------------------------------------------- dashboard

/// Most recent flagged verdicts shown per project.
const RECENT_FLAGS: usize = 10;

fn may_decide(s: &AppState, c: &Caller, roles: &[Role], a: &Analysis) -> bool {
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles,
    };
    // Without reading every result: reject and send-back do not depend on dispositions, so
    // "may decide" is the same with the real count.
    let subject = Subject {
        status: a.status,
        author_id: &a.author_id,
        reviewer_ids: &a.reviewer_ids,
        undispositioned: 0,
        dispositioned_by: &[],
        rule_set_changed: false,
    };
    [Action::Approve, Action::Reject, Action::NeedsAnalysis]
        .into_iter()
        .any(|x| lp_workflow::availability(&s.policy, actor, subject, x).is_empty())
}

fn project_dashboard(s: &AppState, inner: &Inner, c: &Caller, p: &Project) -> ProjectDashboard {
    let roles = inner.state.roles(&p.id, &c.actor_id);
    let can_read = lp_auth::permits(&roles, Permission::Read);
    let analyses: Vec<&Analysis> = inner
        .state
        .analyses
        .values()
        .filter(|a| a.project_id == p.id)
        .collect();
    let mut counts = StatusCounts::default();
    for a in &analyses {
        let n = match a.status {
            Status::Draft => &mut counts.draft,
            Status::InReview => &mut counts.in_review,
            Status::Approved => &mut counts.approved,
            Status::Rejected => &mut counts.rejected,
            Status::NeedsAnalysis => &mut counts.needs_analysis,
        };
        *n = n.saturating_add(1);
    }
    let (waiting_for_me, recent_flags) = if can_read {
        let waiting = analyses
            .iter()
            .filter(|a| a.status == Status::InReview && may_decide(s, c, &roles, a))
            .map(|a| summary(inner, a))
            .collect();
        let flags = analyses
            .iter()
            .rev()
            .flat_map(|a| {
                a.flagged.iter().map(|f| FlaggedVerdict {
                    analysis: summary(inner, a),
                    function_id: f.id.clone(),
                    function_name: f.name.clone(),
                    verdict: f.verdict.clone(),
                })
            })
            .take(RECENT_FLAGS)
            .collect();
        (waiting, flags)
    } else {
        (Vec::new(), Vec::new())
    };
    ProjectDashboard {
        id: p.id.clone(),
        name: p.name.clone(),
        my_roles: roles,
        can_read,
        status_counts: counts,
        waiting_for_me,
        recent_flags,
    }
}

async fn dashboard(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Json<Dashboard>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let projects = inner
        .state
        .projects
        .values()
        .filter(|p| c.admin || p.members.contains_key(&c.actor_id))
        .map(|p| project_dashboard(&s, &inner, &c, p))
        .collect();
    Ok(Json(Dashboard { projects }))
}

// ---------------------------------------------------------------- analyses

pub(crate) fn person(inner: &Inner, actor_id: &str) -> Person {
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

#[allow(
    clippy::too_many_lines,
    reason = "one response assembled from the workflow, findings, approval and rule set"
)]
pub(crate) fn detail(
    s: &AppState,
    inner: &Inner,
    c: &Caller,
    roles: &[Role],
    a: &Analysis,
) -> ApiResult<AnalysisDetail> {
    let bytes = s.objects.get(&a.result_sha256).map_err(internal)?;
    let result: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| internal(e.to_string()))?;
    // Findings that need a disposition (ADR-0034). A result this server cannot read has
    // findings nobody can disposition: nothing can be submitted or approved (fail closed).
    let findings = crate::review::findings_from_json(&result);
    let open = crate::review::open_count(findings.as_deref(), a);
    let by = findings
        .as_deref()
        .map(|fs| crate::review::by_of(fs, a))
        .unwrap_or_default();
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles,
    };
    let subject = Subject {
        status: a.status,
        author_id: &a.author_id,
        reviewer_ids: &a.reviewer_ids,
        undispositioned: open,
        dispositioned_by: &by,
        rule_set_changed: crate::review::rule_set_changed(a),
    };
    let av = |action| {
        allowed(&lp_workflow::availability(
            &s.policy, actor, subject, action,
        ))
    };
    let (finding_infos, findings_status) = match &findings {
        Ok(fs) => (
            crate::review::finding_infos(&s.policy, inner, a, fs),
            Some(crate::review::findings_status(a, fs)),
        ),
        Err(e) => {
            crate::log_line(&format!(
                "analysis {}: findings cannot be read from the result: {e}",
                a.id
            ));
            (Vec::new(), None)
        }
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
            vendor_compare_path: a.vendor_compare_path.clone(),
            vendor_compare_typed_by: a.vendor_compare_typed_by.clone(),
            vendor_compare_typist: a
                .vendor_compare_typed_by
                .as_deref()
                .filter(|id| inner.state.users.contains_key(*id))
                .map(|id| person(inner, id)),
            vendor_compare_sha256: a.vendor_compare_sha256.clone(),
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
            approve: {
                let mut v = lp_workflow::availability(&s.policy, actor, subject, Action::Approve);
                independence(s, inner, a, &c.actor_id, Action::Approve, &mut v);
                allowed(&v)
            },
            reject: av(Action::Reject),
            needs_analysis: av(Action::NeedsAnalysis),
            disposition: allowed(&lp_workflow::review::disposition_availability(
                &s.policy, actor, subject,
            )),
            comment: allowed(&lp_workflow::review::comment_availability(&s.policy, actor)),
        },
        policy: s.policy.info(),
        approval: a.approval.as_ref().map(|p| approval_info(inner, p)),
        sandbox: a.sandbox.clone(),
        findings: finding_infos,
        findings_status,
        superseded_approvals: a
            .superseded_approvals
            .iter()
            .map(|p| approval_info(inner, p))
            .collect(),
        rule_set: crate::review::rule_set_info(a),
    })
}

/// The API form of a stored approval (current or superseded).
fn approval_info(inner: &Inner, p: &Approval) -> ApprovalInfo {
    ApprovalInfo {
        approver: person(inner, &p.approver_id),
        role: p.role,
        at: p.at.clone(),
        reason: p.reason.clone(),
        record_hash: p.record_hash.clone(),
        record_sha256: p.record_sha256.clone(),
        key_id: p.key_id.clone(),
        policy: p.policy.clone(),
        approval_sha256: p.approval_sha256.clone(),
        author_account: p.author_account.as_ref().map(|h| history_info(inner, h)),
        approver_account: p.approver_account.as_ref().map(|h| history_info(inner, h)),
        sandbox: p.sandbox.clone(),
        statement_version: p.statement_version,
        dispositions_sha256: p.dispositions_sha256.clone(),
        invalidated: p.invalidated.as_ref().map(|x| lp_api_types::Invalidation {
            at: x.at.clone(),
            by: person(inner, &x.by),
            change: x.change.clone(),
            finding_id: x.finding_id.clone(),
            audit_seq: x.audit_seq,
        }),
    }
}

/// The input paths of an analysis (relative to the input root) and who typed the vendor list.
#[derive(Debug, Clone)]
struct InputPaths {
    /// The project's input folder (F-08): the other paths are relative to it.
    folder: Option<String>,
    old: String,
    new: String,
    register: String,
    hints: Option<String>,
    vendor_compare: Option<(String, String)>,
}

impl InputPaths {
    fn of(inner: &Inner, a: &Analysis) -> Self {
        Self {
            folder: inner
                .state
                .projects
                .get(&a.project_id)
                .and_then(|p| p.input_folder.clone()),
            old: a.old_path.clone(),
            new: a.new_path.clone(),
            register: a.register_path.clone(),
            hints: a.hints_path.clone(),
            vendor_compare: a
                .vendor_compare_path
                .clone()
                .zip(a.vendor_compare_typed_by.clone()),
        }
    }
}

/// Resolved inputs of an analysis request.
struct Resolved {
    old: lp_spool::InputDir,
    new: lp_spool::InputDir,
    register: Vec<u8>,
    hints: Option<Vec<u8>>,
    vendor_compare: Option<(Vec<u8>, String)>,
}

fn resolve_inputs(s: &AppState, p: &InputPaths) -> ApiResult<Resolved> {
    let root = &s.input_root;
    // Beneath the project's input folder (F-08). The path rules apply to each path before it
    // is joined, so `..` cannot climb out of the folder.
    let under = |rel: &str| -> Result<String, PathError> {
        paths::check_relative(rel)?;
        Ok(match &p.folder {
            Some(f) => format!("{f}/{rel}"),
            None => rel.to_owned(),
        })
    };
    let dir = |rel: &str, which: &str| {
        under(rel)
            .and_then(|r| paths::open_dir(root, &r))
            .map_err(|e| path_error(&e, which))
    };
    let file = |rel: &str, which: &str| {
        under(rel)
            .and_then(|r| paths::read_file(root, &r, MAX_INPUT_FILE))
            .map_err(|e| path_error(&e, which))
    };
    Ok(Resolved {
        old: dir(&p.old, "old folder")?,
        new: dir(&p.new, "new folder")?,
        register: file(&p.register, "register file")?,
        hints: p
            .hints
            .as_deref()
            .map(|h| file(h, "hints file"))
            .transpose()?,
        vendor_compare: p
            .vendor_compare
            .as_ref()
            .map(|(v, by)| file(v, "vendor-compare list").map(|b| (b, by.clone())))
            .transpose()?,
    })
}

fn analysis_problem(e: &AnalysisError) -> ApiError {
    let status = if e.is_input() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    problem(status, e.code(), e.detail())
}

/// The graph size settings an analysis ran with (ADR-0060): the `limits` member of its
/// stored impact report, `None` for the defaults.
fn limits_of(s: &AppState, a: &Analysis) -> ApiResult<Option<lp_evidence::AnalysisLimits>> {
    let bytes = s.objects.get(&a.result_sha256).map_err(internal)?;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| internal(e.to_string()))?;
    match json.get("impact").and_then(|i| i.get("limits")) {
        None => Ok(None),
        Some(l) => {
            let v = lp_canon::to_value(l).map_err(|e| internal(e.to_string()))?;
            lp_evidence::AnalysisLimits::from_value(&v, "impact.limits")
                .map(Some)
                .map_err(|e| internal(e.to_string()))
        }
    }
}

/// `409 inputs.changed` when the server's graph size settings (`analysis` section) are not
/// the ones the analysis ran with (ADR-0060): the approval would sign another analysis.
fn settings_unchanged(s: &AppState, a: &Analysis) -> ApiResult<()> {
    let ran = limits_of(s, a)?.unwrap_or_default();
    let now = s.config.analysis.limits();
    if ran == now {
        return Ok(());
    }
    Err(problem(
        StatusCode::CONFLICT,
        "inputs.changed",
        format!(
            "the analysis settings changed after the analysis was run (analysis.max_counted_nodes \
             {} then, {} now; analysis.is_clone_budget {} then, {} now); create a new change \
             analysis",
            ran.max_counted_nodes, now.max_counted_nodes, ran.is_clone_budget, now.is_clone_budget
        ),
    ))
}

/// A new job id (random, not guessable; jobs are also checked against the project).
pub(crate) fn new_job_id() -> Result<String, AnalysisError> {
    let t = lp_auth::random_token().map_err(|e| AnalysisError::Internal(e.to_string()))?;
    Ok(format!("job-{}", t.get(..24).unwrap_or(&t)))
}

/// Changes an open job. A job that already ended is left alone: another server process may
/// have marked it failed when its lease expired (ADR-0056 §3).
fn set_job(s: &AppState, job_id: &str, f: impl FnOnce(&mut JobEntry)) {
    let mut inner = s.lock();
    if let Some(j) = inner.jobs.get_mut(job_id).filter(|j| j.is_open()) {
        f(j);
    }
}

/// How often the process that runs a job renews its lease: four times per lease (ADR-0056 §3).
fn heartbeat_every(s: &AppState) -> std::time::Duration {
    std::time::Duration::from_millis(s.config.analyzer.job_lease_secs.saturating_mul(250))
        .max(std::time::Duration::from_millis(250))
}

/// Marks the open jobs of other server processes whose lease expired as failed (ADR-0056 §3).
/// Called wherever jobs are read or counted, inside the critical section, so the change is
/// written with it (PostgreSQL: `lp_jobs`). Not audited: jobs are runtime bookkeeping, not
/// audit events (ADR-0051); the analysis itself was never imported.
fn expire_jobs(s: &AppState, inner: &mut Inner) {
    let n = crate::expire_jobs(
        &mut inner.jobs,
        &s.instance,
        s.now(),
        s.config.analyzer.job_lease_secs,
    );
    if n > 0 {
        crate::log_line(&format!(
            "{n} analysis job(s) of another server process marked failed: lease of {} s expired ({})",
            s.config.analyzer.job_lease_secs,
            crate::JOB_LEASE_EXPIRED
        ));
    }
}

/// Runs one analysis in an `lp-analyzer` process, after waiting for a free slot. A job entry
/// with this id (if any) moves to `running` when the process starts.
async fn run_analysis(
    s: &Shared,
    job_id: &str,
    r: Resolved,
    cache_project: Option<String>,
) -> Result<analyzer::Output, AnalysisError> {
    let permit = Arc::clone(&s.slots)
        .acquire_owned()
        .await
        .map_err(|e| AnalysisError::Internal(e.to_string()))?;
    set_job(s, job_id, |j| j.state = JobState::Running);
    let req = analyzer::Request {
        old: r.old,
        new: r.new,
        register: r.register,
        hints: r.hints,
        vendor_compare: r.vendor_compare,
        cache_project,
        limits: s.config.analysis.limits(),
    };
    let st = Arc::clone(s);
    let id = job_id.to_owned();
    let out = tokio::task::spawn_blocking(move || st.analyzer.run(&id, &req))
        .await
        .map_err(|e| AnalysisError::Internal(e.to_string()))?;
    drop(permit);
    out
}

fn job_view(id: &str, j: &JobEntry) -> AnalysisJob {
    AnalysisJob {
        id: id.to_owned(),
        project_id: j.project_id.clone(),
        state: j.state,
        created_at: j.created_at.clone(),
        analysis_id: j.analysis_id.clone(),
        error: j.error.clone(),
    }
}

/// Queued or running jobs per author at most (M8 review F-18).
const MAX_OPEN_JOBS_PER_AUTHOR: usize = 4;

/// Queued or running jobs on the server at most (F-18).
const MAX_OPEN_JOBS: usize = 32;

/// Refuses a new job when the author or the server has too many open jobs (`429 job.limit`):
/// each holds its captured inputs in memory and in the spool folder.
fn queue_room(inner: &Inner, author: &str) -> ApiResult<()> {
    let open = |j: &&JobEntry| j.is_open();
    let all = inner.jobs.values().filter(open).count();
    let mine = inner
        .jobs
        .values()
        .filter(open)
        .filter(|j| j.author_id == author)
        .count();
    if mine >= MAX_OPEN_JOBS_PER_AUTHOR || all >= MAX_OPEN_JOBS {
        return Err(problem(
            StatusCode::TOO_MANY_REQUESTS,
            "job.limit",
            "too many analyses are waiting; try again when one has finished",
        ));
    }
    Ok(())
}

/// Keeps at most [`MAX_FINISHED_JOBS`] finished jobs (oldest dropped first).
fn prune_jobs(inner: &mut Inner) {
    let finished = |j: &JobEntry| matches!(j.state, JobState::Done | JobState::Failed);
    let mut done: Vec<(u64, String)> = inner
        .jobs
        .iter()
        .filter(|(_, j)| finished(j))
        .map(|(id, j)| (j.created, id.clone()))
        .collect();
    if done.len() <= MAX_FINISHED_JOBS {
        return;
    }
    done.sort();
    let excess = done.len() - MAX_FINISHED_JOBS;
    for (_, id) in done.into_iter().take(excess) {
        inner.jobs.remove(&id);
    }
}

/// `GET …/projects/{pid}/jobs/{jid}`: the state of an analysis job, for the person who
/// started it while they can read the project (others get `404 job.not-found`).
async fn get_job(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, jid)): UrlPath<(String, String)>,
) -> ApiResult<Json<AnalysisJob>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    read_roles(&inner, &c, &pid)?;
    expire_jobs(&s, &mut inner);
    let j = inner
        .jobs
        .get(&jid)
        .filter(|j| j.project_id == pid && j.author_id == c.actor_id)
        .ok_or_else(|| {
            problem(
                StatusCode::NOT_FOUND,
                "job.not-found",
                "no such analysis job (jobs are not kept across a server restart)",
            )
        })?;
    Ok(Json(job_view(&jid, j)))
}

/// The sandbox of a finished job, stored with the analysis (Q-AZ-5): the analyzer's
/// self-attested report next to the server's own start-up probe. A job whose layers differ
/// from the probe's is logged; a degraded job sandbox only gets here in `best-effort` mode
/// (in `required` mode `Analyzer::check_job_sandbox` refused it).
fn job_sandbox(s: &AppState, report: &lp_spool::output::SandboxReport) -> AnalysisSandbox {
    let job = analyzer::sandbox_state(report);
    let matches_probe = job.platform == s.sandbox_probe.platform
        && job.enforced == s.sandbox_probe.enforced
        && job.layers == s.sandbox_probe.layers;
    if !matches_probe {
        crate::log_line(&format!(
            "analysis sandbox differs from the start-up probe: job {}",
            report.one_line()
        ));
    }
    AnalysisSandbox {
        job,
        server_probe: s.sandbox_probe.clone(),
        server_probe_at: s.sandbox_probe_at.clone(),
        matches_probe,
        self_attested: true,
    }
}

fn sandbox_state_object(st: &lp_api_types::SandboxState) -> Object {
    let mut o = Object::new();
    o.insert("platform", st.platform.as_str());
    o.insert("mode", st.mode.as_str());
    o.insert("enforced", st.enforced);
    o.insert(
        "layers",
        Value::Array(
            st.layers
                .iter()
                .map(|l| Value::from(format!("{}={}", l.name, l.state)))
                .collect(),
        ),
    );
    if let Some(k) = &st.kernel {
        o.insert("kernel", k.as_str());
    }
    if let Some(a) = st.landlock_abi {
        o.insert("landlock_abi", a);
    }
    o
}

/// The sandbox as an audit-entry detail (Q-AZ-5): hash-chained and covered by the signed
/// checkpoints, outside the change record (which stays byte-identical to the CLI's).
fn sandbox_object(sb: &AnalysisSandbox) -> Object {
    let mut o = Object::new();
    o.insert("job", Value::Object(sandbox_state_object(&sb.job)));
    o.insert(
        "server_probe",
        Value::Object(sandbox_state_object(&sb.server_probe)),
    );
    o.insert("server_probe_at", sb.server_probe_at.as_str());
    o.insert("matches_probe", sb.matches_probe);
    o.insert("attested_by", "lp-analyzer (self-attested)");
    o
}

/// Stores a finished analysis: audit entry `import`, then the state (as before jobs).
fn store_analysis(
    s: &AppState,
    inner: &mut Inner,
    author_id: &str,
    pid: &str,
    title: &str,
    paths: InputPaths,
    out: &analyzer::Output,
) -> ApiResult<String> {
    let result_sha256 = s.objects.put(&out.result).map_err(internal)?;
    inner.state.next_analysis += 1;
    let id = format!("CA-{:04}", inner.state.next_analysis);
    let record_hash = out.binding.record_hash().to_hex();
    let mut d = Object::new();
    d.insert("project", pid);
    d.insert("record_hash", record_hash.as_str());
    d.insert("result_sha256", result_sha256.as_str());
    d.insert("old_snapshot", out.binding.old.snapshot_id.to_hex());
    d.insert("new_snapshot", out.binding.new.snapshot_id.to_hex());
    if let Some(v) = &out.binding.vendor_compare {
        d.insert("vendor_compare_sha256", v.sha256.to_hex());
    }
    if let Some(r) = &out.binding.rules {
        d.insert("rule_set", crate::review::rules_import_object(r));
    }
    // ADR-0060: graph size settings other than the defaults are audited with the analysis.
    if let Some(l) = &out.binding.limits {
        d.insert("limits", l.to_value());
    }
    let sandbox = job_sandbox(s, &out.sandbox);
    d.insert("sandbox", Value::Object(sandbox_object(&sandbox)));
    let hash: Sha256Digest = result_sha256
        .parse()
        .map_err(|_| internal("bad result hash"))?;
    let seq = audit(
        s,
        inner,
        author_id,
        "import",
        ("change-analysis", &id, hash),
        d,
    )?;
    let now = rfc3339(s.now());
    let b = &out.binding;
    let files = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let a = Analysis {
        id: id.clone(),
        project_id: pid.to_owned(),
        title: title.trim().to_owned(),
        author_id: author_id.to_owned(),
        created_at: now.clone(),
        status: Status::Draft,
        old_path: paths.old,
        new_path: paths.new,
        register_path: paths.register,
        hints_path: paths.hints,
        vendor_compare_path: paths.vendor_compare.as_ref().map(|(p, _)| p.clone()),
        vendor_compare_typed_by: paths.vendor_compare.map(|(_, by)| by),
        vendor_compare_sha256: b.vendor_compare.as_ref().map(|v| v.sha256.to_hex()),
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
            actor_id: author_id.to_owned(),
            action: "created".to_owned(),
            role: Some(Role::Author),
            status: Status::Draft,
            reason: None,
            audit_seq: seq,
        }],
        approval: None,
        flagged: out
            .flagged
            .iter()
            .map(|f| Flagged {
                id: f.id.clone(),
                name: f.name.clone(),
                verdict: f.verdict.clone(),
            })
            .collect(),
        sandbox: Some(sandbox),
        dispositions: std::collections::BTreeMap::new(),
        comments: Vec::new(),
        superseded_approvals: Vec::new(),
        rule_set: b.rules.as_ref().map(crate::store::RuleSetRef::of),
    };
    inner.state.analyses.insert(id.clone(), a);
    save(s, inner)?;
    Ok(id)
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
        expire_jobs(&s, &mut inner);
        queue_room(&inner, &c.actor_id)?;
        c
    };
    if !text_ok(&req.title, 200) {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "input.title",
            "title: 1 to 200 characters without control characters",
        ));
    }
    let blank = |x: &Option<String>| x.clone().filter(|h| !h.trim().is_empty());
    let hints = blank(&req.hints_path);
    // The person who typed a vendor-compare list is the authenticated author (ADR-0027
    // condition 3): the server binds the author's pseudonymous id and refuses a stated name,
    // which only the CLI accepts ("stated, not authenticated").
    if blank(&req.vendor_compare_typed_by).is_some() {
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "input.vendor-compare-typed-by",
            "the server records the signed-in author as the person who typed the vendor-compare list; do not send vendor_compare_typed_by",
        ));
    }
    let vendor_compare = blank(&req.vendor_compare_path).map(|p| (p, author.actor_id.clone()));
    let folder = {
        let inner = s.lock();
        project_of(&inner, &pid)?.input_folder.clone()
    };
    let paths_in = InputPaths {
        folder,
        old: req.old_path.clone(),
        new: req.new_path.clone(),
        register: req.register_path.clone(),
        hints,
        vendor_compare,
    };
    let r = resolve_inputs(&s, &paths_in)?;
    let job_id = new_job_id().map_err(|e| analysis_problem(&e))?;
    let view = {
        let mut inner = s.lock();
        expire_jobs(&s, &mut inner);
        queue_room(&inner, &author.actor_id)?;
        prune_jobs(&mut inner);
        let now = s.now();
        let j = JobEntry {
            owner: s.instance.clone(),
            project_id: pid.clone(),
            author_id: author.actor_id.clone(),
            created_at: rfc3339(now),
            created: now,
            state: JobState::Queued,
            analysis_id: None,
            error: None,
            heartbeat: now,
        };
        let v = job_view(&job_id, &j);
        inner.jobs.insert(job_id.clone(), j);
        v
    };
    let st = Arc::clone(&s);
    let id = job_id.clone();
    tokio::spawn(async move {
        // The job's lease is renewed while it waits for a slot and while it runs (ADR-0056
        // §3); the renewal stops with this task, or with the process.
        let work = run_analysis(&st, &id, r, Some(pid.clone()));
        tokio::pin!(work);
        let mut beat = tokio::time::interval(heartbeat_every(&st));
        beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let ran = loop {
            tokio::select! {
                out = &mut work => break out,
                _ = beat.tick() => {
                    let now = st.now();
                    set_job(&st, &id, |j| j.heartbeat = j.heartbeat.max(now));
                }
            }
        };
        let outcome = match ran {
            Ok(out) => {
                let mut inner = st.lock();
                // Another server process may have given the job up (lease expired while this
                // process was stalled): its result is not imported, so no analysis appears
                // behind a job that reads "failed".
                if !inner.jobs.get(&id).is_some_and(JobEntry::is_open) {
                    crate::log_line(&format!(
                        "analysis job {id} finished after another server process had marked it failed ({}); result not imported",
                        crate::JOB_LEASE_EXPIRED
                    ));
                    return;
                }
                // The author may have lost the role while the job ran.
                let still_author = lp_auth::permits(
                    &inner.state.roles(&pid, &author.actor_id),
                    Permission::Author,
                );
                if still_author {
                    store_analysis(
                        &st,
                        &mut inner,
                        &author.actor_id,
                        &pid,
                        &req.title,
                        paths_in,
                        &out,
                    )
                    .map_err(|e| JobError {
                        code: e.code,
                        detail: e.detail,
                    })
                } else {
                    Err(JobError {
                        code: "rbac.role".to_owned(),
                        detail: "the Author role was removed while the analysis ran".to_owned(),
                    })
                }
            }
            Err(e) => Err(JobError {
                code: e.code().to_owned(),
                detail: e.detail(),
            }),
        };
        set_job(&st, &id, |j| match outcome {
            Ok(aid) => {
                j.state = JobState::Done;
                j.analysis_id = Some(aid);
            }
            Err(err) => {
                j.state = JobState::Failed;
                j.error = Some(err);
            }
        });
    });
    let location = HeaderValue::from_str(&format!(
        "{API_BASE}/projects/{}/jobs/{job_id}",
        view.project_id
    ))
    .map_err(|e| internal(e.to_string()))?;
    let mut res = (StatusCode::ACCEPTED, Json(view)).into_response();
    res.headers_mut().insert(header::LOCATION, location);
    Ok(res)
}

pub(crate) fn analysis_of<'a>(inner: &'a Inner, pid: &str, aid: &str) -> ApiResult<&'a Analysis> {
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

pub(crate) fn read_roles(inner: &Inner, c: &Caller, pid: &str) -> ApiResult<Vec<Role>> {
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
    let (c, password_hash, ticket, sso_reauth) = {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        let roles = read_roles(&inner, &c, &pid)?;
        let a = analysis_of(&inner, &pid, &aid)?;
        let open = crate::review::open_findings(&s, a)?;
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
                undispositioned: open.count,
                dispositioned_by: &open.by,
                rule_set_changed: crate::review::rule_set_changed(a),
            },
            req.action,
        );
        let mut v = v;
        independence(&s, &inner, a, &c.actor_id, req.action, &mut v);
        if !v.is_empty() {
            return Err(workflow_error(&v, &open.list));
        }
        let sso = c.method == lp_auth::AuthMethod::Sso;
        // A single sign-on session re-authenticated at the identity provider (prompt=login,
        // auth_time checked at the callback); that sign-in serves this one attempt and must
        // be at most 5 minutes old (ADR-0011, ADR-0041).
        let sso_reauth = req.action == Action::Approve
            && sso
            && inner
                .sessions
                .take_reauth(&c.token, s.now(), lp_oidc::REAUTH_MAX_AGE_SECS);
        // The re-authentication attempt is reserved with the check (F-02), as for logins.
        let ticket = if req.action == Action::Approve && !sso {
            match inner.lockout.begin(&c.username, s.now()) {
                Some(t) => Some(t),
                None => return Err(locked_error("password checks")),
            }
        } else {
            None
        };
        let h = inner
            .state
            .users
            .get(&c.actor_id)
            .map(|u| u.password_hash.clone())
            .unwrap_or_default();
        (c, h, ticket, sso_reauth)
    };
    let attempt = Reserved {
        s: Arc::clone(&s),
        ticket,
    };
    // 2. Re-authentication for approval (password in this request, ADR-0011).
    //    A single sign-on session: the identity-provider sign-in taken above; a password is
    //    not accepted instead.
    let reauthenticated = match (&req.action, &req.password) {
        _ if c.method == lp_auth::AuthMethod::Sso => {
            drop(attempt);
            sso_reauth
        }
        (Action::Approve, Some(pw)) if !pw.is_empty() => {
            let ok = verify_password(&s, pw.clone(), password_hash).await?;
            attempt.settle(ok);
            ok
        }
        _ => {
            drop(attempt);
            false
        }
    };
    // 3. For approval: re-run the analysis; the inputs must still give the record hash the
    //    reviewer saw (FR-054). The record is built from this run.
    let rerun = if req.action == Action::Approve {
        let inputs = {
            let inner = s.lock();
            InputPaths::of(&inner, analysis_of(&inner, &pid, &aid)?)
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
            let open = crate::review::open_findings(&s, a)?;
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
                    undispositioned: open.count,
                    dispositioned_by: &open.by,
                    rule_set_changed: crate::review::rule_set_changed(a),
                },
                req.action,
                attempt,
            );
            if !v.is_empty() {
                return Err(workflow_error(&v, &open.list));
            }
            crate::review::check_seen_dispositions(a, req.dispositions_sha256.as_deref())?;
            // ADR-0060: the re-run uses the server's current graph size settings; if they
            // changed since the analysis ran, say so before the (slower) re-run (the record
            // hash would differ anyway).
            settings_unchanged(&s, a)?;
        }
        let r = resolve_inputs(&s, &inputs)
            .map_err(|e| problem(StatusCode::CONFLICT, "inputs.changed", e.detail))?;
        let rerun_id = new_job_id().map_err(|e| analysis_problem(&e))?;
        Some(
            // Never from the result cache: the approval re-computes (FR-054, ADR-0042).
            run_analysis(&s, &rerun_id, r, None)
                .await
                .map_err(|e| analysis_problem(&e))?,
        )
    } else {
        None
    };
    // 4. Decide under the lock (status re-checked: two approvers cannot both win).
    let mut inner = s.lock();
    let roles = inner.state.roles(&pid, &c.actor_id);
    let a = analysis_of(&inner, &pid, &aid)?.clone();
    let open = crate::review::open_findings(&s, &a)?;
    let actor = Actor {
        actor_id: &c.actor_id,
        admin: c.admin,
        roles: &roles,
    };
    let subject = Subject {
        status: a.status,
        author_id: &a.author_id,
        reviewer_ids: &a.reviewer_ids,
        undispositioned: open.count,
        dispositioned_by: &open.by,
        rule_set_changed: crate::review::rule_set_changed(&a),
    };
    let attempt = Attempt {
        reason: req.reason.as_deref(),
        reauthenticated,
        statement_confirmed: req.statement_confirmed,
    };
    let mut v = lp_workflow::evaluate(&s.policy, actor, subject, req.action, attempt);
    independence(&s, &inner, &a, &c.actor_id, req.action, &mut v);
    if !v.is_empty() {
        return Err(workflow_error(&v, &open.list));
    }
    // The dispositions the approver saw are the ones signed (re-checked under the lock: a
    // disposition may have changed during the re-run).
    if req.action == Action::Approve {
        crate::review::check_seen_dispositions(&a, req.dispositions_sha256.as_deref())?;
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
    if req.action == Action::Approve {
        // Q-34-2: the policy's per-disposition four-eyes setting, and the rule set signed.
        details.insert(
            "approver_may_disposition",
            s.policy.approver_may_disposition,
        );
        details.insert(
            "rule_set",
            crate::review::rule_set_object(a.rule_set.as_ref()),
        );
    }
    // What the dispositions were at this step (submit and approve need all of them).
    let entries = crate::review::entries(&a);
    if matches!(req.action, Action::Submit | Action::Approve) {
        details.insert(
            "dispositions_sha256",
            lp_evidence::dispositions_sha256(&entries).to_hex(),
        );
        details.insert(
            "dispositions",
            u32::try_from(entries.len()).unwrap_or(u32::MAX),
        );
    }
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
        let approver_role = role.unwrap_or(s.policy.approver_role);
        // approval/v3 (ADR-0009, FR-053; EV-18, EV-20, EV-23): the server attests the authenticated
        // approver (pseudonymous id and role only: no name in the signed file, D-02/L-31),
        // policy, reason and time, bound to the record file and record hash.
        let statement = lp_evidence::Approval {
            record_sha256: lp_canon::sha256(&envelope),
            record_hash,
            reviewer: Reviewer {
                id: c.actor_id.clone(),
                display_name: None,
                role: approver_role.as_str().to_owned(),
            },
            reauthentication: reauth_method(&c).to_owned(),
            policy_id: s.policy.id.clone(),
            policy_version: u64::from(s.policy.version),
            reason: reason.clone().unwrap_or_default(),
            at: at.clone(),
            // The audit-log head now (F-07): the approval's own entry follows it.
            audit_anchor: Some(lp_evidence::AuditAnchor {
                seq: inner.audit.head().seq,
                entry_hash: inner.audit.head().entry_hash,
            }),
            // approval/v3 (ADR-0034): the disposition of every finding as the approver saw it.
            dispositions: Some(entries.clone()),
        }
        .sign(&s.signer)
        .map_err(|e| internal(e.to_string()))?;
        let record_sha256 = s.objects.put(&envelope).map_err(internal)?;
        let approval_sha256 = s.objects.put(&statement).map_err(internal)?;
        details.insert("record_sha256", record_sha256.as_str());
        details.insert("approval_sha256", approval_sha256.as_str());
        details.insert("key_id", s.key_id());
        details.insert("reauthenticated", true);
        details.insert("reauthentication", reauth_method(&c));
        // Who set up both accounts (F-05): visible in the hash-chained, checkpointed log.
        let author_account = account_history(&s, &inner, &pid, &a.author_id);
        let approver_account = account_history(&s, &inner, &pid, &c.actor_id);
        let mut accounts = Object::new();
        accounts.insert("author", Value::Object(history_object(&author_account)));
        accounts.insert("approver", Value::Object(history_object(&approver_account)));
        accounts.insert(
            "rule",
            if s.config.two_admin_rule {
                "two-admins"
            } else {
                "password"
            },
        );
        details.insert("accounts", Value::Object(accounts));
        let sandbox = job_sandbox(&s, &out.sandbox);
        details.insert("sandbox", Value::Object(sandbox_object(&sandbox)));
        approval = Some(Approval {
            approver_id: c.actor_id.clone(),
            role: approver_role,
            at: at.clone(),
            reason: reason.clone().unwrap_or_default(),
            record_hash: record_hash.to_hex(),
            record_sha256,
            key_id: s.key_id(),
            policy: s.policy.label(),
            approval_sha256: Some(approval_sha256),
            author_account: Some(author_account),
            approver_account: Some(approver_account),
            sandbox: Some(sandbox),
            statement_version: Some(3),
            dispositions_sha256: Some(lp_evidence::dispositions_sha256(&entries).to_hex()),
            invalidated: None,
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
    if audit_action == "approval"
        && let Err(e) = s.write_checkpoint(&mut inner)
    {
        crate::log_line(&format!("audit checkpoint after approval: {e}"));
    }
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
    save(&s, &mut inner)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    Ok(Json(detail(&s, &inner, &c, &roles, a)?))
}

/// The re-authentication method written into the approval statement: `password` for a local
/// session, `oidc` for a single sign-on session (ADR-0041).
fn reauth_method(c: &Caller) -> &'static str {
    match c.method {
        lp_auth::AuthMethod::Password => "password",
        lp_auth::AuthMethod::Sso => "oidc",
    }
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
    // The seal names the log head (M8 re-check N-05): re-seal the unchanged state.
    save(&s, &mut inner)?;
    Ok(download(bytes, &format!("{aid}.record.json")))
}

async fn download_approval(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?;
    let Some(key) = a.approval.as_ref().and_then(|p| p.approval_sha256.clone()) else {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "approval.not-found",
            "no approval statement: the analysis is not approved, or it was approved before the server issued approval statements",
        ));
    };
    let bytes = s.objects.get(&key).map_err(internal)?;
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("what", "signed approval statement");
    let h = lp_canon::sha256(&bytes);
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "export",
        ("approval", &aid, h),
        d,
    )?;
    // The seal names the log head (M8 re-check N-05): re-seal the unchanged state.
    save(&s, &mut inner)?;
    Ok(download(bytes, &format!("{aid}.approval.json")))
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
    // The seal names the log head (M8 re-check N-05): re-seal the unchanged state.
    save(&s, &mut inner)?;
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
