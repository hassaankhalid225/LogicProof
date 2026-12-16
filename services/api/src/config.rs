//! Server configuration: one JSON file given with `--config` (no environment variables, no
//! defaults that open the server to the network).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Bind address; default loopback only (`127.0.0.1:8080`).
    #[serde(default = "default_bind")]
    pub bind: String,
    /// Data directory: `state.json`, `audit.log`, `objects/` (content-addressed results and
    /// records). Created if missing.
    pub data_dir: PathBuf,
    /// The only folder analyses may read from. Every path in an API request is relative to it;
    /// `..`, absolute paths and symbolic links are refused (`services/api/DESIGN_NOTES.md`
    /// API-06).
    pub input_root: PathBuf,
    /// Name shown in the UI for the input root (the absolute path is never sent to clients).
    #[serde(default = "default_root_label")]
    pub input_root_label: String,
    /// Ed25519 private key (PKCS#8 PEM, from `logicproof keygen`) that signs records. On Unix
    /// the file must not be readable by group or others.
    pub signing_key: PathBuf,
    /// Built web app (`apps/web/dist`) to serve from the same origin; none = API only.
    #[serde(default)]
    pub web_dist: Option<PathBuf>,
    /// The server is reached through TLS (a reverse proxy on the same host): cookies get the
    /// `Secure` attribute. A non-loopback bind address requires this.
    #[serde(default)]
    pub behind_tls: bool,
}

fn default_bind() -> String {
    crate::DEFAULT_BIND.to_owned()
}

fn default_root_label() -> String {
    "input root".to_owned()
}

impl Config {
    /// Reads and checks a configuration file. Relative paths are taken relative to the file's
    /// folder.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut c: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        for p in [&mut c.data_dir, &mut c.input_root, &mut c.signing_key] {
            if p.is_relative() {
                *p = base.join(&*p);
            }
        }
        if let Some(w) = &mut c.web_dist
            && w.is_relative()
        {
            *w = base.join(&*w);
        }
        c.check()?;
        Ok(c)
    }

    /// The bind address.
    ///
    /// # Errors
    /// The address does not parse.
    pub fn bind_addr(&self) -> Result<SocketAddr, String> {
        self.bind
            .parse()
            .map_err(|e| format!("bind {:?}: {e}", self.bind))
    }

    /// Checks the secure defaults: a non-loopback bind needs TLS in front.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check(&self) -> Result<(), String> {
        let addr = self.bind_addr()?;
        if !addr.ip().is_loopback() && !self.behind_tls {
            return Err(format!(
                "bind {addr} is not loopback: put a TLS reverse proxy in front and set \"behind_tls\": true (NFR-024)"
            ));
        }
        if self.input_root_label.trim().is_empty() || self.input_root_label.len() > 120 {
            return Err("input_root_label: 1 to 120 characters".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(bind: &str, tls: bool) -> Config {
        Config {
            bind: bind.to_owned(),
            data_dir: "d".into(),
            input_root: "i".into(),
            input_root_label: "inputs".to_owned(),
            signing_key: "k".into(),
            web_dist: None,
            behind_tls: tls,
        }
    }

    #[test]
    fn non_loopback_needs_tls() {
        assert!(cfg("127.0.0.1:8080", false).check().is_ok());
        assert!(cfg("[::1]:8080", false).check().is_ok());
        assert!(cfg("0.0.0.0:8080", false).check().is_err());
        assert!(cfg("0.0.0.0:8080", true).check().is_ok());
        assert!(cfg("nonsense", false).check().is_err());
    }

    #[test]
    fn unknown_fields_are_refused() {
        let r: Result<Config, _> = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","telemetry":true}"#,
        );
        assert!(r.is_err());
        let c: Config =
            serde_json::from_str(r#"{"data_dir":"d","input_root":"i","signing_key":"k"}"#).unwrap();
        assert_eq!(c.bind, crate::DEFAULT_BIND);
        assert!(!c.behind_tls);
    }
}
