//! Authentication, sessions and role-based access control.
//!
//! OIDC via an external broker, local accounts with an adaptive password hash, RBAC and four-
//! eyes approval rules (ADR-0011).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0011`, `ARCHITECTURE §14`.
#![forbid(unsafe_code)]
