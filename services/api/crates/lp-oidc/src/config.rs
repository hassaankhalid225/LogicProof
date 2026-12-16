//! The `sso` section of the server configuration file (ADR-0041). Secrets are never in it:
//! the client secret is read from a separate file with owner-only permissions.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::jose::Alg;
use crate::url::Url;

/// How the client authenticates at the token endpoint (OAuth 2.0 / OIDC registration names).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientAuth {
    /// HTTP Basic with the form-encoded client id and secret (RFC 6749 §2.3.1; the default).
    #[default]
    ClientSecretBasic,
    /// Client id and secret in the form body (RFC 6749 §2.3.1).
    ClientSecretPost,
    /// Public client: no secret; PKCE alone binds the code (RFC 7636).
    None,
}

/// What happens when someone signs in with an identity no account is linked to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provisioning {
    /// The sign-in is refused and recorded as a request; an administrator creates the account
    /// from it (the default).
    #[default]
    AdminApproval,
    /// An account without any role is created at the first sign-in; an administrator still
    /// grants every project role.
    JustInTime,
}

/// Endpoints given in the configuration instead of discovery (air-gapped identity providers
/// without, or with an unreachable, discovery document).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticEndpoints {
    /// The provider's authorization endpoint (the browser goes there).
    pub authorization_endpoint: String,
    /// The provider's token endpoint (the server posts the code there).
    pub token_endpoint: String,
    /// The provider's JWK set; not needed when `jwks_file` is set.
    #[serde(default)]
    pub jwks_uri: Option<String>,
    /// RP-initiated logout endpoint, if the provider has one.
    #[serde(default)]
    pub end_session_endpoint: Option<String>,
}

/// The `sso` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SsoConfig {
    /// Name on the sign-in button ("Sign in with …"), e.g. `Plant directory`.
    pub display_name: String,
    /// Issuer identifier, exactly as the provider writes it in `iss` (OIDC Discovery §4.3).
    pub issuer: String,
    /// Client id registered at the provider.
    pub client_id: String,
    /// File holding the client secret (one line). On Unix it must not be accessible by group
    /// or others. Not needed for `client_auth: "none"`.
    #[serde(default)]
    pub client_secret_file: Option<PathBuf>,
    /// Token endpoint authentication (`client_secret_basic`, `client_secret_post`, `none`).
    #[serde(default)]
    pub client_auth: ClientAuth,
    /// This server's callback, as registered at the provider:
    /// `https://<host>/api/v1/sso/callback` (`http://` only on a loopback host).
    pub redirect_uri: String,
    /// Endpoints given here instead of discovery. None: discovery from
    /// `<issuer>/.well-known/openid-configuration`.
    #[serde(default)]
    pub endpoints: Option<StaticEndpoints>,
    /// A local JWK set file used instead of `jwks_uri` (re-read when a key id is unknown).
    #[serde(default)]
    pub jwks_file: Option<PathBuf>,
    /// PEM file with the CA certificates that sign the provider's TLS certificate. When set,
    /// only these are trusted for SSO; when not, the system's trust store.
    #[serde(default)]
    pub ca_file: Option<PathBuf>,
    /// Signature algorithms accepted for ID tokens (asymmetric only). Default: RS256, PS256,
    /// ES256, `EdDSA`.
    #[serde(default = "default_algorithms")]
    pub algorithms: Vec<String>,
    /// More `host` or `host:port` names the provider's endpoints may use besides the issuer's.
    #[serde(default)]
    pub extra_hosts: Vec<String>,
    /// Clock skew tolerated for `exp`, `iat`, `nbf` and `auth_time` (seconds; default 60,
    /// at most 300).
    #[serde(default = "default_skew")]
    pub clock_skew_secs: u64,
    /// Scopes requested besides `openid`, e.g. `["profile", "email"]` for display names in the
    /// administrator's list of sign-in requests. Default: `["profile"]`.
    #[serde(default = "default_scopes")]
    pub extra_scopes: Vec<String>,
    /// Account provisioning for unlinked identities.
    #[serde(default)]
    pub provisioning: Provisioning,
    /// Where the provider sends the browser after logout (must be registered there).
    #[serde(default)]
    pub post_logout_redirect_uri: Option<String>,
    /// Time limit for each request to the provider (seconds; default 10, 1 to 60).
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

fn default_algorithms() -> Vec<String> {
    ["RS256", "PS256", "ES256", "EdDSA"]
        .map(str::to_owned)
        .to_vec()
}
const fn default_skew() -> u64 {
    60
}
fn default_scopes() -> Vec<String> {
    vec!["profile".to_owned()]
}
const fn default_timeout() -> u64 {
    10
}

fn printable(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_graphic())
}

