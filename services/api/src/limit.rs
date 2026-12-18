//! Request limits for the anonymous single sign-on routes (ADR-0056 §1; internal review
//! OIDC-R-09 and the residual of OIDC-R-02).
//!
//! `GET /api/v1/sso/login` and `GET /api/v1/sso/callback` need no session. Without a limit a
//! script could fill the relying party's flow table (`lp_oidc::MAX_FLOWS`) and push out other
//! people's pending sign-ins, and write a log line per forged callback. Two token buckets
//! guard each route:
//!
//! - **per source** (the client address; IPv6 by its /64 prefix, because one host usually
//!   holds a whole /64): a person signing in needs one or two requests a minute;
//! - **global** (all sources of this process): bounds what many sources can do together. For
//!   sign-in starts the global bucket is sized so that the flows started within one flow
//!   lifetime (`lp_oidc::FLOW_TTL_SECS`) always fit in the flow table
//!   ([`SsoLimits::check_config`]): pending flows are then never evicted, whoever floods.
//!
//! Everything is integer arithmetic on the server clock (whole seconds), so the same requests
//! at the same times give the same answers. Memory is bounded: at most [`MAX_SOURCES`] source
//! entries per route; when the table is full, entries whose bucket has refilled (they carry no
//! information) are dropped first, and sources that still find no room share one overflow
//! bucket with the per-source limits.
//!
//! The state is per server process. With several processes on one PostgreSQL store
//! (ADR-0051) each keeps its own buckets: the flow table they protect is per process as well
//! (a sign-in must come back to the process that started it), so the "never evicted" bound
//! holds for each process; the allowance a source gets grows with the number of processes it
//! can reach, which is a small, known factor.

use std::collections::BTreeMap;
use std::net::IpAddr;

use serde::Deserialize;

/// Source entries kept per route at most.
pub const MAX_SOURCES: usize = 4096;

/// One bucket's size and refill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    /// Requests allowed at once (bucket size), 1 to 100 000.
    pub burst: u32,
    /// Requests per minute in the long run (refill), 1 to 600 000.
    pub per_minute: u32,
}

impl Rate {
    fn check(self, what: &str) -> Result<(), String> {
        if !(1..=100_000).contains(&self.burst) {
            return Err(format!("{what}.burst: 1 to 100000"));
        }
        if !(1..=600_000).contains(&self.per_minute) {
            return Err(format!("{what}.per_minute: 1 to 600000"));
        }
        Ok(())
    }

    /// Bucket size in [`COST`] units.
    fn capacity(self) -> u64 {
        u64::from(self.burst) * COST
    }

    /// Refill per second in [`COST`] units (exact: `per_minute / 60` requests).
    fn refill(self) -> u64 {
        u64::from(self.per_minute) * (COST / 60)
    }

    /// The most requests this rate lets through in any `secs` seconds.
    pub fn most_in(self, secs: u64) -> u64 {
        u64::from(self.burst) + u64::from(self.per_minute) * secs / 60
    }
}

/// One request in bucket units: 1/60 000 of a request per unit, so that any per-minute rate
/// refills a whole number of units per second (no rounding drift).
const COST: u64 = 60_000;

/// The `rate_limit` section of the server configuration (ADR-0056 §1). Every field has a
/// default; the section can be left out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateLimitConfig {
    /// `GET /api/v1/sso/login` per client address (default 10 at once, 10 per minute).
    #[serde(default = "default_source")]
    pub sso_start_per_source: Rate,
    /// `GET /api/v1/sso/login` for all clients of this process together (default 300 at once,
    /// 600 per minute). Must keep `burst + per_minute × 10` below the flow table size.
    #[serde(default = "default_global")]
    pub sso_start_global: Rate,
    /// `GET /api/v1/sso/callback` per client address (default 10 at once, 10 per minute).
    #[serde(default = "default_source")]
    pub sso_callback_per_source: Rate,
    /// `GET /api/v1/sso/callback` for all clients of this process together (default 300 at
    /// once, 600 per minute).
    #[serde(default = "default_global")]
    pub sso_callback_global: Rate,
    /// Addresses of reverse proxies in front of lp-server (exact IP addresses). For a request
    /// from one of them the client address is the right-most `X-Forwarded-For` entry that is
    /// not itself a listed proxy. Empty (default): `X-Forwarded-For` is ignored and every
    /// request counts for the address that connected; behind a proxy all clients then share
    /// one per-source bucket.
    #[serde(default)]
    pub trusted_proxies: Vec<IpAddr>,
}

