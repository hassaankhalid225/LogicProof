//! Single sign-on routes (ADR-0041, ADR-0011 option A, FR-081): `OpenID` Connect
//! authorization-code flow with PKCE through `lp-oidc`.
//!
//! - `GET /api/v1/sso`: whether SSO is configured and the provider's name (public).
//! - `GET /api/v1/sso/login?purpose=login|link|reauth`: a top-level navigation; answers `303` to
//!   the provider and sets the short-lived `lp_sso` cookie (`HttpOnly`, `SameSite=Lax` so that
//!   the provider's redirect back carries it) that binds the flow to this browser.
//! - `GET /api/v1/sso/callback`: the provider's redirect back. Checks the flow (single use,
//!   same browser), redeems the code, verifies the ID token, then signs in, links or records a
//!   fresh re-authentication, and answers `303` to the web app (`/?sso=…` or
//!   `/?sso_error=…`).
//! - `GET /api/v1/session/reauth`: whether the session holds a fresh provider sign-in.
//! - Admin: `GET /api/v1/sso/requests`, `POST /api/v1/sso/requests/{id}/account`,
//!   `DELETE /api/v1/sso/requests/{id}`, `DELETE /api/v1/users/{username}/sso`.
//!
//! Identity is `(iss, sub)`, never an e-mail address or a name. Roles stay in LogicProof:
//! nothing in the token grants a role. The audit trail records sign-ins, links, requests and
//! refusals with the issuer and the SHA-256 of the subject; never a token, code or secret.

use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use lp_api_types::{
    API_BASE, CreateSsoAccount, LinkProof, LinkedIdentities, LinkedIdentity, ReauthStatus, SsoInfo,
    SsoRequestInfo,
};
use lp_auth::{AuthMethod, Hidden};
use lp_canon::{Object, Value};
use lp_oidc::{Identity, OidcClient, OidcError, Provisioning, Purpose};
use serde::Deserialize;

use crate::api::{ApiResult, Shared, audit, caller, cookie, internal, problem, save};
use crate::clock::rfc3339;
use crate::store::{MAX_SSO_REQUESTS, SsoLink, SsoRequest, User};
use crate::{Inner, SSO_ACTOR};

/// The callback route; `sso.redirect_uri` must end in it.
pub(crate) const CALLBACK_PATH: &str = "/api/v1/sso/callback";

/// How long a password proof for a link stays valid (ADR-0056 §2): the same 5 minutes as a
/// re-authentication for an approval.
const LINK_PROOF_MAX_AGE_SECS: u64 = lp_oidc::REAUTH_MAX_AGE_SECS;

const FLOW_COOKIE: &str = "lp_sso";
const FLOW_COOKIE_TLS: &str = "__Host-lp_sso";

pub(crate) fn routes() -> crate::api::Routes {
    let b = API_BASE;
    crate::api::Routes::new()
        .route(&format!("{b}/sso"), get(info))
        .route(&format!("{b}/sso/login"), get(start))
        .route(CALLBACK_PATH, get(callback))
        .route(&format!("{b}/session/reauth"), get(reauth_status))
        .route(
            &format!("{b}/session/sso"),
            get(linked_identities).delete(unlink_own),
        )
        .route(
            &format!("{b}/session/sso/link"),
            post(link_proof).layer(axum::extract::DefaultBodyLimit::max(
                crate::api::MAX_LOGIN_BODY,
            )),
        )
        .route(&format!("{b}/sso/requests"), get(list_requests))
        .route(&format!("{b}/sso/requests/{{id}}"), delete(dismiss_request))
        .route(
            &format!("{b}/sso/requests/{{id}}/account"),
            post(create_account),
        )
        .route(&format!("{b}/users/{{username}}/sso"), delete(unlink))
}

fn client(s: &Shared) -> ApiResult<&OidcClient> {
    s.sso.as_ref().ok_or_else(|| {
        problem(
            StatusCode::NOT_FOUND,
            "sso.not-configured",
            "single sign-on is not configured on this server",
        )
    })
}

/// `GET /api/v1/sso`.
async fn info(State(s): State<Shared>) -> Json<SsoInfo> {
    Json(SsoInfo {
        enabled: s.sso.is_some(),
        display_name: s
            .sso
            .as_ref()
            .map(|c| c.config().display_name.trim().to_owned()),
    })
}

fn flow_cookie_name(s: &Shared) -> &'static str {
    if s.config.behind_tls {
        FLOW_COOKIE_TLS
    } else {
        FLOW_COOKIE
    }
}