impl SsoConfig {
    /// Relative paths become relative to `base` (the configuration file's folder).
    pub fn make_absolute(&mut self, base: &Path) {
        for p in [
            &mut self.client_secret_file,
            &mut self.jwks_file,
            &mut self.ca_file,
        ]
        .into_iter()
        .flatten()
        {
            if p.is_relative() {
                *p = base.join(&*p);
            }
        }
    }

    /// The accepted algorithms.
    ///
    /// # Errors
    /// An unknown or refused name (`none`, `HS*`).
    pub fn algorithms(&self) -> Result<Vec<Alg>, String> {
        let mut v = Vec::new();
        for a in &self.algorithms {
            let alg = Alg::parse(a).ok_or_else(|| {
                format!(
                    "sso.algorithms: {a:?} is not accepted (asymmetric algorithms only: {})",
                    Alg::ALL.map(Alg::as_str).join(", ")
                )
            })?;
            if !v.contains(&alg) {
                v.push(alg);
            }
        }
        if v.is_empty() {
            return Err("sso.algorithms: at least one algorithm".to_owned());
        }
        v.sort();
        Ok(v)
    }

    /// `extra_hosts` as `host:port` (443 when no port is given).
    ///
    /// # Errors
    /// A malformed entry.
    pub fn extra_authorities(&self) -> Result<Vec<String>, String> {
        self.extra_hosts
            .iter()
            .map(|h| {
                Url::https(&format!("https://{h}/"))
                    .map(|u| u.authority())
                    .map_err(|e| format!("sso.extra_hosts {h:?}: {e}"))
            })
            .collect()
    }

    /// Checks the section. `callback_path` is the server's callback route.
    ///
    /// # Errors
    /// A message naming the field.
    pub fn check(&self, callback_path: &str) -> Result<(), String> {
        let n = self.display_name.trim();
        if n.is_empty() || n.chars().count() > 60 || n.chars().any(char::is_control) {
            return Err("sso.display_name: 1 to 60 characters".to_owned());
        }
        Url::https(&self.issuer).map_err(|e| format!("sso.issuer: {e}"))?;
        if self.issuer.contains('?') {
            return Err("sso.issuer: no query".to_owned());
        }
        if !printable(&self.client_id, 256) {
            return Err("sso.client_id: 1 to 256 printable ASCII characters".to_owned());
        }
        match (self.client_auth, &self.client_secret_file) {
            (ClientAuth::None, Some(_)) => {
                return Err("sso.client_secret_file: not used with client_auth \"none\"".to_owned());
            }
            (ClientAuth::ClientSecretBasic | ClientAuth::ClientSecretPost, None) => {
                return Err("sso.client_secret_file: required for client_secret_basic and client_secret_post (or set client_auth to \"none\")".to_owned());
            }
            _ => {}
        }
        let r = Url::https_or_loopback_http(&self.redirect_uri)
            .map_err(|e| format!("sso.redirect_uri: {e}"))?;
        if r.path_query() != callback_path {
            return Err(format!(
                "sso.redirect_uri: the path must be {callback_path}"
            ));
        }
        if let Some(p) = &self.post_logout_redirect_uri {
            Url::https_or_loopback_http(p)
                .map_err(|e| format!("sso.post_logout_redirect_uri: {e}"))?;
        }
        if let Some(e) = &self.endpoints {
            Url::https(&e.authorization_endpoint)
                .map_err(|x| format!("sso.endpoints.authorization_endpoint: {x}"))?;
            Url::https(&e.token_endpoint)
                .map_err(|x| format!("sso.endpoints.token_endpoint: {x}"))?;
            if let Some(j) = &e.jwks_uri {
                Url::https(j).map_err(|x| format!("sso.endpoints.jwks_uri: {x}"))?;
            } else if self.jwks_file.is_none() {
                return Err("sso.endpoints.jwks_uri or sso.jwks_file: one is required".to_owned());
            }
            if let Some(j) = &e.end_session_endpoint {
                Url::https(j).map_err(|x| format!("sso.endpoints.end_session_endpoint: {x}"))?;
            }
        }
        self.algorithms()?;
        self.extra_authorities()?;
        if self.clock_skew_secs > crate::claims::MAX_CLOCK_SKEW_SECS {
            return Err("sso.clock_skew_secs: at most 300".to_owned());
        }
        if !(1..=60).contains(&self.timeout_secs) {
            return Err("sso.timeout_secs: 1 to 60".to_owned());
        }
        if self.extra_scopes.len() > 16
            || self
                .extra_scopes
                .iter()
                .any(|s| !printable(s, 64) || s.contains('"') || s.contains('\\') || s == "openid")
        {
            return Err(
                "sso.extra_scopes: at most 16 scope tokens (openid is always sent)".to_owned(),
            );
        }
        Ok(())
    }
}

