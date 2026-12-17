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
//! - **SSO**: sessions record how they were authenticated ([`AuthMethod`]); a single sign-on
//!   session re-authenticates for approvals at the identity provider, and the time of that
//!   fresh sign-in is held with the session ([`SessionStore::set_reauth`],
//!   [`SessionStore::take_reauth`]). The `OpenID` Connect client itself is `lp-oidc`
//!   (ADR-0041); this crate makes no network call.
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
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Random(e) => write!(f, "random source failed: {e}"),
            Self::Hash(e) => write!(f, "password hash: {e}"),
            Self::WeakPassword(e) => write!(f, "password: {e}"),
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

/// The key a session is stored under: the SHA-256 of its cookie token (lower-case hex). Used to
/// bind a single sign-on flow to the session that started it without keeping the token.
pub fn session_key(token: &str) -> String {
    token_key(token)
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

/// How a session was authenticated; it decides how the person re-authenticates for an
/// approval (ADR-0011, ADR-0041).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuthMethod {
    /// Local account password (re-authentication: the password again).
    #[default]
    Password,
    /// `OpenID` Connect single sign-on (re-authentication: a fresh sign-in at the provider
    /// with `prompt=login`, `max_age=0`, checked through `auth_time`).
    Sso,
}

impl AuthMethod {
    /// `password` or `sso`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Sso => "sso",
        }
    }
}

/// A value kept in memory but never printed by `Debug` (an ID token used only as the
/// `id_token_hint` of an RP-initiated logout).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Hidden(pub Zeroizing<String>);

