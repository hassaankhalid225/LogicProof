# ADR-0012: Packaging, offline installer and update channel

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-070, F-072, F-075; FR-083, FR-084; NFR-026, NFR-031, NFR-090, NFR-100; ARCHITECTURE §7, §20

## Context

- On-prem single-node install, offline bundle, < 30 minutes on a clean Linux host with no internet (FR-083).
- Signed releases and offline updates verified before install (NFR-026).
- CRA: SBOM per release, security updates for a stated support period (NFR-090).
- v0.5 pilots need only a CLI binary (F-070 note).
- No vendor DLLs or XSDs in any build or bundle (POLICIES §5.1).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. OCI images + Compose file + signed tarball bundle; static CLI binaries** | Works with Docker and Podman; images are the same for Kubernetes; customer IT knows containers; tarball moves on any media | Needs a container runtime on the host |
| B. Native OS packages (RPM/DEB, MSI) | No container runtime | Many distro variants to test; PostgreSQL install and upgrades become our problem |
| C. Virtual appliance (OVA) | Everything included | Large images; OS patching becomes our responsibility; harder to audit |
| D. Kubernetes-only (Helm) | Scales | Most machine builders' IT has no cluster (ASSUMPTION; confirm in interviews) |

## Decision

- **Server:** OCI images (`lp-server`, `lp-analyzer`, official PostgreSQL repackaged unchanged) + `compose.yaml` + `install.sh`, delivered as a **signed offline bundle** (ARCHITECTURE §7.2). Supported runtimes: Docker Engine with Compose v2; Podman with a Compose provider (exact matrix fixed at M8).
- **Helm chart** from the same images: optional, built on first customer demand (ARCHITECTURE §7.3).
- **CLI:** static single binaries for Linux x86-64 and Windows x86-64 (v0.5), Authenticode-signed on Windows.
- **Release signing (answers `docs/security/SECURE_DEVELOPMENT.md` SD-Q2):**
  - **Primary:** the bundle manifest, CLI binaries, SBOMs, advisories, rule sets and catalogue are signed with our **Ed25519 release key in our own DSSE format** (ADR-0009). `logicproof bundle verify` and the installer verify natively with the same `lp-evidence` code used for evidence packs; `VERIFY.md` documents manual verification with standard tools.
  - **minisign** (Ed25519 mode `-E`) detached signatures are *not* produced in v1: they would duplicate the DSSE signature, and its default SLH-DSA mode would need a second verification library (SECURE_DEVELOPMENT §12.2). Revisit if customers ask for a familiar third-party verifier.
  - **Container images** in the bundle are covered by the signed manifest. For registry pulls (Helm), images are also signed with cosign in key mode without upload to the public transparency log; SECURE_DEVELOPMENT §12.2 notes that verifying such signatures then needs `--insecure-ignore-tlog`, so the manifest signature stays the primary control.
  - **Windows binaries:** Authenticode in addition.
  - **Keys:** release root key offline (hardware token, two custodians; ASSUMPTION), signing an expiring release key; root fingerprint printed in the contract and admin guide.
- **SBOMs:** `cargo-cyclonedx` for Rust binaries, `syft` for images and the web bundle; CycloneDX; shipped in the bundle and listed in the signed manifest.
- **Updates:** same bundle format. Flow: verify → automatic backup → migrate → self-test → audit entry. No online update check ever. Downgrades refused unless explicitly forced (logged). Security advisories published on our website/mailing list; customers pull.
- **Reproducibility of past analyses:** each bundle may include previous analyzer images (`previous-versions/`) so archived records can be re-run (NFR-011).

## Consequences

- Install time is dominated by image loading and DB init; target < 30 min is realistic (verified at M8 on a clean VM).
- We depend on a container runtime on the customer host; the admin guide lists supported OS + runtime pairs.
- The release process includes an offline signing ceremony; CI cannot release alone (protects against CI compromise).
- PostgreSQL patches reach customers only through our bundles; security PATCH releases must track PostgreSQL minor releases.

## Sources (accessed 2026-12-15)
- `docs/security/SECURE_DEVELOPMENT.md` §12 (release-signing options, SD-Q2), written in parallel.
- cosign: https://github.com/sigstore/cosign (Apache-2.0; key-pair signing; offline verification with `--key`).
- cargo-cyclonedx: https://github.com/CycloneDX/cyclonedx-rust-cargo (Apache-2.0).
- syft: https://github.com/anchore/syft (Apache-2.0; CycloneDX/SPDX; images and filesystems).
