//! Authentication, sessions and role-based access control (ADR-0011, ARCHITECTURE §14).
//!
//! - **Local accounts** with Argon2id password hashes ([`PasswordHasher`], [`Argon2idHasher`]).
//! - **Sessions** held server-side ([`SessionStore`]): the cookie carries a random 256-bit token;
//!   the store keeps only its SHA-256. Idle timeout 30 min, absolute 12 h (ADR-0011).
//! - **CSRF**: every session has its own random token that state-changing requests must echo
//!   in a header ([`SessionStore::check_csrf`], constant-time comparison).
//! - **Lockout** after repeated failed logins ([`Lockout`]).
//! - **RBAC**: a static permission matrix over per-project roles ([`permits`]); Admin is global
//!   and cannot review or approve.
//! - **SSO**: [`IdentityProvider`] is the seam for OIDC (and SAML through an OIDC broker,
//!   ADR-0011). Only a stub exists ([`OidcStub`]); it makes no network call.
//!
//! The crate reads no clock: callers pass the current time in seconds since the Unix epoch.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

use lp_api_types::Role;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

/// Idle session timeout in seconds (ADR-0011: 30 min).
pub const IDLE_TIMEOUT_SECS: u64 = 30 * 60;
/// Absolute session lifetime in seconds (ADR-0011: 12 h).
pub const ABSOLUTE_TIMEOUT_SECS: u64 = 12 * 60 * 60;
/// Failed logins before an account is locked.
pub const LOCKOUT_THRESHOLD: u32 = 5;
/// How long an account stays locked, in seconds.
pub const LOCKOUT_SECS: u64 = 5 * 60;
/// Maximum password length accepted (bytes); longer input is refused before hashing.
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// Minimum password length for new local accounts (characters).
pub const MIN_PASSWORD_CHARS: usize = 12;

/// Errors of this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The OS random source failed.
    Random(String),
    /// Hashing failed or a stored hash is malformed.
    Hash(String),
    /// A password does not meet the rules.
    WeakPassword(String),
    /// SSO is not configured (the stub).
    SsoNotConfigured,
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Random(e) => write!(f, "random source failed: {e}"),
            Self::Hash(e) => write!(f, "password hash: {e}"),
            Self::WeakPassword(e) => write!(f, "password: {e}"),
            Self::SsoNotConfigured => f.write_str("single sign-on is not configured"),
        }
    }
}

impl std::error::Error for AuthError {}

// ---------------------------------------------------------------- randomness and comparison

/// `n` random bytes from the OS.
///
/// # Errors
/// [`AuthError::Random`] if the OS random source fails.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], AuthError> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| AuthError::Random(e.to_string()))?;
    Ok(b)
}

/// A random 256-bit token as lowercase hex.
///
/// # Errors
/// [`AuthError::Random`] if the OS random source fails.
pub fn random_token() -> Result<String, AuthError> {
    Ok(hex(&random_bytes::<32>()?))
}