const fn default_source() -> Rate {
    Rate {
        burst: 10,
        per_minute: 10,
    }
}

const fn default_global() -> Rate {
    Rate {
        burst: 300,
        per_minute: 600,
    }
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            sso_start_per_source: default_source(),
            sso_start_global: default_global(),
            sso_callback_per_source: default_source(),
            sso_callback_global: default_global(),
            trusted_proxies: Vec::new(),
        }
    }
}

impl RateLimitConfig {
    /// Checks the ranges and that the sign-in start limit keeps the flow table from filling.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check(&self) -> Result<(), String> {
        self.sso_start_per_source
            .check("rate_limit.sso_start_per_source")?;
        self.sso_start_global.check("rate_limit.sso_start_global")?;
        self.sso_callback_per_source
            .check("rate_limit.sso_callback_per_source")?;
        self.sso_callback_global
            .check("rate_limit.sso_callback_global")?;
        let most = self.sso_start_global.most_in(lp_oidc::FLOW_TTL_SECS);
        if most >= u64::try_from(lp_oidc::MAX_FLOWS).unwrap_or(u64::MAX) {
            return Err(format!(
                "rate_limit.sso_start_global lets {most} sign-ins start within the {} s a sign-in may take; keep burst + per_minute × {} below {} so that pending sign-ins are never pushed out",
                lp_oidc::FLOW_TTL_SECS,
                lp_oidc::FLOW_TTL_SECS / 60,
                lp_oidc::MAX_FLOWS
            ));
        }
        if self.trusted_proxies.len() > 64 {
            return Err("rate_limit.trusted_proxies: at most 64 addresses".to_owned());
        }
        Ok(())
    }
}

/// A token bucket in [`COST`] units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bucket {
    level: u64,
    at: u64,
}

impl Bucket {
    fn full(rate: Rate, now: u64) -> Self {
        Self {
            level: rate.capacity(),
            at: now,
        }
    }

    /// The level at `now` (a clock that goes back refills nothing).
    fn level_at(self, rate: Rate, now: u64) -> u64 {
        let dt = now.saturating_sub(self.at);
        self.level
            .saturating_add(dt.saturating_mul(rate.refill()))
            .min(rate.capacity())
    }

    /// Seconds until one request is allowed (0: now).
    fn wait(self, rate: Rate, now: u64) -> u64 {
        let l = self.level_at(rate, now);
        if l >= COST {
            0
        } else {
            (COST - l).div_ceil(rate.refill()).max(1)
        }
    }

    fn take(&mut self, rate: Rate, now: u64) {
        self.level = self.level_at(rate, now).saturating_sub(COST);
        self.at = self.at.max(now);
    }
}

/// Who a request counts for: an IPv4 address, an IPv6 /64 prefix, or "unknown" (no address,
/// which only happens in in-process tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// No client address.
    Unknown,
    /// IPv4 (also IPv4-mapped IPv6).
    V4(u32),
    /// The first 64 bits of an IPv6 address.
    V6(u64),
}

impl Source {
    /// The source of a client address.
    pub fn of(ip: IpAddr) -> Self {
        match ip {
            IpAddr::V4(a) => Self::V4(u32::from(a)),
            IpAddr::V6(a) => match a.to_ipv4_mapped() {
                Some(v4) => Self::V4(u32::from(v4)),
                None => Self::V6(u64::try_from(u128::from(a) >> 64).unwrap_or(u64::MAX)),
            },
        }
    }
}

