//! `OpenID` Connect relying party for `lp-server` (ADR-0041, ADR-0011 option A, FR-081).
//!
//! - Authorization-code flow with PKCE S256, `state` (single use, bound to the starting
//!   browser) and `nonce` ([`OidcClient::begin`], [`OidcClient::take_flow`],
//!   [`OidcClient::finish`]).
//! - Discovery from `<issuer>/.well-known/openid-configuration` with an exact issuer check, or
//!   fully static endpoints and an optional local JWK set for air-gapped providers
//!   ([`SsoConfig`]).
//! - ID-token verification: asymmetric algorithms from an allow-list only (no `none`, no
//!   `HS*`), the key type must fit the algorithm, keys from the provider's JWK set (cached,
//!   refetched for an unknown key id at most once a minute) ([`jose`]); then `iss`, `aud`,
//!   `azp`, `exp`, `iat`, `nbf` with bounded clock skew, and `nonce` ([`claims`]).
//! - Re-authentication for approvals: `prompt=login` and `max_age=0`, then `auth_time` must be
//!   after the request and at most 5 minutes old ([`check_reauth`]).
//! - Network: only the issuer's `host:port` (plus configured extra hosts), only HTTPS with the
//!   system trust store or a configured CA file, a time limit per request and a 1 MiB response
//!   limit ([`http`]). No other outbound connection exists in the product (NFR-030).
//!
//! The crate reads no clock: callers pass the current time in seconds since the Unix epoch.
//! Design notes: `DESIGN_NOTES.md` (OIDC-01..).
#![forbid(unsafe_code)]

pub mod claims;
mod client;
pub mod config;
pub mod http;
pub mod jose;
pub mod url;

pub use client::{
    Begin, CACHE_TTL_SECS, FLOW_TTL_SECS, Flow, Identity, JWKS_MIN_REFRESH_SECS, MAX_FLOWS,
    Metadata, OidcClient, OidcError, Purpose, REAUTH_MAX_AGE_SECS, check_reauth, pem_certificates,
    pkce_challenge,
};
pub use config::{ClientAuth, Provisioning, SsoConfig, StaticEndpoints};