/// A new pseudonymous person id (ADR-0010: a stable random id, not a name).
///
/// # Errors
/// [`AuthError::Random`] if the OS random source fails.
pub fn new_actor_id() -> Result<String, AuthError> {
    Ok(format!("person-{}", hex(&random_bytes::<8>()?)))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Compares two byte strings in time that depends only on their lengths.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn token_key(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

// ---------------------------------------------------------------- passwords

/// Hashes and verifies passwords. The product uses [`Argon2idHasher`]; the trait keeps the
/// algorithm replaceable (e.g. a FIPS-validated module) without touching callers.
pub trait PasswordHasher: Send + Sync {
    /// A self-describing hash string (PHC format) of `password` with a fresh random salt.
    ///
    /// # Errors
    /// [`AuthError::Random`] or [`AuthError::Hash`].
    fn hash(&self, password: &str) -> Result<String, AuthError>;

    /// `true` if `password` matches `stored`. A malformed `stored` never matches.
    fn verify(&self, password: &str, stored: &str) -> bool;
}

/// Argon2id (RFC 9106) with the `argon2` crate's defaults: m = 19 MiB, t = 2, p = 1, 32-byte
/// output, 16-byte random salt, PHC string format (`$argon2id$v=19$m=19456,t=2,p=1$…`).
#[derive(Debug, Default, Clone, Copy)]
pub struct Argon2idHasher;

impl PasswordHasher for Argon2idHasher {
    fn hash(&self, password: &str) -> Result<String, AuthError> {
        use argon2::PasswordHasher as _;
        if password.len() > MAX_PASSWORD_BYTES {
            return Err(AuthError::WeakPassword("too long".to_owned()));
        }
        let salt = random_bytes::<16>()?;
        let h = argon2::Argon2::default()
            .hash_password_with_salt(password.as_bytes(), &salt)
            .map_err(|e| AuthError::Hash(e.to_string()))?;
        Ok(h.to_string())
    }

    fn verify(&self, password: &str, stored: &str) -> bool {
        use argon2::PasswordVerifier as _;
        if password.len() > MAX_PASSWORD_BYTES || !stored.starts_with("$argon2id$") {
            return false;
        }
        argon2::Argon2::default()
            .verify_password(password.as_bytes(), stored)
            .is_ok()
    }
}

/// Checks the rules for a new local password: at least [`MIN_PASSWORD_CHARS`] characters, at
/// most [`MAX_PASSWORD_BYTES`] bytes, no control characters, not equal to the user name.
///
/// # Errors
/// [`AuthError::WeakPassword`] with the first rule broken.
pub fn check_new_password(username: &str, password: &str) -> Result<(), AuthError> {
    let weak = |m: &str| Err(AuthError::WeakPassword(m.to_owned()));
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return weak("shorter than 12 characters");
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return weak("longer than 1024 bytes");
    }
    if password.chars().any(char::is_control) {
        return weak("contains control characters");
    }
    if password.eq_ignore_ascii_case(username) {
        return weak("equals the user name");
    }
    Ok(())
}

/// A password held in memory only as long as needed; wiped on drop.
pub type SecretString = Zeroizing<String>;

// ---------------------------------------------------------------- sessions

/// One server-side session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Pseudonymous person id of the user.
    pub actor_id: String,
    /// CSRF token of this session.
    pub csrf_token: String,
    /// Creation time (Unix seconds).
    pub created_at: u64,
    /// Last use (Unix seconds).
    pub last_seen: u64,
}

/// Server-side sessions keyed by the SHA-256 of the cookie token, so a dump of the store does
/// not reveal usable tokens.
#[derive(Debug, Default)]
pub struct SessionStore {
    sessions: BTreeMap<String, Session>,
}

impl SessionStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a session; returns the cookie token (shown once) and the session.
    ///
    /// # Errors
    /// [`AuthError::Random`] if the OS random source fails.
    pub fn create(&mut self, actor_id: &str, now: u64) -> Result<(String, Session), AuthError> {
        self.expire(now);
        let token = random_token()?;
        let s = Session {
            actor_id: actor_id.to_owned(),
            csrf_token: random_token()?,
            created_at: now,
            last_seen: now,
        };
        self.sessions.insert(token_key(&token), s.clone());
        Ok((token, s))
    }

    /// The live session for `token`, touching its idle timer. Expired sessions are removed.
    pub fn get(&mut self, token: &str, now: u64) -> Option<Session> {
        let key = token_key(token);
        let live = self.sessions.get(&key).is_some_and(|s| live(s, now));
        if !live {
            self.sessions.remove(&key);
            return None;
        }
        let s = self.sessions.get_mut(&key)?;
        s.last_seen = now;
        Some(s.clone())
    }

    /// `true` if `presented` is the CSRF token of the session `token` (constant-time).
    pub fn check_csrf(&self, token: &str, presented: &str) -> bool {
        self.sessions
            .get(&token_key(token))
            .is_some_and(|s| constant_time_eq(s.csrf_token.as_bytes(), presented.as_bytes()))
    }

    /// Ends the session.
    pub fn remove(&mut self, token: &str) {
        self.sessions.remove(&token_key(token));
    }

    /// Ends every session of a user (e.g. after a role or password change).
    pub fn remove_user(&mut self, actor_id: &str) {
        self.sessions.retain(|_, s| s.actor_id != actor_id);
    }

    /// Drops expired sessions.
    pub fn expire(&mut self, now: u64) {
        self.sessions.retain(|_, s| live(s, now));
    }

    /// Number of live and not yet collected sessions.
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// `true` if there is no session.
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

fn live(s: &Session, now: u64) -> bool {
    now.saturating_sub(s.last_seen) < IDLE_TIMEOUT_SECS
        && now.saturating_sub(s.created_at) < ABSOLUTE_TIMEOUT_SECS
}

// ---------------------------------------------------------------- lockout

/// Failed-login counter per user name (ADR-0011: lockout and rate limits). The counter is
/// kept for unknown user names too, so lockout does not reveal which names exist.
#[derive(Debug, Default)]
pub struct Lockout {
    failures: BTreeMap<String, (u32, u64)>,
}