/// The flow cookie: `SameSite=Lax` (sent on the provider's top-level redirect back, unlike
/// the `Strict` session cookie), `HttpOnly`, 10 minutes, `__Host-` and `Secure` behind TLS.
fn flow_cookie(s: &Shared, value: &str, expire: bool) -> HeaderValue {
    let secure = if s.config.behind_tls { "; Secure" } else { "" };
    let max_age = if expire {
        "; Max-Age=0".to_owned()
    } else {
        format!("; Max-Age={}", lp_oidc::FLOW_TTL_SECS)
    };
    let name = flow_cookie_name(s);
    HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax{secure}{max_age}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("lp_sso=; Max-Age=0"))
}

/// The flow cookie's value; none when absent, repeated or malformed.
fn flow_binding(s: &Shared, headers: &HeaderMap) -> Option<String> {
    let name = flow_cookie_name(s);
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
    Some(first).filter(|v| {
        !v.is_empty()
            && v.len() <= 128
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

fn see_other(to: &str) -> Response {
    let mut res = StatusCode::SEE_OTHER.into_response();
    if let Ok(v) = HeaderValue::from_str(to) {
        res.headers_mut().insert(header::LOCATION, v);
    }
    res
}

/// Which anonymous route a request is for (ADR-0056 §1).
#[derive(Clone, Copy)]
enum Limited {
    Start,
    Callback,
}

/// `429 sso.rate-limited` with `Retry-After` when the request's client address, or all
/// clients of this process together, used up their allowance for the route (ADR-0056 §1;
/// internal review OIDC-R-09). Nothing is taken from the buckets by a refused request. A
/// browser navigation gets the same answer as a page (ADR-0062, `page.rs`).
fn rate_limit(
    s: &Shared,
    route: Limited,
    headers: &HeaderMap,
    ext: &axum::http::Extensions,
) -> Option<Response> {
    let peer = ext
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip());
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    let source =
        crate::limit::client_address(peer, &forwarded, &s.config.rate_limit.trusted_proxies)
            .map_or(crate::limit::Source::Unknown, crate::limit::Source::of);
    let now = s.now();
    let mut l = s
        .sso_limits
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (limiter, path) = match route {
        Limited::Start => (&mut l.start, "/api/v1/sso/login"),
        Limited::Callback => (&mut l.callback, CALLBACK_PATH),
    };
    let crate::limit::Verdict::Refused { retry_after, scope } = limiter.check(source, now) else {
        return None;
    };
    if let Some(line) = l.note_refusal(path, scope, now) {
        crate::log_line(&line);
    }
    drop(l);
    // A person's browser that navigated here gets a page, API clients the problem JSON
    // (ADR-0062); same status and `Retry-After` either way.
    let mut res = if crate::page::wants_html(headers) {
        crate::page::rate_limited(headers, retry_after, scope)
    } else {
        rate_limited_problem(retry_after, scope)
    };
    res.headers_mut()
        .insert(header::VARY, HeaderValue::from_static(crate::page::VARY));
    Some(res)
}

/// The problem JSON of a refused request (API clients).
fn rate_limited_problem(retry_after: u64, scope: crate::limit::Scope) -> Response {
    let who = match scope {
        crate::limit::Scope::Source => "from your address",
        crate::limit::Scope::Global => "on this server",
    };
    let mut res = problem(
        StatusCode::TOO_MANY_REQUESTS,
        "sso.rate-limited",
        format!("too many single sign-on requests {who}; try again in {retry_after} seconds"),
    )
    .into_response();
    if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
        res.headers_mut().insert(header::RETRY_AFTER, v);
    }
    res
}

#[derive(Debug, Deserialize)]
struct StartQuery {
    #[serde(default)]
    purpose: Option<String>,
}

/// `GET /api/v1/sso/login?purpose=…`: starts a sign-on. `link` and `reauth` need the signed-in
/// session (its `Strict` cookie is sent: the navigation starts on this site).
async fn start(
    State(s): State<Shared>,
    headers: HeaderMap,
    ext: axum::http::Extensions,
    Query(q): Query<StartQuery>,
) -> ApiResult<Response> {
    let oidc = client(&s)?;
    let purpose = match q.purpose.as_deref().unwrap_or("login") {
        // Only the anonymous start is limited (ADR-0056 §1): link and re-authentication need a
        // signed-in session, and lp-oidc keeps sign-in flows from pushing their flows out, so
        // a flood of anonymous starts cannot block an approver's re-authentication.
        "login" => {
            if let Some(refused) = rate_limit(&s, Limited::Start, &headers, &ext) {
                return Ok(refused);
            }
            Purpose::Login
        }
        p @ ("link" | "reauth") => {
            let mut inner = s.lock();
            let c = caller(&s, &mut inner, &headers, false)?;
            let session_key = lp_auth::session_key(&c.token);
            if p == "link" {
                if inner
                    .state
                    .users
                    .get(&c.actor_id)
                    .is_some_and(|u| u.sso.is_some())
                {
                    return Ok(see_other("/?sso_error=sso.already-linked#/account"));
                }
                // The account holder proved their password just before (ADR-0056 §2,
                // internal review OIDC-R-08): a borrowed session alone cannot link.
                if !inner
                    .sessions
                    .take_link_proof(&c.token, s.now(), LINK_PROOF_MAX_AGE_SECS)
                {
                    return Ok(see_other("/?sso_error=sso.link-proof#/account"));
                }
                Purpose::Link {
                    actor_id: c.actor_id,
                    session_key,
                }
            } else {
                if c.method != AuthMethod::Sso {
                    return Err(problem(
                        StatusCode::CONFLICT,
                        "sso.reauth-not-sso",
                        "this session signed in with a password; re-authenticate with the password",
                    ));
                }
                Purpose::Reauth {
                    actor_id: c.actor_id,
                    session_key,
                }
            }
        }
        _ => {
            return Err(problem(
                StatusCode::BAD_REQUEST,
                "input.purpose",
                "purpose: login, link or reauth",
            ));
        }
    };
    let b = match oidc.begin(purpose, s.now()).await {
        Ok(b) => b,
        Err(e) => {
            crate::log_line(&format!("single sign-on start: {e}"));
            return Ok(see_other(&format!("/?sso_error={}", e.code)));
        }
    };
    let mut res = see_other(&b.authorization_url);
    res.headers_mut()
        .insert(header::SET_COOKIE, flow_cookie(&s, &b.binding, false));
    Ok(res)
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

fn subject_sha256(issuer: &str, subject: &str) -> String {
    lp_canon::sha256(format!("{issuer}\n{subject}").as_bytes()).to_hex()
}

/// Audit entry for a single sign-on event; the object is the identity's hash.
fn audit_sso(
    s: &Shared,
    inner: &mut Inner,
    actor: &str,
    action: &str,
    identity: Option<(&str, &str)>,
    mut d: Object,
) -> ApiResult<u64> {
    let id = identity.map(|(i, sub)| subject_sha256(i, sub));
    if let Some((issuer, _)) = identity {
        d.insert("issuer", issuer);
    }
    if let Some(h) = &id {
        d.insert("subject_sha256", h.as_str());
    }
    let hash = lp_canon::hash_value(lp_canon::HashKind::AuditEntry, &Value::Object(d.clone()));
    let object_id = id.unwrap_or_else(|| "unknown".to_owned());
    audit(
        s,
        inner,
        actor,
        action,
        ("sso-identity", &object_id, hash),
        d,
    )
}

/// Whether a refused sign-on goes into the audit trail. Anyone can start a sign-in flow and
/// then send its callback with a made-up `error` or `code`, so a sign-in refused before the
/// provider vouched for an identity (provider error, token endpoint refusal, provider
/// unreachable) is only logged: otherwise an anonymous caller could grow the trail and force
/// a store write per request (internal review OIDC-R-05). Audited: refusals after a
/// verified ID token or of a token the provider issued (`sso.id-token`), and every refusal
/// of a link or re-authentication (started by a signed-in person).
fn audited_refusal(purpose: &Purpose, code: &str, identity: Option<(&str, &str)>) -> bool {
    identity.is_some()
        || !matches!(purpose, Purpose::Login)
        || matches!(code, "sso.id-token" | "sso.reauth-stale")
}

/// Records a refused sign-on (after the flow was valid; see [`audited_refusal`]) and answers
/// the redirect with its code.
fn refuse(
    s: &Shared,
    purpose: &Purpose,
    code: &str,
    reason: &str,
    identity: Option<(&str, &str)>,
) -> Response {
    if !audited_refusal(purpose, code, identity) {
        crate::log_line(&format!(
            "single sign-on refused before the provider confirmed an identity (logged only): purpose {} code {code} reason {reason}",
            purpose.as_str()
        ));
        let mut res = see_other(&error_target(purpose, code));
        res.headers_mut()
            .insert(header::SET_COOKIE, flow_cookie(s, "", true));
        return res;
    }
    let mut inner = s.lock();
    let actor = match purpose {
        Purpose::Login => SSO_ACTOR.to_owned(),
        Purpose::Link { actor_id, .. } | Purpose::Reauth { actor_id, .. } => actor_id.clone(),
    };
    let mut d = Object::new();
    d.insert("purpose", purpose.as_str());
    d.insert("code", code);
    d.insert("reason", reason);
    if let Err(e) = audit_sso(s, &mut inner, &actor, "sso.refused", identity, d)
        .and_then(|_| save(s, &mut inner))
    {
        crate::log_line(&format!("audit of a refused sign-on failed: {e:?}"));
    }
    let mut res = see_other(&error_target(purpose, code));
    res.headers_mut()
        .insert(header::SET_COOKIE, flow_cookie(s, "", true));
    res
}

fn error_target(purpose: &Purpose, code: &str) -> String {
    match purpose {
        Purpose::Login => format!("/?sso_error={code}"),
        Purpose::Link { .. } => format!("/?sso_error={code}#/account"),
        Purpose::Reauth { .. } => format!("/?sso_error={code}&sso_purpose=reauth"),
    }
}

/// `GET /api/v1/sso/callback`.
async fn callback(
    State(s): State<Shared>,
    headers: HeaderMap,
    ext: axum::http::Extensions,
    Query(q): Query<CallbackQuery>,
) -> ApiResult<Response> {
    let oidc = client(&s)?;
    let now = s.now();
    let binding = flow_binding(&s, &headers);
    let flow = match oidc.take_flow(q.state.as_deref().unwrap_or(""), binding.as_deref(), now) {
        Ok(f) => f,
        Err(e) => {
            // Only callbacks that match no pending flow count against the limit (ADR-0056
            // §1): forged callbacks cannot block a real one, whose flow the start limit bounds.
            if let Some(refused) = rate_limit(&s, Limited::Callback, &headers, &ext) {
                return Ok(refused);
            }
            // Not audited (anyone can call this URL); logged without the state value.
            crate::log_line(&format!("single sign-on callback refused: {e}"));
            let mut res = see_other(&format!("/?sso_error={}", e.code));
            res.headers_mut()
                .insert(header::SET_COOKIE, flow_cookie(&s, "", true));
            return Ok(res);
        }
    };
    if let Some(err) = &q.error {
        // The provider refused or the person cancelled (OAuth error code only).
        let code: String = err
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(64)
            .collect();
        return Ok(refuse(&s, &flow.purpose, "sso.denied", &code, None));
    }
    let identity = match oidc
        .finish(&flow, q.code.as_deref().unwrap_or(""), now)
        .await
    {
        Ok(i) => i,
        Err(e) => return Ok(failed(&s, &flow.purpose, &e)),
    };
    let res = match &flow.purpose {
        Purpose::Login => sign_in(&s, oidc, identity)?,
        Purpose::Link {
            actor_id,
            session_key,
        } => link(&s, &flow.purpose, actor_id, session_key, &identity)?,
        Purpose::Reauth {
            actor_id,
            session_key,
        } => reauth(&s, &flow.purpose, actor_id, session_key, &identity)?,
    };
    Ok(res)
}

fn failed(s: &Shared, purpose: &Purpose, e: &OidcError) -> Response {
    crate::log_line(&format!("single sign-on refused: {e}"));
    refuse(s, purpose, e.code, &e.reason, None)
}

/// A new session for the linked account; else a request or a just-in-time account.
fn sign_in(s: &Shared, oidc: &OidcClient, id: Identity) -> ApiResult<Response> {
    let ident = (id.issuer.as_str(), id.subject.as_str());
    let now = s.now();
    let at = rfc3339(now);
    let mut inner = s.lock();
    let linked = inner
        .state
        .user_by_sso(&id.issuer, &id.subject)
        .map(|u| (u.actor_id.clone(), u.disabled));
    let actor_id = match linked {
        Some((_, true)) => {
            drop(inner);
            return Ok(refuse(
                s,
                &Purpose::Login,
                "sso.refused",
                "disabled",
                Some(ident),
            ));
        }
        Some((a, false)) => a,
        None => match oidc.config().provisioning {
            Provisioning::AdminApproval => {
                record_request(s, &mut inner, &id, &at)?;
                save(s, &mut inner)?;
                let mut res = see_other("/?sso_error=sso.pending");
                res.headers_mut()
                    .insert(header::SET_COOKIE, flow_cookie(s, "", true));
                return Ok(res);
            }
            Provisioning::JustInTime => just_in_time(s, &mut inner, &id, &at)?,
        },
    };
    let mut d = Object::new();
    d.insert("person", actor_id.as_str());
    audit_sso(s, &mut inner, &actor_id, "sso.login", Some(ident), d)?;
    save(s, &mut inner)?;
    let (token, _) = inner
        .sessions
        .create_with(&actor_id, now, AuthMethod::Sso, Some(Hidden(id.id_token)))
        .map_err(|e| internal(e.to_string()))?;
    drop(inner);
    let mut res = see_other("/");
    let h = res.headers_mut();
    h.append(header::SET_COOKIE, cookie(s, &token, false));
    h.append(header::SET_COOKIE, flow_cookie(s, "", true));
    Ok(res)
}

fn request_id(issuer: &str, subject: &str) -> String {
    format!("sso-{}", &subject_sha256(issuer, subject)[..16])
}

/// Records (or refreshes) a sign-in request for an unlinked identity; audited once per
/// identity (the first attempt), so repeated attempts do not flood the trail.
fn record_request(s: &Shared, inner: &mut Inner, id: &Identity, at: &str) -> ApiResult<()> {
    let rid = request_id(&id.issuer, &id.subject);
    let first = !inner.state.sso_requests.contains_key(&rid);
    if first {
        while inner.state.sso_requests.len() >= MAX_SSO_REQUESTS {
            let oldest = inner
                .state
                .sso_requests
                .iter()
                .min_by(|a, b| a.1.last_at.cmp(&b.1.last_at))
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    inner.state.sso_requests.remove(&k);
                }
                None => break,
            }
        }
    }
    let r = inner
        .state
        .sso_requests
        .entry(rid.clone())
        .or_insert_with(|| SsoRequest {
            issuer: id.issuer.clone(),
            subject: id.subject.clone(),
            name_hint: None,
            username_hint: None,
            email_hint: None,
            first_at: at.to_owned(),
            last_at: at.to_owned(),
            attempts: 0,
        });
    r.name_hint.clone_from(&id.name);
    r.username_hint.clone_from(&id.preferred_username);
    r.email_hint.clone_from(&id.email);
    at.clone_into(&mut r.last_at);
    r.attempts = r.attempts.saturating_add(1);
    if first {
        let mut d = Object::new();
        d.insert("request", rid.as_str());
        audit_sso(
            s,
            inner,
            SSO_ACTOR,
            "sso.request",
            Some((&id.issuer, &id.subject)),
            d,
        )?;
    }
    Ok(())
}