/// The client address of a request: the peer, or behind a listed proxy the right-most
/// `X-Forwarded-For` entry that is not a listed proxy. A malformed header falls back to the
/// peer (a proxy that appends the real address always writes a valid last entry).
pub fn client_address(
    peer: Option<IpAddr>,
    forwarded_for: &[&str],
    trusted: &[IpAddr],
) -> Option<IpAddr> {
    // A dual-stack listener (`bind` `[::]:…`) reports IPv4 peers as IPv4-mapped IPv6
    // addresses: compare canonical forms so that a listed `127.0.0.1` still matches.
    let peer = peer?.to_canonical();
    let listed = |ip: IpAddr| trusted.iter().any(|t| t.to_canonical() == ip);
    if !listed(peer) {
        return Some(peer);
    }
    let entries: Vec<&str> = forwarded_for
        .iter()
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .collect();
    for e in entries.iter().rev() {
        match e.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
            Ok(ip) if listed(ip) => {}
            Ok(ip) => return Some(ip),
            Err(_) => return Some(peer),
        }
    }
    Some(peer)
}

/// Whether a connection to a listener bound to `bind` can come from `peer` (both canonical):
/// a loopback listener only from loopback addresses of its family (IPv4 `127.0.0.0/8`, IPv6
/// `::1`); a listener on one other address never from loopback; an IPv4 wildcard only from
/// IPv4; an IPv6 wildcard (dual-stack) from anywhere.
fn can_connect(bind: IpAddr, peer: IpAddr) -> bool {
    if bind.is_unspecified() {
        return bind.is_ipv6() || peer.is_ipv4();
    }
    if bind.is_loopback() {
        return peer.is_loopback() && bind.is_ipv4() == peer.is_ipv4();
    }
    !peer.is_loopback()
}

/// Start-up warnings about how the single sign-on rate limits see client addresses
/// (ADR-0062, ADR-0056 open question Q-56-1). Nothing is refused; each warning is one log
/// line naming the configuration keys. Only with single sign-on configured (`sso`): nothing
/// else uses the client address, so the warnings would be noise on every other site.
///
/// 1. `trusted_proxies` is empty although a reverse proxy is in front (`behind_tls`, which a
///    non-loopback `bind` requires): every request then counts for the proxy's address, and
///    all clients share one per-source bucket.
/// 2. `trusted_proxies` lists an address that can never connect to the bind address (for
///    example `192.0.2.10` with a loopback `bind`): the entry has no effect. A loopback
///    proxy listed with a loopback `bind` (nginx on the same host) is the documented set-up
///    and is not warned about.
pub fn address_warnings(
    bind: std::net::SocketAddr,
    behind_tls: bool,
    sso: bool,
    c: &RateLimitConfig,
) -> Vec<String> {
    let mut out = Vec::new();
    if !sso {
        return out;
    }
    let ip = bind.ip().to_canonical();
    if c.trusted_proxies.is_empty() && (behind_tls || !ip.is_loopback()) {
        let r = c.sso_start_per_source;
        out.push(format!(
            "warning: rate_limit.trusted_proxies is empty although a reverse proxy is in front (behind_tls: {behind_tls}, bind {bind}): the single sign-on rate limits count the TCP peer address, so every client behind the proxy shares one bucket (rate_limit.sso_start_per_source: {} at once, {} per minute); list the proxy's address in rate_limit.trusted_proxies (ADR-0062)",
            r.burst, r.per_minute
        ));
    }
    let unreachable: Vec<String> = c
        .trusted_proxies
        .iter()
        .map(IpAddr::to_canonical)
        .filter(|t| !can_connect(ip, *t))
        .map(|t| t.to_string())
        .collect();
    if !unreachable.is_empty() {
        out.push(format!(
            "warning: rate_limit.trusted_proxies lists {} that cannot connect to bind {bind}; those entries have no effect (list the address the proxy connects from, ADR-0062)",
            unreachable.join(", ")
        ));
    }
    out
}