impl fmt::Debug for Hidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<hidden>")
    }
}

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
    /// How the session was authenticated.
    pub method: AuthMethod,
    /// Time of the last fresh sign-in at the identity provider for an approval (`auth_time`),
    /// consumed by the approval ([`SessionStore::take_reauth`]).
    pub reauth_at: Option<u64>,
    /// When the account holder last proved their password to link a single sign-on identity
    /// (ADR-0056 §2), consumed by the start of the link ([`SessionStore::take_link_proof`]).
    pub link_proof_at: Option<u64>,
    /// The ID token of a single sign-on session, for the logout hint only.
    pub id_token: Option<Hidden>,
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
        self.create_with(actor_id, now, AuthMethod::Password, None)
    }

    /// Creates a session authenticated by `method` (with the ID token of a single sign-on).
    ///
    /// # Errors
    /// [`AuthError::Random`] if the OS random source fails.
    pub fn create_with(
        &mut self,
        actor_id: &str,
        now: u64,
        method: AuthMethod,
        id_token: Option<Hidden>,
    ) -> Result<(String, Session), AuthError> {
        self.expire(now);
        let token = random_token()?;
        let s = Session {
            actor_id: actor_id.to_owned(),
            csrf_token: random_token()?,
            created_at: now,
            last_seen: now,
            method,
            reauth_at: None,
            link_proof_at: None,
            id_token,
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

    /// Records a fresh sign-in at the identity provider (`auth_time`) for the live session
    /// stored under `key` ([`session_key`]) if it belongs to `actor_id`. `false` if there is
    /// no such session (ended, or another person's).
    pub fn set_reauth(&mut self, key: &str, actor_id: &str, auth_time: u64, now: u64) -> bool {
        match self.sessions.get_mut(key) {
            Some(s) if s.actor_id == actor_id && live(s, now) => {
                s.reauth_at = Some(auth_time);
                true
            }
            _ => false,
        }
    }

    /// `true` if the session stored under `key` ([`session_key`]) is live and belongs to
    /// `actor_id` (does not touch its idle timer).
    pub fn is_live_key(&self, key: &str, actor_id: &str, now: u64) -> bool {
        self.sessions
            .get(key)
            .is_some_and(|s| s.actor_id == actor_id && live(s, now))
    }

    /// `true` if the session `token` holds a re-authentication at most `max_age` seconds old.
    pub fn reauth_fresh(&self, token: &str, now: u64, max_age: u64) -> bool {
        self.sessions
            .get(&token_key(token))
            .and_then(|s| s.reauth_at)
            .is_some_and(|t| now.saturating_sub(t) <= max_age)
    }

    /// Consumes the session's re-authentication: `true` if it was at most `max_age` seconds
    /// old. A re-authentication serves one approval attempt only.
    pub fn take_reauth(&mut self, token: &str, now: u64, max_age: u64) -> bool {
        let fresh = self.reauth_fresh(token, now, max_age);
        if let Some(s) = self.sessions.get_mut(&token_key(token)) {
            s.reauth_at = None;
        }
        fresh
    }

    /// Records that the holder of the live session `token` just proved their password to link
    /// a single sign-on identity (ADR-0056 §2). `false` if there is no such session.
    pub fn set_link_proof(&mut self, token: &str, now: u64) -> bool {
        match self.sessions.get_mut(&token_key(token)) {
            Some(s) if live(s, now) => {
                s.link_proof_at = Some(now);
                true
            }
            _ => false,
        }
    }

    /// Consumes the session's link proof: `true` if it was at most `max_age` seconds old. A
    /// proof serves one link attempt only.
    pub fn take_link_proof(&mut self, token: &str, now: u64, max_age: u64) -> bool {
        match self.sessions.get_mut(&token_key(token)) {
            Some(s) => s
                .link_proof_at
                .take()
                .is_some_and(|t| now >= t && now - t <= max_age),
            None => false,
        }
    }

    /// Ends every session of a user (e.g. after a role or password change).
    pub fn remove_user(&mut self, actor_id: &str) {
        self.sessions.retain(|_, s| s.actor_id != actor_id);
    }

    /// Ends every session of a person except the one with `keep` (after a password change).
    pub fn remove_user_except(&mut self, actor_id: &str, keep: &str) {
        let keep = token_key(keep);
        self.sessions
            .retain(|k, s| s.actor_id != actor_id || *k == keep);
    }

    /// Drops expired sessions.
    pub fn expire(&mut self, now: u64) {
        self.sessions.retain(|_, s| live(s, now));
    }

    /// Every session, keyed by the SHA-256 of its token ([`session_key`]): what a store
    /// shared by several server processes saves (ADR-0051). Holds no cookie token.
    pub fn entries(&self) -> &BTreeMap<String, Session> {
        &self.sessions
    }

    /// A store holding `sessions` as [`SessionStore::entries`] gave them (loaded from a store
    /// shared by several server processes).
    pub fn from_entries(sessions: BTreeMap<String, Session>) -> Self {
        Self { sessions }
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

/// Longest user name the server looks at (bytes; the account rule allows 64). A longer name
/// in a login is refused before any lookup, hashing or lockout bookkeeping (M8 review F-04).
pub const MAX_USERNAME_BYTES: usize = 64;

/// Most user names the lockout table tracks at once (M8 review F-04). When it is full,
/// expired entries go first, then the oldest idle entry.
pub const MAX_LOCKOUT_ENTRIES: usize = 10_000;

/// The lockout bookkeeping of one user name (exposed so that a store shared by several server
/// processes can save it, ADR-0051).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attempts {
    /// Failed attempts in the current window.
    pub failures: u32,
    /// Time of the last failure (Unix seconds).
    pub last: u64,
    /// Attempts reserved and not yet settled (password check running).
    pub in_flight: u32,
    /// Time of the last reservation (Unix seconds). Reservations older than [`LOCKOUT_SECS`]
    /// no longer count: a server process that stopped during a password check (its
    /// reservation saved in a shared store) cannot lock a name for longer than a lockout.
    pub flight_at: u64,
}

impl Attempts {
    /// Reservations that still count at `now`.
    pub const fn live_in_flight(&self, now: u64) -> u32 {
        if now.saturating_sub(self.flight_at) < LOCKOUT_SECS {
            self.in_flight
        } else {
            0
        }
    }
}

/// A reserved login or re-authentication attempt ([`Lockout::begin`]); settle it with
/// [`Lockout::settle`] or give it back with [`Lockout::cancel`].
#[derive(Debug, PartialEq, Eq)]
#[must_use = "a reserved attempt must be settled or cancelled"]
pub struct AttemptTicket {
    key: String,
}

/// Failed-login counter per user name (ADR-0011: lockout and rate limits). The counter is
/// kept for unknown user names too, so lockout does not reveal which names exist.
///
/// Check, password verification and recording are one step per name (M8 review F-02): an
/// attempt is **reserved** before the (slow) password hash runs, and attempts still running
/// count against the threshold, so parallel guesses cannot all pass the check before the
/// first failure is recorded.
#[derive(Debug, Default)]
pub struct Lockout {
    entries: BTreeMap<String, Attempts>,
}

impl Lockout {
    /// An empty counter.
    pub fn new() -> Self {
        Self::default()
    }

    fn live_failures(a: &Attempts, now: u64) -> u32 {
        if now.saturating_sub(a.last) < LOCKOUT_SECS {
            a.failures
        } else {
            0
        }
    }

    /// `true` if the name is locked now (failures in the window, plus attempts in flight, at
    /// the threshold).
    pub fn locked(&self, username: &str, now: u64) -> bool {
        self.entries.get(&username.to_lowercase()).is_some_and(|a| {
            Self::live_failures(a, now).saturating_add(a.live_in_flight(now)) >= LOCKOUT_THRESHOLD
        })
    }

    /// Every tracked name (lower case) with its bookkeeping (ADR-0051).
    pub fn entries(&self) -> &BTreeMap<String, Attempts> {
        &self.entries
    }

    /// A counter holding `entries` as [`Lockout::entries`] gave them.
    pub fn from_entries(entries: BTreeMap<String, Attempts>) -> Self {
        Self { entries }
    }

    /// Makes room for one more entry: drops expired idle entries, then the oldest idle one.
    /// `false` if every entry has an attempt in flight (then the new name is refused).
    fn make_room(&mut self, now: u64) -> bool {
        if self.entries.len() < MAX_LOCKOUT_ENTRIES {
            return true;
        }
        self.entries
            .retain(|_, a| a.live_in_flight(now) > 0 || now.saturating_sub(a.last) < LOCKOUT_SECS);
        if self.entries.len() < MAX_LOCKOUT_ENTRIES {
            return true;
        }
        let oldest = self
            .entries
            .iter()
            .filter(|(_, a)| a.live_in_flight(now) == 0)
            .min_by_key(|(_, a)| a.last)
            .map(|(k, _)| k.clone());
        match oldest {
            Some(k) => {
                self.entries.remove(&k);
                true
            }
            None => false,
        }
    }

    /// Reserves an attempt for `username` before its password is checked. `None` if the name
    /// is locked (or too long, or the table is full of running attempts): refuse the request
    /// without checking the password.
    pub fn begin(&mut self, username: &str, now: u64) -> Option<AttemptTicket> {
        if username.len() > MAX_USERNAME_BYTES {
            return None;
        }
        let key = username.to_lowercase();
        if !self.entries.contains_key(&key) && !self.make_room(now) {
            return None;
        }
        let a = self.entries.entry(key.clone()).or_default();
        if Self::live_failures(a, now) == 0 {
            a.failures = 0;
        }
        a.in_flight = a.live_in_flight(now);
        if a.failures.saturating_add(a.in_flight) >= LOCKOUT_THRESHOLD {
            return None;
        }
        a.in_flight = a.in_flight.saturating_add(1);
        a.flight_at = now;
        Some(AttemptTicket { key })
    }

    /// Settles a reserved attempt: a success clears the counter, a failure counts.
    pub fn settle(&mut self, ticket: AttemptTicket, ok: bool, now: u64) {
        let AttemptTicket { key } = ticket;
        let Some(a) = self.entries.get_mut(&key) else {
            return;
        };
        a.in_flight = a.in_flight.saturating_sub(1);
        if ok {
            a.failures = 0;
            if a.in_flight == 0 {
                self.entries.remove(&key);
            }
        } else {
            if Self::live_failures(a, now) == 0 {
                a.failures = 0;
            }
            a.failures = a.failures.saturating_add(1);
            a.last = now;
        }
    }

    /// Gives a reserved attempt back without counting it (the password was never checked,
    /// e.g. the server was busy or the request was dropped).
    pub fn cancel(&mut self, ticket: AttemptTicket) {
        let AttemptTicket { key } = ticket;
        if let Some(a) = self.entries.get_mut(&key) {
            a.in_flight = a.in_flight.saturating_sub(1);
            if a.in_flight == 0 && a.failures == 0 {
                self.entries.remove(&key);
            }
        }
    }

    /// Records a failed attempt that was not reserved (kept for callers without a ticket).
    pub fn failed(&mut self, username: &str, now: u64) {
        if let Some(t) = self.begin_unchecked(username, now) {
            self.settle(t, false, now);
        }
    }

    fn begin_unchecked(&mut self, username: &str, now: u64) -> Option<AttemptTicket> {
        if username.len() > MAX_USERNAME_BYTES {
            return None;
        }
        let key = username.to_lowercase();
        if !self.entries.contains_key(&key) && !self.make_room(now) {
            return None;
        }
        let a = self.entries.entry(key.clone()).or_default();
        a.in_flight = a.live_in_flight(now).saturating_add(1);
        a.flight_at = now;
        Some(AttemptTicket { key })
    }

    /// Clears the counter after a successful login.
    pub fn succeeded(&mut self, username: &str) {
        let key = username.to_lowercase();
        if let Some(a) = self.entries.get_mut(&key) {
            a.failures = 0;
            if a.in_flight == 0 {
                self.entries.remove(&key);
            }
        }
    }

    /// Names tracked (for tests and the bound).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` if no name is tracked.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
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
    /// Enter the test-result references of an approved change (PRD J5 step 4; ADR-0040).
    RecordTests,
    /// Create a release, generate its evidence pack and assign serial numbers (PRD J5, J6;
    /// ADR-0040).
    Release,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Self; 6] = [
        Self::Read,
        Self::Author,
        Self::Review,
        Self::Approve,
        Self::RecordTests,
        Self::Release,
    ];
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
        Permission::RecordTests => matches!(r, Role::SafetyReviewer | Role::SafetyApprover),
        Permission::Release => matches!(r, Role::ReleaseManager),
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

    /// M8 review F-02: attempts reserved before the hash count against the threshold.
    #[test]
    fn parallel_attempts_are_reserved_before_the_check() {
        let mut l = Lockout::new();
        let tickets: Vec<AttemptTicket> = (0..LOCKOUT_THRESHOLD)
            .map(|_| l.begin("bob", 10).unwrap())
            .collect();
        // The sixth parallel attempt is refused before its password is checked.
        assert!(l.begin("Bob", 10).is_none());
        assert!(l.locked("bob", 10));
        for t in tickets {
            l.settle(t, false, 11);
        }
        assert!(l.begin("bob", 12).is_none());
        // After the window, attempts are allowed again; a success clears the counter.
        let t = l.begin("bob", 11 + LOCKOUT_SECS).unwrap();
        l.settle(t, true, 11 + LOCKOUT_SECS);
        assert!(l.is_empty());
        // A cancelled attempt does not count.
        let t = l.begin("carol", 1).unwrap();
        l.cancel(t);
        assert!(l.is_empty());
    }

    /// ADR-0051: reservations of a process that stopped during the password check (saved in
    /// a store shared by several processes) stop counting after one lockout period, so they
    /// cannot lock a name for longer than a lockout would.
    #[test]
    fn a_reservation_that_is_never_settled_expires() {
        let mut l = Lockout::new();
        for _ in 0..LOCKOUT_THRESHOLD {
            let t = l.begin("bob", 100).unwrap();
            std::mem::forget(t);
        }
        assert!(l.locked("bob", 100 + LOCKOUT_SECS - 1));
        assert!(l.begin("bob", 100 + LOCKOUT_SECS - 1).is_none());
        assert!(!l.locked("bob", 100 + LOCKOUT_SECS));
        let t = l.begin("bob", 100 + LOCKOUT_SECS).unwrap();
        assert_eq!(l.entries()["bob"].in_flight, 1);
        l.settle(t, false, 100 + LOCKOUT_SECS);
        assert_eq!(l.entries()["bob"].failures, 1);
    }

    /// ADR-0051: what `entries` gives, `from_entries` restores (a store shared by several
    /// server processes saves and loads it); counting goes on from there.
    #[test]
    fn sessions_and_lockout_round_trip_through_their_entries() {
        let mut l = Lockout::new();
        for _ in 0..LOCKOUT_THRESHOLD - 1 {
            l.failed("bob", 10);
        }
        let t = l.begin("carol", 10).unwrap();
        let mut back = Lockout::from_entries(l.entries().clone());
        assert_eq!(back.entries(), l.entries());
        assert!(!back.locked("bob", 11));
        back.failed("Bob", 11);
        assert!(back.locked("bob", 11));
        back.settle(t, true, 12);
        assert!(!back.entries().contains_key("carol"));

        let mut s = SessionStore::new();
        let (token, session) = s.create("person-1", 50).unwrap();
        let mut back = SessionStore::from_entries(s.entries().clone());
        assert_eq!(back.entries(), s.entries());
        assert!(
            !back.entries().contains_key(&token),
            "keyed by hash, never by token"
        );
        assert!(back.entries().contains_key(&session_key(&token)));
        assert_eq!(back.get(&token, 60).unwrap().actor_id, "person-1");
        assert!(back.check_csrf(&token, &session.csrf_token));
    }

    /// M8 review F-04: names are capped, the table is bounded.
    #[test]
    fn lockout_table_is_bounded() {
        let mut l = Lockout::new();
        assert!(l.begin(&"x".repeat(MAX_USERNAME_BYTES + 1), 1).is_none());
        assert!(l.is_empty());
        for i in 0..MAX_LOCKOUT_ENTRIES + 50 {
            let t = l.begin(&format!("u{i}"), 1).unwrap();
            l.settle(t, false, 1);
        }
        assert_eq!(l.len(), MAX_LOCKOUT_ENTRIES);
        // Expired entries go first.
        let t = l.begin("late", 1 + LOCKOUT_SECS).unwrap();
        l.settle(t, false, 1 + LOCKOUT_SECS);
        assert!(l.len() <= MAX_LOCKOUT_ENTRIES);
        assert!(!l.locked("late", 2 + LOCKOUT_SECS));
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
        assert!(permits(&[Role::ReleaseManager], Release));
        assert!(!permits(
            &[Role::SafetyApprover, Role::Author, Role::Auditor],
            Release
        ));
        assert!(permits(&[Role::SafetyReviewer], RecordTests));
        assert!(!permits(&[Role::ReleaseManager, Role::Author], RecordTests));
        assert!(!permits(&[], Read));
        let m = matrix();
        assert_eq!(m.len(), Role::ALL.len());
        assert!(m.iter().all(|(_, ps)| ps.contains(&Read)));
    }

    #[test]
    fn link_proofs_are_single_use_and_short_lived() {
        let mut s = SessionStore::new();
        let (a, _) = s.create("person-1", 100).unwrap();
        let (b, _) = s.create("person-2", 100).unwrap();
        assert!(!s.take_link_proof(&a, 100, 300));
        assert!(s.set_link_proof(&a, 110));
        // Bound to the session that proved it.
        assert!(!s.take_link_proof(&b, 110, 300));
        assert!(s.take_link_proof(&a, 410, 300));
        assert!(!s.take_link_proof(&a, 410, 300));
        assert!(s.set_link_proof(&a, 500));
        assert!(!s.take_link_proof(&a, 801, 300));
        // Consumed even when too old.
        assert!(!s.take_link_proof(&a, 600, 300));
        assert!(!s.set_link_proof("no-such-token", 1));
        // An ended session holds no proof.
        assert!(s.set_link_proof(&a, 900));
        s.remove(&a);
        assert!(!s.take_link_proof(&a, 900, 300));
    }

    #[test]
    fn sso_sessions_and_reauthentication() {
        let mut s = SessionStore::new();
        let (a, sa) = s
            .create_with(
                "person-1",
                100,
                AuthMethod::Sso,
                Some(Hidden(Zeroizing::new("id-token".to_owned()))),
            )
            .unwrap();
        assert_eq!(sa.method, AuthMethod::Sso);
        assert_eq!(format!("{:?}", sa.id_token), "Some(<hidden>)");
        let (b, _) = s.create("person-2", 100).unwrap();
        assert_eq!(s.get(&b, 100).unwrap().method, AuthMethod::Password);
        let key = session_key(&a);
        // Another person's flow cannot mark this session.
        assert!(!s.set_reauth(&key, "person-2", 110, 110));
        assert!(!s.reauth_fresh(&a, 110, 300));
        assert!(s.set_reauth(&key, "person-1", 110, 120));
        assert!(s.reauth_fresh(&a, 410, 300));
        assert!(!s.reauth_fresh(&a, 411, 300));
        // Consumed by one approval attempt.
        assert!(s.take_reauth(&a, 200, 300));
        assert!(!s.take_reauth(&a, 200, 300));
        // A stale one is consumed and refused.
        assert!(s.set_reauth(&key, "person-1", 200, 200));
        assert!(!s.take_reauth(&a, 501, 300));
        assert!(!s.set_reauth("no-such-key", "person-1", 1, 1));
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
