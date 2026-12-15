# ADR-0007: Database and object storage

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-006, F-055, F-075; FR-008, FR-065, FR-066, FR-084; NFR-041, NFR-042, NFR-050, NFR-100; ARCHITECTURE §12.1, §15

## Context

We store (a) relational workflow state (users, roles, change records, dispositions, approvals, releases, serial mapping, audit log) and (b) immutable blobs (input files, IR, results, reports, evidence packs, checkpoints) for at least 5 years, default 10. The system is single-tenant and on-prem, often air-gapped, installed by customer IT in under 30 minutes (FR-083). Licences must be on the POLICIES §2.1 list or run as unmodified separate programs we do not have to modify.

## Options: database

| Option | Pros | Cons |
|---|---|---|
| **A. PostgreSQL** (PostgreSQL License, permissive) | Mature transactions, row-level triggers and role permissions (needed for the append-only audit table), JSONB, excellent backup tools; customer IT knows it; versions 15–19 supported upstream, 18 supported until Nov 2030 | One more container to run |
| **B. SQLite** (embedded) | Zero administration; ideal for the CLI | Weaker concurrency for multi-user web workflows; no role-based permissions to make the audit table append-only at the DB level |
| **C. An embedded key-value store** | Fast | We would rebuild indexing, querying and backup ourselves |

## Options: object storage

| Option | Pros | Cons |
|---|---|---|
| **1. Local filesystem CAS** | Simplest; no extra service; easy backup with standard tools | Single host; capacity = host disk |
| **2. Bundled MinIO** | S3 API on-prem | **AGPL-3.0**; the GitHub repository was **archived on 2026-04-25** and the community edition is now **source-only**, with legacy binaries that "will not receive updates". Not acceptable as a bundled dependency |
| **3. Customer-provided S3-compatible store** | Uses the customer's existing storage, replication and WORM (object lock) features | Only some customers have one; configuration effort |

## Decision

- **PostgreSQL 18** as the baseline (17 and 19 also supported), accessed with **sqlx** (MIT/Apache-2.0; compile-time-checked SQL; cached query metadata for offline builds). Forward-only migrations.
- **CAS on the local filesystem by default**, with an **optional customer-provided S3-compatible endpoint**, both behind the Apache Arrow **`object_store`** crate (local filesystem, in-memory and S3 backends). **We do not ship MinIO or any other object-storage server.**
- **CLI laptop mode** uses a local folder CAS and plain files for results; no database. (SQLite is not needed in v1; reconsider if the CLI needs local querying.)
- PostgreSQL holds references and query indexes; large or hashed documents live in the CAS. Any index can be rebuilt from CAS documents.
- The audit-log table is append-only at the database level (privileges + trigger; ADR-0010).

## Consequences

- Three containers on the default host (server, analyzer, PostgreSQL). The CAS is a volume.
- Backups: PostgreSQL dump + CAS manifest + CAS delta; restore ends with full hash and chain verification (FR-084).
- Customers who need WORM or off-host replication can point the CAS at their own S3-compatible storage (object lock is their feature, not ours).
- The PostgreSQL container image is the official image, repackaged unchanged in the offline bundle; its licence and SBOM are included.
- Check before M7: whether PostgreSQL 19 (released 2026-11-19) should become the baseline.

## Sources (accessed 2026-12-15)
- PostgreSQL licence: https://www.postgresql.org/about/licence/ ("a liberal Open Source license, similar to the BSD or MIT licenses").
- PostgreSQL versions: https://www.postgresql.org/support/versioning/ (18: Sept 2025 – Nov 2030; 19: Nov 2026 – Nov 2031).
- sqlx: https://github.com/launchbadge/sqlx (MIT/Apache-2.0; offline mode; Postgres driver).
- object_store: https://docs.rs/object_store/latest/object_store/ (0.14.3; Apache Arrow; local FS, S3).
- MinIO: https://github.com/minio/minio (AGPLv3; "archived by the owner on Apr 25, 2026"; "distributed as source code only").