impl Lockout {
    /// An empty counter.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` if the name is locked now.
    pub fn locked(&self, username: &str, now: u64) -> bool {
        self.failures
            .get(&username.to_lowercase())
            .is_some_and(|(n, last)| {
                *n >= LOCKOUT_THRESHOLD && now.saturating_sub(*last) < LOCKOUT_SECS
            })
    }

    /// Records a failed attempt.
    pub fn failed(&mut self, username: &str, now: u64) {
        let e = self
            .failures
            .entry(username.to_lowercase())
            .or_insert((0, now));
        if now.saturating_sub(e.1) >= LOCKOUT_SECS {
            *e = (0, now);
        }
        e.0 = e.0.saturating_add(1);
        e.1 = now;
    }

    /// Clears the counter after a successful login.
    pub fn succeeded(&mut self, username: &str) {
        self.failures.remove(&username.to_lowercase());
    }
}

// ---------------------------------------------------------------- RBAC

/// What a user may do on a project. Workflow rules that depend on the analysis (author,
/// status, four-eyes) are checked by `lp-workflow` on top of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// Read the project, its analyses, results and records.
    Read,
    /// Create change analyses and submit one's own.
    Author,
    /// Reject or ask for more analysis.
    Review,
    /// Approve (subject to the four-eyes policy).
    Approve,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Self; 4] = [Self::Read, Self::Author, Self::Review, Self::Approve];
}

/// The static permission matrix (ADR-0011 "Authorisation: option 1"): `true` if any of
/// `roles` grants `p`. Exported into the admin guide from [`matrix`].
pub fn permits(roles: &[Role], p: Permission) -> bool {
    roles.iter().any(|r| role_permits(*r, p))
}

const fn role_permits(r: Role, p: Permission) -> bool {
    match p {
        // Every project role reads.
        Permission::Read => true,
        Permission::Author => matches!(r, Role::Author),
        Permission::Review => matches!(r, Role::SafetyReviewer | Role::SafetyApprover),
        Permission::Approve => matches!(r, Role::SafetyApprover),
    }
}

/// The whole matrix, role by permission, for documentation and tests.
pub fn matrix() -> Vec<(Role, Vec<Permission>)> {
    Role::ALL
        .iter()
        .map(|r| {
            (
                *r,
                Permission::ALL
                    .into_iter()
                    .filter(|p| role_permits(*r, *p))
                    .collect(),
            )
        })
        .collect()
}

// ---------------------------------------------------------------- SSO seam

/// Where to send the browser to start a single sign-on, and the state to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsoStart {
    /// The identity provider's authorisation URL.
    pub redirect_url: String,
    /// Opaque state to bind the callback to this browser (CSRF for the login).
    pub state: String,
}

/// The identity asserted by a provider after a completed sign-on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsoIdentity {
    /// Stable subject at the provider (`iss` + `sub` for OIDC).
    pub subject: String,
    /// Group claims, mapped to project roles by configuration.
    pub groups: Vec<String>,
    /// Time of the authentication at the provider (Unix seconds), for re-authentication
    /// checks (`max_age` / `prompt=login`, ADR-0011).
    pub auth_time: u64,
}

/// A single sign-on provider (OIDC authorization-code flow with PKCE; SAML through the
/// customer's OIDC broker, ADR-0011). Implementations must make network calls only to the
/// customer-configured identity provider, never to any other host.
pub trait IdentityProvider: Send + Sync {
    /// Provider id used in configuration.
    fn id(&self) -> &str;

    /// Starts a sign-on.
    ///
    /// # Errors
    /// [`AuthError::SsoNotConfigured`] when the provider is not set up.
    fn start(&self, reauthenticate: bool) -> Result<SsoStart, AuthError>;

    /// Completes a sign-on from the callback parameters.
    ///
    /// # Errors
    /// [`AuthError::SsoNotConfigured`] when the provider is not set up.
    fn complete(&self, state: &str, code: &str) -> Result<SsoIdentity, AuthError>;
}

/// The only provider in this slice: always "not configured". It exists so the server and the
/// web app can be written against the seam; it makes no network call.
#[derive(Debug, Default, Clone, Copy)]
pub struct OidcStub;

