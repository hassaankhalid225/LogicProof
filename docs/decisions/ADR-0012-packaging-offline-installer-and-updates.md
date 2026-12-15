# ADR-0012: Packaging, offline installer and update channel

- **Status:** Proposed (pending GATE 2)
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
- **Signing:** bundle manifest signed with our release key in our DSSE format (ADR-0009); images additionally signed with cosign using a key pair, verifiable offline with `--key`. Release root key offline (hardware token, two custodians; ASSUMPTION), signing an expiring release key.
- **SBOMs:** `cargo-cyclonedx` for Rust binaries, `syft` for images and the web bundle; CycloneDX; shipped in the bundle and listed in the signed manifest.
- **Updates:** same bundle format. Flow: verify → automatic backup → migrate → self-test → audit entry. No online update check ever. Downgrades refused unless explicitly forced (logged). Security advisories published on our website/mailing list; customers pull.
- **Reproducibility of past analyses:** each bundle may include previous analyzer images (`previous-versions/`) so archived records can be re-run (NFR-011).

## Consequences

- Install time is dominated by image loading and DB init; target < 30 min is realistic (verified at M8 on a clean VM).
- We depend on a container runtime on the customer host; the admin guide lists supported OS + runtime pairs.
- The release process includes an offline signing ceremony; CI cannot release alone (protects against CI compromise).
- PostgreSQL patches reach customers only through our bundles; security PATCH releases must track PostgreSQL minor releases.

## Sources (accessed 2026-12-15)
- cosign: https://github.com/sigstore/cosign (Apache-2.0; key-pair signing; offline verification with `--key`).
- cargo-cyclonedx: https://github.com/CycloneDX/cyclonedx-rust-cargo (Apache-2.0).
- syft: https://github.com/anchore/syft (Apache-2.0; CycloneDX/SPDX; images and filesystems).