/// A user name from the provider's hint (account rules), made unique; else `sso-<hash>`.
fn free_username(inner: &Inner, id: &Identity) -> String {
    let base: String = id
        .preferred_username
        .as_deref()
        .and_then(|h| h.split('@').next())
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(48)
        .collect();
    let base = if base.is_empty() {
        format!("sso-{}", &subject_sha256(&id.issuer, &id.subject)[..8])
    } else {
        base
    };
    if inner.state.user_by_name(&base).is_none() {
        return base;
    }
    (2..1000)
        .map(|n| format!("{base}-{n}"))
        .find(|n| inner.state.user_by_name(n).is_none())
        .unwrap_or_else(|| format!("sso-{}", &subject_sha256(&id.issuer, &id.subject)[..16]))
}

/// Provisioning `just-in-time`: an account without roles, password or admin flag.
fn just_in_time(s: &Shared, inner: &mut Inner, id: &Identity, at: &str) -> ApiResult<String> {
    let actor_id = lp_auth::new_actor_id().map_err(|e| internal(e.to_string()))?;
    let username = free_username(inner, id);
    let display_name = id
        .name
        .clone()
        .filter(|n| n.chars().count() <= 120)
        .unwrap_or_else(|| username.clone());
    let mut d = Object::new();
    d.insert("person", actor_id.as_str());
    d.insert("admin", false);
    d.insert("provisioning", "just-in-time");
    audit_sso(
        s,
        inner,
        SSO_ACTOR,
        "user-create",
        Some((&id.issuer, &id.subject)),
        d,
    )?;
    inner.state.users.insert(
        actor_id.clone(),
        User {
            username,
            actor_id: actor_id.clone(),
            display_name,
            password_hash: String::new(),
            admin: false,
            disabled: false,
            created_by: Some(SSO_ACTOR.to_owned()),
            password_set_by: None,
            admin_granted_by: Vec::new(),
            admin_requested_by: None,
            sso: Some(SsoLink {
                issuer: id.issuer.clone(),
                subject: id.subject.clone(),
                linked_by: None,
                linked_at: at.to_owned(),
            }),
        },
    );
    Ok(actor_id)
}