impl IdentityProvider for OidcStub {
    fn id(&self) -> &'static str {
        "oidc"
    }

    fn start(&self, _reauthenticate: bool) -> Result<SsoStart, AuthError> {
        Err(AuthError::SsoNotConfigured)
    }

    fn complete(&self, _state: &str, _code: &str) -> Result<SsoIdentity, AuthError> {
        Err(AuthError::SsoNotConfigured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_hash_and_verify() {
        let h = Argon2idHasher;
        let stored = h.hash("correct horse battery staple").unwrap();
        assert!(
            stored.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{stored}"
        );
        assert!(h.verify("correct horse battery staple", &stored));
        assert!(!h.verify("correct horse battery stapler", &stored));
        assert!(!h.verify("x", "not a hash"));
        assert!(!h.verify(
            "x",
            "$argon2i$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAA"
        ));
        // A fresh salt every time.
        assert_ne!(stored, h.hash("correct horse battery staple").unwrap());
        assert!(!h.verify(&"a".repeat(MAX_PASSWORD_BYTES + 1), &stored));
    }

    #[test]
    fn password_rules() {
        assert!(check_new_password("alice", "short").is_err());
        assert!(check_new_password("alice-example", "Alice-Example").is_err());
        assert!(check_new_password("alice", "twelve chars\u{7}x").is_err());
        assert!(check_new_password("alice", "a long enough passphrase").is_ok());
    }

    #[test]
    fn sessions_expire_and_tokens_are_hashed() {
        let mut s = SessionStore::new();
        let (token, sess) = s.create("person-1", 1_000).unwrap();
        assert_eq!(token.len(), 64);
        assert_ne!(token, sess.csrf_token);
        assert!(
            !s.sessions.contains_key(&token),
            "raw token must not be a key"
        );
        assert!(s.get(&token, 1_000 + IDLE_TIMEOUT_SECS - 1).is_some());
        // Touched: the idle timer restarted.
        assert!(s.get(&token, 1_000 + 2 * IDLE_TIMEOUT_SECS - 2).is_some());
        assert!(s.get(&token, 1_000 + 4 * IDLE_TIMEOUT_SECS).is_none());
        assert!(s.is_empty());
        // Absolute lifetime.
        let (t2, _) = s.create("person-1", 0).unwrap();
        let mut now = 0;
        while now + IDLE_TIMEOUT_SECS / 2 < ABSOLUTE_TIMEOUT_SECS {
            now += IDLE_TIMEOUT_SECS / 2;
            assert!(s.get(&t2, now).is_some());
        }
        assert!(s.get(&t2, ABSOLUTE_TIMEOUT_SECS).is_none());
    }

    #[test]
    fn csrf_is_per_session() {
        let mut s = SessionStore::new();
        let (a, sa) = s.create("person-1", 0).unwrap();
        let (b, sb) = s.create("person-2", 0).unwrap();
        assert!(s.check_csrf(&a, &sa.csrf_token));
        assert!(!s.check_csrf(&a, &sb.csrf_token));
        assert!(!s.check_csrf(&b, ""));
        assert!(!s.check_csrf("nope", &sa.csrf_token));
        s.remove_user("person-1");
        assert!(!s.check_csrf(&a, &sa.csrf_token));
        assert!(s.check_csrf(&b, &sb.csrf_token));
    }

    #[test]
    fn lockout_after_threshold_and_reset() {
        let mut l = Lockout::new();
        for i in 0..LOCKOUT_THRESHOLD {
            assert!(!l.locked("Bob", 10), "{i}");
            l.failed("bob", 10);
        }
        assert!(l.locked("BOB", 11));
        assert!(!l.locked("bob", 10 + LOCKOUT_SECS));
        l.succeeded("bob");
        assert!(!l.locked("bob", 11));
    }

    #[test]
    fn permission_matrix() {
        use Permission::*;
        assert!(permits(&[Role::Viewer], Read));
        assert!(!permits(&[Role::Viewer], Author));
        assert!(!permits(&[Role::Author], Review));
        assert!(!permits(&[Role::Author], Approve));
        assert!(permits(&[Role::SafetyReviewer], Review));
        assert!(!permits(&[Role::SafetyReviewer], Approve));
        assert!(permits(&[Role::SafetyApprover], Approve));
        assert!(!permits(&[Role::Auditor, Role::ReleaseManager], Review));
        assert!(!permits(&[], Read));
        let m = matrix();
        assert_eq!(m.len(), Role::ALL.len());
        assert!(m.iter().all(|(_, ps)| ps.contains(&Read)));
    }

    #[test]
    fn sso_stub_is_not_configured() {
        let p = OidcStub;
        assert_eq!(p.id(), "oidc");
        assert_eq!(p.start(true), Err(AuthError::SsoNotConfigured));
        assert_eq!(p.complete("s", "c"), Err(AuthError::SsoNotConfigured));
    }

    #[test]
    fn helpers() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        let id = new_actor_id().unwrap();
        assert!(id.starts_with("person-") && id.len() == 23, "{id}");
    }
}