/// Which bucket refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// This client address (or the overflow bucket of addresses without room).
    Source,
    /// All clients of this process.
    Global,
}

/// The answer for one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Go ahead (one request was taken from both buckets).
    Allowed,
    /// Refused; nothing was taken. `retry_after` is in whole seconds, at least 1.
    Refused {
        /// Seconds after which a retry from this source can succeed.
        retry_after: u64,
        /// The bucket that was empty.
        scope: Scope,
    },
}

/// The buckets of one route.
#[derive(Debug)]
pub struct Limiter {
    per_source: Rate,
    global: Rate,
    sources: BTreeMap<Source, Bucket>,
    overflow: Option<Bucket>,
    all: Option<Bucket>,
}

impl Limiter {
    /// Empty buckets for these rates (every bucket starts full).
    pub const fn new(per_source: Rate, global: Rate) -> Self {
        Self {
            per_source,
            global,
            sources: BTreeMap::new(),
            overflow: None,
            all: None,
        }
    }

    /// Decides one request from `source` at `now` and, if allowed, takes it from the source's
    /// bucket and the global one. A refused request takes nothing, so a refused flood does not
    /// lengthen its own wait.
    pub fn check(&mut self, source: Source, now: u64) -> Verdict {
        enum Slot {
            Held,
            New,
            Overflow,
        }
        let slot = if self.sources.contains_key(&source) {
            Slot::Held
        } else if self.sources.len() < MAX_SOURCES || self.make_room(now) {
            Slot::New
        } else {
            Slot::Overflow
        };
        let fresh = Bucket::full(self.per_source, now);
        let mine = match slot {
            Slot::Held => self.sources.get(&source).copied().unwrap_or(fresh),
            Slot::New => fresh,
            Slot::Overflow => self.overflow.unwrap_or(fresh),
        };
        let global = self.all.unwrap_or_else(|| Bucket::full(self.global, now));
        let wait_source = mine.wait(self.per_source, now);
        let wait_global = global.wait(self.global, now);
        if wait_source > 0 || wait_global > 0 {
            let scope = if wait_source >= wait_global {
                Scope::Source
            } else {
                Scope::Global
            };
            return Verdict::Refused {
                retry_after: wait_source.max(wait_global),
                scope,
            };
        }
        let mut g = global;
        g.take(self.global, now);
        self.all = Some(g);
        let mut m = mine;
        m.take(self.per_source, now);
        match slot {
            Slot::Held | Slot::New => {
                self.sources.insert(source, m);
            }
            Slot::Overflow => self.overflow = Some(m),
        }
        Verdict::Allowed
    }

    /// Drops the entries whose bucket is full again (they are the same as a new entry);
    /// `true` if that made room.
    fn make_room(&mut self, now: u64) -> bool {
        let rate = self.per_source;
        self.sources
            .retain(|_, b| b.level_at(rate, now) < rate.capacity());
        self.sources.len() < MAX_SOURCES
    }

    /// Source entries held (tests, bounds).
    pub fn sources_held(&self) -> usize {
        self.sources.len()
    }
}

/// The limits of the anonymous single sign-on routes of one server process.
#[derive(Debug)]
pub struct SsoLimits {
    /// `GET /api/v1/sso/login`.
    pub start: Limiter,
    /// `GET /api/v1/sso/callback`.
    pub callback: Limiter,
    refused_since_log: u64,
    last_log: Option<u64>,
}

impl SsoLimits {
    /// Limits from the configuration.
    pub const fn new(c: &RateLimitConfig) -> Self {
        Self {
            start: Limiter::new(c.sso_start_per_source, c.sso_start_global),
            callback: Limiter::new(c.sso_callback_per_source, c.sso_callback_global),
            refused_since_log: 0,
            last_log: None,
        }
    }