/// Reads a secret file: on Unix the file must not be accessible by group or others; the value
/// is the first line, without the line end. The value is never logged.
///
/// # Errors
/// A message naming the file and the problem (never the content).
pub fn read_secret_file(path: &Path) -> Result<zeroize::Zeroizing<String>, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mode = m.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{}: client secret file is accessible by other users (mode {mode:o}); run `chmod 600` on it",
                path.display()
            ));
        }
    }
    let raw = zeroize::Zeroizing::new(
        std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?,
    );
    if raw.len() > 4096 {
        return Err(format!(
            "{}: client secret file larger than 4 KiB",
            path.display()
        ));
    }
    let text = std::str::from_utf8(&raw)
        .map_err(|_| format!("{}: client secret file is not UTF-8", path.display()))?;
    let line = text.lines().next().unwrap_or("").trim_end_matches('\r');
    if line.is_empty() || line.chars().any(char::is_control) {
        return Err(format!(
            "{}: client secret file must hold the secret on its first line",
            path.display()
        ));
    }
    Ok(zeroize::Zeroizing::new(line.to_owned()))
}

#[cfg(test)]
#[allow(
    clippy::type_complexity,
    clippy::semicolon_if_nothing_returned,
    reason = "tests"
)]
mod tests {
    use super::*;

    const CB: &str = "/api/v1/sso/callback";

    fn cfg() -> SsoConfig {
        serde_json::from_value(serde_json::json!({
            "display_name": "Plant directory",
            "issuer": "https://idp.example/realms/plant",
            "client_id": "logicproof",
            "client_secret_file": "secret",
            "redirect_uri": "https://logicproof.example/api/v1/sso/callback"
        }))
        .unwrap()
    }

    #[test]
    fn defaults_and_check() {
        let c = cfg();
        assert_eq!(c.client_auth, ClientAuth::ClientSecretBasic);
        assert_eq!(c.provisioning, Provisioning::AdminApproval);
        assert_eq!(c.clock_skew_secs, 60);
        assert_eq!(
            c.algorithms().unwrap(),
            vec![Alg::Rs256, Alg::Ps256, Alg::Es256, Alg::EdDsa]
        );
        c.check(CB).unwrap();
    }

    #[test]
    fn refusals() {
        let bad: Vec<Box<dyn Fn(&mut SsoConfig)>> = vec![
            Box::new(|c| c.display_name = String::new()),
            Box::new(|c| c.issuer = "http://idp.example".to_owned()),
            Box::new(|c| c.client_id = "a b".to_owned()),
            Box::new(|c| c.client_secret_file = None),
            Box::new(|c| c.client_auth = ClientAuth::None),
            Box::new(|c| c.redirect_uri = "https://logicproof.example/other".to_owned()),
            Box::new(|c| {
                c.redirect_uri = "http://logicproof.example/api/v1/sso/callback".to_owned()
            }),
            Box::new(|c| c.algorithms = vec!["HS256".to_owned()]),
            Box::new(|c| c.algorithms = vec!["none".to_owned()]),
            Box::new(|c| c.algorithms = Vec::new()),
            Box::new(|c| c.clock_skew_secs = 301),
            Box::new(|c| c.timeout_secs = 0),
            Box::new(|c| c.extra_scopes = vec!["openid".to_owned()]),
            Box::new(|c| c.extra_hosts = vec!["user@x".to_owned()]),
            Box::new(|c| {
                c.endpoints = Some(StaticEndpoints {
                    authorization_endpoint: "https://idp.example/auth".to_owned(),
                    token_endpoint: "https://idp.example/token".to_owned(),
                    jwks_uri: None,
                    end_session_endpoint: None,
                });
            }),
        ];
        for (i, f) in bad.iter().enumerate() {
            let mut c = cfg();
            f(&mut c);
            assert!(c.check(CB).is_err(), "case {i}");
        }
        let r: Result<SsoConfig, _> = serde_json::from_value(serde_json::json!({
            "display_name": "x", "issuer": "https://i.example", "client_id": "c",
            "redirect_uri": "https://l.example/api/v1/sso/callback", "client_secret": "inline"
        }));
        assert!(r.is_err(), "an inline secret is not a field");
        let mut c = cfg();
        c.client_auth = ClientAuth::None;
        c.client_secret_file = None;
        c.redirect_uri = "http://127.0.0.1:8080/api/v1/sso/callback".to_owned();
        c.check(CB).unwrap();
    }

    #[test]
    fn secret_file_rules() {
        let dir = std::env::temp_dir().join(format!("lp-oidc-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s");
        std::fs::write(&p, "s3cr3t value\nignored\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            let e = read_secret_file(&p).unwrap_err();
            assert!(e.contains("chmod 600") && !e.contains("s3cr3t"), "{e}");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(read_secret_file(&p).unwrap().as_str(), "s3cr3t value");
        std::fs::write(&p, "\n").unwrap();
        assert!(read_secret_file(&p).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