/// The session that started a link must still be live and the same person's, and the account
/// enabled.
fn session_alive(inner: &Inner, key: &str, actor_id: &str, now: u64) -> bool {
    inner.state.users.get(actor_id).is_some_and(|u| !u.disabled)
        && inner.sessions.is_live_key(key, actor_id, now)
}

fn link(
    s: &Shared,
    purpose: &Purpose,
    actor_id: &str,
    session_key: &str,
    id: &Identity,
) -> ApiResult<Response> {
    let ident = (id.issuer.as_str(), id.subject.as_str());
    let mut inner = s.lock();
    if !session_alive(&inner, session_key, actor_id, s.now()) {
        drop(inner);
        return Ok(refuse(s, purpose, "sso.state", "session", Some(ident)));
    }
    if let Some(other) = inner.state.user_by_sso(&id.issuer, &id.subject) {
        let same = other.actor_id == actor_id;
        drop(inner);
        let code = if same {
            "sso.already-linked"
        } else {
            "sso.link-taken"
        };
        return Ok(refuse(s, purpose, code, "taken", Some(ident)));
    }
    let at = rfc3339(s.now());
    let Some(u) = inner.state.users.get_mut(actor_id) else {
        drop(inner);
        return Ok(refuse(s, purpose, "sso.state", "account", Some(ident)));
    };
    if u.sso.is_some() {
        drop(inner);
        return Ok(refuse(
            s,
            purpose,
            "sso.already-linked",
            "account",
            Some(ident),
        ));
    }
    u.sso = Some(SsoLink {
        issuer: id.issuer.clone(),
        subject: id.subject.clone(),
        linked_by: Some(actor_id.to_owned()),
        linked_at: at,
    });
    inner
        .state
        .sso_requests
        .remove(&request_id(&id.issuer, &id.subject));
    let mut d = Object::new();
    d.insert("person", actor_id);
    d.insert("by", "self");
    d.insert("proof", "password");
    audit_sso(s, &mut inner, actor_id, "sso.link", Some(ident), d)?;
    save(s, &mut inner)?;
    drop(inner);
    let mut res = see_other("/?sso=linked#/account");
    res.headers_mut()
        .insert(header::SET_COOKIE, flow_cookie(s, "", true));
    Ok(res)
}