    /// Counts a refusal; returns a log line at most once a minute (so a flood does not flood
    /// the server log either).
    pub fn note_refusal(&mut self, route: &str, scope: Scope, now: u64) -> Option<String> {
        self.refused_since_log = self.refused_since_log.saturating_add(1);
        if self.last_log.is_some_and(|t| now.saturating_sub(t) < 60) {
            return None;
        }
        let n = std::mem::take(&mut self.refused_since_log);
        self.last_log = Some(now);
        let which = match scope {
            Scope::Source => "one client address",
            Scope::Global => "all clients together",
        };
        Some(format!(
            "single sign-on rate limit: {n} request(s) refused since the last note (latest: {route}, limit of {which}; ADR-0056)"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: Rate = Rate {
        burst: 3,
        per_minute: 6,
    };
    const ALL: Rate = Rate {
        burst: 5,
        per_minute: 60,
    };

    fn v4(n: u32) -> Source {
        Source::V4(n)
    }

    #[test]
    fn a_source_gets_its_burst_then_waits_for_the_refill() {
        let mut l = Limiter::new(SRC, ALL);
        for _ in 0..3 {
            assert_eq!(l.check(v4(1), 100), Verdict::Allowed);
        }
        // 6 per minute: one every 10 s.
        assert_eq!(
            l.check(v4(1), 100),
            Verdict::Refused {
                retry_after: 10,
                scope: Scope::Source
            }
        );
        // A refused request takes nothing: the wait shrinks with time only.
        assert_eq!(
            l.check(v4(1), 104),
            Verdict::Refused {
                retry_after: 6,
                scope: Scope::Source
            }
        );
        assert_eq!(l.check(v4(1), 110), Verdict::Allowed);
        // Another source is not affected.
        assert_eq!(l.check(v4(2), 110), Verdict::Allowed);
    }

    #[test]
    fn the_global_bucket_bounds_many_sources_together() {
        let mut l = Limiter::new(SRC, ALL);
        for n in 0..5 {
            assert_eq!(l.check(v4(n), 0), Verdict::Allowed);
        }
        assert_eq!(
            l.check(v4(99), 0),
            Verdict::Refused {
                retry_after: 1,
                scope: Scope::Global
            }
        );
        // 60 per minute: one more each second.
        assert_eq!(l.check(v4(99), 1), Verdict::Allowed);
        assert!(matches!(l.check(v4(98), 1), Verdict::Refused { .. }));
    }

    #[test]
    fn the_source_table_stays_bounded() {
        let big = Rate {
            burst: 100_000,
            per_minute: 600_000,
        };
        let max = u32::try_from(MAX_SOURCES).unwrap();
        let mut l = Limiter::new(SRC, big);
        for n in 0..max {
            assert_eq!(l.check(v4(n), 0), Verdict::Allowed, "{n}");
        }
        assert_eq!(l.sources_held(), MAX_SOURCES);
        // Every held entry is in use: further sources share one overflow bucket of the
        // per-source size (3 at once).
        for n in max..max + 3 {
            assert_eq!(l.check(v4(n), 0), Verdict::Allowed, "{n}");
        }
        assert!(matches!(
            l.check(v4(max + 3), 0),
            Verdict::Refused {
                scope: Scope::Source,
                ..
            }
        ));
        assert_eq!(l.sources_held(), MAX_SOURCES);
        // Once the held entries have refilled (10 s at 6 per minute) they are dropped to make
        // room: a new source gets its own bucket again.
        assert_eq!(l.check(v4(max + 3), 10), Verdict::Allowed);
        assert_eq!(l.sources_held(), 1);
    }

    #[test]
    fn same_requests_same_answers() {
        let run = || {
            let mut l = Limiter::new(SRC, ALL);
            (0..200u64)
                .map(|i| l.check(v4(u32::try_from(i % 7).unwrap()), i / 3))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn ipv6_counts_per_64_prefix_and_mapped_v4_as_v4() {
        let src = |t: &str| Source::of(t.parse::<IpAddr>().unwrap());
        assert_eq!(src("2001:db8:1:2::1"), src("2001:db8:1:2:ffff::9"));
        assert_ne!(src("2001:db8:1:2::1"), src("2001:db8:1:3::1"));
        assert_eq!(src("::ffff:192.0.2.7"), src("192.0.2.7"));
    }

    #[test]
    fn forwarded_for_is_read_only_from_listed_proxies() {
        let proxy: IpAddr = "127.0.0.1".parse().unwrap();
        let inner: IpAddr = "10.0.0.2".parse().unwrap();
        let client: IpAddr = "192.0.2.10".parse().unwrap();
        let other: IpAddr = "198.51.100.1".parse().unwrap();
        // Not a listed proxy: the header is ignored (anyone can send it).
        assert_eq!(
            client_address(Some(client), &["203.0.113.5"], &[proxy]),
            Some(client)
        );
        // From the proxy: the right-most entry that is not a listed proxy.
        assert_eq!(
            client_address(
                Some(proxy),
                &["203.0.113.5, 192.0.2.10", "10.0.0.2"],
                &[proxy, inner]
            ),
            Some(client)
        );
        // A forged left part does not matter; a malformed entry falls back to the peer.
        assert_eq!(
            client_address(Some(proxy), &["junk, 198.51.100.1"], &[proxy]),
            Some(other)
        );
        assert_eq!(
            client_address(Some(proxy), &["198.51.100.1, junk"], &[proxy]),
            Some(proxy)
        );
        assert_eq!(client_address(Some(proxy), &[], &[proxy]), Some(proxy));
        assert_eq!(client_address(None, &[], &[proxy]), None);
    }

    #[test]
    fn mapped_ipv4_peers_match_listed_proxies() {
        // A dual-stack listener reports the IPv4 proxy as ::ffff:127.0.0.1.
        let mapped: IpAddr = "::ffff:127.0.0.1".parse().unwrap();
        let proxy: IpAddr = "127.0.0.1".parse().unwrap();
        let client: IpAddr = "192.0.2.10".parse().unwrap();
        assert_eq!(
            client_address(Some(mapped), &["192.0.2.10"], &[proxy]),
            Some(client)
        );
        // And the other way round: a mapped entry in the list matches an IPv4 peer.
        assert_eq!(
            client_address(Some(proxy), &["::ffff:192.0.2.10"], &[mapped]),
            Some(client)
        );
        // Without the proxy listed the mapped peer counts as its IPv4 address.
        assert_eq!(
            client_address(Some(mapped), &["192.0.2.10"], &[]),
            Some(proxy)
        );
    }

    fn cfg(proxies: &[&str]) -> RateLimitConfig {
        RateLimitConfig {
            trusted_proxies: proxies.iter().map(|p| p.parse().unwrap()).collect(),
            ..RateLimitConfig::default()
        }
    }

    #[test]
    fn no_proxy_listed_behind_a_proxy_is_warned_about() {
        let addr = |s: &str| s.parse::<std::net::SocketAddr>().unwrap();
        // Non-loopback bind (needs behind_tls) and loopback bind behind a local TLS proxy.
        for (bind, tls) in [
            ("0.0.0.0:8080", true),
            ("192.0.2.5:8080", true),
            ("127.0.0.1:8080", true),
        ] {
            let w = address_warnings(addr(bind), tls, true, &cfg(&[]));
            assert_eq!(w.len(), 1, "{bind}: {w:?}");
            let line = &w[0];
            assert!(!line.contains('\n'), "one line: {line}");
            for key in [
                "rate_limit.trusted_proxies",
                "behind_tls",
                "rate_limit.sso_start_per_source",
                bind,
            ] {
                assert!(line.contains(key), "{key} missing: {line}");
            }
        }
        // A non-loopback bind is warned about even without behind_tls (Config::check refuses
        // that combination, but the rule does not depend on it).
        assert_eq!(
            address_warnings(addr("192.0.2.5:8080"), false, true, &cfg(&[])).len(),
            1
        );
        // Loopback without a proxy (a single workstation): nothing to warn about.
        assert!(address_warnings(addr("127.0.0.1:8080"), false, true, &cfg(&[])).is_empty());
        assert!(address_warnings(addr("[::1]:8080"), false, true, &cfg(&[])).is_empty());
        // Without single sign-on nothing uses the client address.
        assert!(address_warnings(addr("0.0.0.0:8080"), true, false, &cfg(&[])).is_empty());
        assert!(
            address_warnings(addr("127.0.0.1:8080"), true, false, &cfg(&["192.0.2.10"])).is_empty()
        );
    }

    #[test]
    fn listed_proxies_that_cannot_connect_are_warned_about() {
        let addr = |s: &str| s.parse::<std::net::SocketAddr>().unwrap();
        let warn =
            |bind: &str, proxies: &[&str]| address_warnings(addr(bind), true, true, &cfg(proxies));
        // The documented set-ups: no warning.
        assert!(warn("127.0.0.1:8080", &["127.0.0.1"]).is_empty());
        assert!(warn("127.0.0.1:8080", &["::ffff:127.0.0.1"]).is_empty());
        assert!(warn("[::1]:8080", &["::1"]).is_empty());
        assert!(warn("192.0.2.5:8080", &["192.0.2.10"]).is_empty());
        assert!(warn("0.0.0.0:8080", &["192.0.2.10", "127.0.0.1"]).is_empty());
        assert!(warn("[::]:8080", &["192.0.2.10", "::1", "2001:db8::1"]).is_empty());
        // Entries that can never be the peer.
        let w = warn("127.0.0.1:8080", &["127.0.0.1", "192.0.2.10"]);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].contains("192.0.2.10") && !w[0].contains("127.0.0.1,"),
            "{w:?}"
        );
        assert!(
            w[0].contains("rate_limit.trusted_proxies") && w[0].contains("bind 127.0.0.1:8080")
        );
        assert_eq!(warn("127.0.0.1:8080", &["::1"]).len(), 1);
        assert_eq!(warn("[::1]:8080", &["127.0.0.1"]).len(), 1);
        assert_eq!(warn("192.0.2.5:8080", &["127.0.0.1"]).len(), 1);
        assert_eq!(warn("0.0.0.0:8080", &["2001:db8::1"]).len(), 1);
    }

    /// The default sign-in start limit keeps the flow table from filling within one flow
    /// lifetime, so no pending sign-in is ever pushed out (OIDC-R-02 residual).
    #[test]
    fn the_default_start_limit_fits_the_flow_table() {
        let c = RateLimitConfig::default();
        assert!(c.check().is_ok());
        let most = c.sso_start_global.most_in(lp_oidc::FLOW_TTL_SECS);
        assert_eq!(most, 300 + 6000);
        assert!(most < u64::try_from(lp_oidc::MAX_FLOWS).unwrap());
        let too_much = RateLimitConfig {
            sso_start_global: Rate {
                burst: 1000,
                per_minute: 1000,
            },
            ..RateLimitConfig::default()
        };
        let e = too_much.check().unwrap_err();
        assert!(e.contains("never pushed out"), "{e}");
    }

    #[test]
    fn refusals_are_logged_at_most_once_a_minute() {
        let mut s = SsoLimits::new(&RateLimitConfig::default());
        let first = s
            .note_refusal("/api/v1/sso/login", Scope::Source, 0)
            .unwrap();
        assert!(first.contains("1 request(s)"), "{first}");
        for t in 1..60 {
            assert!(
                s.note_refusal("/api/v1/sso/login", Scope::Source, t)
                    .is_none()
            );
        }
        let next = s
            .note_refusal("/api/v1/sso/callback", Scope::Global, 60)
            .unwrap();
        assert!(
            next.contains("60 request(s)") && next.contains("all clients"),
            "{next}"
        );
    }
}