fn reauth(
    s: &Shared,
    purpose: &Purpose,
    actor_id: &str,
    session_key: &str,
    id: &Identity,
) -> ApiResult<Response> {
    let ident = (id.issuer.as_str(), id.subject.as_str());
    let now = s.now();
    let mut inner = s.lock();
    // The provider identity must be the one linked to the person who asked: someone else
    // signing in at the provider does not re-authenticate this approver.
    let same = inner
        .state
        .user_by_sso(&id.issuer, &id.subject)
        .is_some_and(|u| u.actor_id == actor_id && !u.disabled);
    if !same {
        drop(inner);
        return Ok(refuse(
            s,
            purpose,
            "sso.reauth-other-user",
            "subject",
            Some(ident),
        ));
    }
    // auth_time was checked by lp-oidc (after the request, at most 5 minutes old).
    let auth_time = id.auth_time.unwrap_or(now).min(now);
    if !inner
        .sessions
        .set_reauth(session_key, actor_id, auth_time, now)
    {
        drop(inner);
        return Ok(refuse(s, purpose, "sso.state", "session", Some(ident)));
    }
    let mut d = Object::new();
    d.insert("person", actor_id);
    d.insert("auth_time", rfc3339(auth_time));
    audit_sso(s, &mut inner, actor_id, "sso.reauth", Some(ident), d)?;
    save(s, &mut inner)?;
    drop(inner);
    let mut res = see_other("/?sso=reauth-ok");
    res.headers_mut()
        .insert(header::SET_COOKIE, flow_cookie(s, "", true));
    Ok(res)
}

/// `GET /api/v1/session/reauth`: polled by the approval dialog while the person signs in at
/// the provider in another tab.
async fn reauth_status(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> ApiResult<Json<ReauthStatus>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    Ok(Json(ReauthStatus {
        fresh: inner
            .sessions
            .reauth_fresh(&c.token, s.now(), lp_oidc::REAUTH_MAX_AGE_SECS),
    }))
}

fn admin(c: &crate::api::Caller, what: &str) -> ApiResult<()> {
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

/// `GET /api/v1/sso/requests` (admin).
async fn list_requests(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<SsoRequestInfo>>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    admin(&c, "sees sign-in requests")?;
    let mut v: Vec<SsoRequestInfo> = inner
        .state
        .sso_requests
        .iter()
        .map(|(id, r)| SsoRequestInfo {
            id: id.clone(),
            issuer: r.issuer.clone(),
            subject: r.subject.clone(),
            name_hint: r.name_hint.clone(),
            username_hint: r.username_hint.clone(),
            email_hint: r.email_hint.clone(),
            first_at: r.first_at.clone(),
            last_at: r.last_at.clone(),
            attempts: r.attempts,
        })
        .collect();
    v.sort_by(|a, b| b.last_at.cmp(&a.last_at).then(a.id.cmp(&b.id)));
    Ok(Json(v))
}

fn request_not_found() -> crate::api::ApiError {
    problem(
        StatusCode::NOT_FOUND,
        "sso.request-not-found",
        "no such sign-in request",
    )
}

/// `DELETE /api/v1/sso/requests/{id}` (admin): dismisses a request (audited).
async fn dismiss_request(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<StatusCode> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    admin(&c, "dismisses sign-in requests")?;
    let r = inner
        .state
        .sso_requests
        .remove(&id)
        .ok_or_else(request_not_found)?;
    let mut d = Object::new();
    d.insert("request", id.as_str());
    audit_sso(
        &s,
        &mut inner,
        &c.actor_id,
        "sso.request-dismiss",
        Some((&r.issuer, &r.subject)),
        d,
    )?;
    save(&s, &mut inner)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/sso/requests/{id}/account` (admin): creates an account without roles and
/// without a password for the identity of a request. The administrator counts as having set
/// the account's credential in the four-eyes check (`SsoLink::linked_by`, F-05).
async fn create_account(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Json(req): Json<CreateSsoAccount>,
) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    admin(&c, "creates accounts")?;
    let username = req.username.trim().to_owned();
    let name_ok = !username.is_empty()
        && username.len() <= 64
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !name_ok {
        let e = crate::NewUserError::Username;
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            e.code(),
            e.detail(),
        ));
    }
    let dn = req.display_name.trim().to_owned();
    if dn.is_empty() || dn.chars().count() > 120 || dn.chars().any(char::is_control) {
        let e = crate::NewUserError::DisplayName;
        return Err(problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            e.code(),
            e.detail(),
        ));
    }
    if inner.state.user_by_name(&username).is_some() {
        let e = crate::NewUserError::Exists;
        return Err(problem(StatusCode::CONFLICT, e.code(), e.detail()));
    }
    let r = inner
        .state
        .sso_requests
        .get(&id)
        .cloned()
        .ok_or_else(request_not_found)?;
    if inner.state.user_by_sso(&r.issuer, &r.subject).is_some() {
        inner.state.sso_requests.remove(&id);
        save(&s, &mut inner)?;
        return Err(problem(
            StatusCode::CONFLICT,
            "sso.link-taken",
            "this identity is already linked to an account",
        ));
    }
    let actor_id = lp_auth::new_actor_id().map_err(|e| internal(e.to_string()))?;
    let at = rfc3339(s.now());
    let mut d = Object::new();
    d.insert("person", actor_id.as_str());
    d.insert("admin", false);
    d.insert("request", id.as_str());
    audit_sso(
        &s,
        &mut inner,
        &c.actor_id,
        "user-create",
        Some((&r.issuer, &r.subject)),
        d,
    )?;
    let user = User {
        username,
        actor_id: actor_id.clone(),
        display_name: dn,
        password_hash: String::new(),
        admin: false,
        disabled: false,
        created_by: Some(c.actor_id.clone()),
        password_set_by: None,
        admin_granted_by: Vec::new(),
        admin_requested_by: None,
        sso: Some(SsoLink {
            issuer: r.issuer.clone(),
            subject: r.subject.clone(),
            linked_by: Some(c.actor_id.clone()),
            linked_at: at,
        }),
    };
    let body = crate::api::user_info_of(&user);
    inner.state.users.insert(actor_id, user);
    inner.state.sso_requests.remove(&id);
    save(&s, &mut inner)?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

/// `DELETE /api/v1/users/{username}/sso` (admin): removes the account's identity link; its
/// single sign-on sessions end. An account without a password can then not sign in until it
/// is linked again or gets a password.
async fn unlink(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath(username): UrlPath<String>,
) -> ApiResult<StatusCode> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    admin(&c, "removes single sign-on links")?;
    let actor_id = inner
        .state
        .user_by_name(&username)
        .map(|u| u.actor_id.clone())
        .ok_or_else(|| problem(StatusCode::NOT_FOUND, "user.not-found", "no such user"))?;
    let link = inner
        .state
        .users
        .get_mut(&actor_id)
        .and_then(|u| u.sso.take())
        .ok_or_else(|| {
            problem(
                StatusCode::NOT_FOUND,
                "sso.not-linked",
                "the account has no single sign-on link",
            )
        })?;
    let mut d = Object::new();
    d.insert("person", actor_id.as_str());
    audit_sso(
        &s,
        &mut inner,
        &c.actor_id,
        "sso.unlink",
        Some((&link.issuer, &link.subject)),
        d,
    )?;
    if actor_id != c.actor_id {
        inner.sessions.remove_user(&actor_id);
    }
    save(&s, &mut inner)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- own links (ADR-0056 §2)

/// `GET /api/v1/session/sso`: the identities linked to the signed-in account, for Account
/// settings. Works also when single sign-on is no longer configured (links stay in the state).
async fn linked_identities(
    State(s): State<Shared>,
    headers: HeaderMap,
) -> ApiResult<Json<LinkedIdentities>> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    let u = inner
        .state
        .users
        .get(&c.actor_id)
        .ok_or_else(|| internal("user vanished"))?;
    let configured = s.sso.as_ref().map(OidcClient::config);
    let identities = u
        .sso
        .iter()
        .map(|l| LinkedIdentity {
            issuer: l.issuer.clone(),
            subject: l.subject.clone(),
            provider: configured
                .filter(|c| c.issuer == l.issuer)
                .map(|c| c.display_name.trim().to_owned()),
            linked_at: l.linked_at.clone(),
            linked_by: match &l.linked_by {
                None => "just-in-time",
                Some(by) if *by == u.actor_id => "self",
                Some(_) => "administrator",
            }
            .to_owned(),
        })
        .collect();
    Ok(Json(LinkedIdentities {
        identities,
        has_password: !u.password_hash.is_empty(),
    }))
}

/// `POST /api/v1/session/sso/link`: the account holder's password, checked like a login
/// (lockout), before a link starts (ADR-0056 §2, internal review OIDC-R-08). The proof is held
/// with the session for 5 minutes and serves one `GET /api/v1/sso/login?purpose=link`.
async fn link_proof(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<LinkProof>,
) -> ApiResult<StatusCode> {
    client(&s)?;
    {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, true)?;
        let u = inner
            .state
            .users
            .get(&c.actor_id)
            .ok_or_else(|| internal("user vanished"))?;
        if u.sso.is_some() {
            return Err(problem(
                StatusCode::CONFLICT,
                "sso.already-linked",
                "this account is already linked to a single sign-on identity; unlink it first",
            ));
        }
        // Only a password account can be without a link: an account created from single
        // sign-on always holds its identity, and removing its only credential is refused.
        if u.password_hash.is_empty() {
            return Err(problem(
                StatusCode::CONFLICT,
                "sso.link-needs-password",
                "linking needs the account's password as proof; ask an administrator",
            ));
        }
    }
    let c = crate::api::prove_password(&s, &headers, req.password).await?;
    let mut inner = s.lock();
    if !inner.sessions.set_link_proof(&c.token, s.now()) {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "auth.expired",
            "the session has ended; log in again",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/session/sso`: the account holder removes their own link (audited
/// `sso.unlink`, by `self`). Refused for an account without a password (it could not sign in
/// any more). The account's other sessions end; a single sign-on session ends too (it was
/// opened through the identity that is now gone), and its cookie is cleared.
async fn unlink_own(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Response> {
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, true)?;
    let has_password = inner
        .state
        .users
        .get(&c.actor_id)
        .is_some_and(|u| !u.password_hash.is_empty());
    let linked = inner
        .state
        .users
        .get(&c.actor_id)
        .is_some_and(|u| u.sso.is_some());
    if !linked {
        return Err(problem(
            StatusCode::NOT_FOUND,
            "sso.not-linked",
            "the account has no single sign-on link",
        ));
    }
    if !has_password {
        return Err(problem(
            StatusCode::CONFLICT,
            "sso.unlink-last-credential",
            "the link is this account's only way to sign in; an administrator can set a password first",
        ));
    }
    let link = inner
        .state
        .users
        .get_mut(&c.actor_id)
        .and_then(|u| u.sso.take())
        .ok_or_else(|| internal("link vanished"))?;
    let mut d = Object::new();
    d.insert("person", c.actor_id.as_str());
    d.insert("by", "self");
    audit_sso(
        &s,
        &mut inner,
        &c.actor_id,
        "sso.unlink",
        Some((&link.issuer, &link.subject)),
        d,
    )?;
    let ends_this = c.method == AuthMethod::Sso;
    if ends_this {
        inner.sessions.remove_user(&c.actor_id);
    } else {
        inner.sessions.remove_user_except(&c.actor_id, &c.token);
    }
    save(&s, &mut inner)?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    if ends_this {
        res.headers_mut()
            .insert(header::SET_COOKIE, cookie(&s, "", true));
    }
    Ok(res)
}

/// A password change (`password-change`, by the holder) or an administrator's reset
/// (`password-reset`) ends the account's single sign-on link (ADR-0056 §2, internal review
/// OIDC-R-08): a link made by someone who briefly held the session must not survive the step
/// the holder takes to lock them out. Audited as `sso.unlink` with the reason; the holder
/// links again (password + provider sign-in) if they want. Called inside the critical section
/// before it is saved; `false` when there was no link.
pub(crate) fn unlink_on_password(
    s: &Shared,
    inner: &mut Inner,
    actor: &str,
    person: &str,
    reason: &str,
) -> ApiResult<bool> {
    let Some(link) = inner.state.users.get_mut(person).and_then(|u| u.sso.take()) else {
        return Ok(false);
    };
    let mut d = Object::new();
    d.insert("person", person);
    d.insert("by", reason);
    audit_sso(
        s,
        inner,
        actor,
        "sso.unlink",
        Some((&link.issuer, &link.subject)),
        d,
    )?;
    Ok(true)
}
