# ADR-0011: Authentication, RBAC and four-eyes approval

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-042, F-071; FR-053, FR-054, FR-081; NFR-024; J4; ARCHITECTURE §14

## Context

- Air-gapped sites need local accounts; connected sites want SSO (OIDC Must; SAML Should; F-071, FR-081).
- Roles: Viewer, Author, Safety reviewer, Safety approver, Release manager, Auditor, Admin (FR-081).
- Four-eyes: approver holds "Safety approver", is neither author nor reviewer, re-authenticates, gives a reason; signed statement binds approver, time, reason and record hash; policy configurable and printed in every record (FR-053).
- Stale approvals are invalidated by any change of inputs, mapping, validation plan, rule set or dispositions (FR-054).

## Options

### Identity
| Option | Pros | Cons |
|---|---|---|
| **A. Built-in local accounts + native OIDC (`openidconnect`, MIT) + SAML through an external broker** | Small attack surface in our code; OIDC is supported by Entra ID, AD FS, Keycloak, Okta…; works air-gapped with local accounts | SAML-only customers need a broker (e.g. Keycloak, Apache-2.0) or their IdP's OIDC endpoint |
| B. Native SAML in `lp-server` | Direct support for SAML-only IdPs | Rust SAML libraries are less mature and pull in XML-signature stacks; XML signature handling is a classic vulnerability area; more code to secure |
| C. Bundle Keycloak as the identity layer | Covers everything | A large Java service in every install, against the < 30 min install and small-footprint goals |

### Authorisation
| Option | Pros | Cons |
|---|---|---|
| **1. Fixed roles per project + policy checks in code** | Simple, testable, matches FR-081; easy to print the policy in records | Less flexible than full ABAC |
| 2. External policy engine (e.g. OPA/Cedar) | Flexible | Another component and language; overkill for 7 roles |

## Decision

- **Identity: option A.** Local accounts always available (Argon2id hashes, lockout, rate limits; TOTP in v1.x). OIDC authorization-code flow (PKCE support to confirm at intake). SAML via the customer's OIDC broker; native SAML reconsidered in v1.x if pilots need it.
- **Authorisation: option 1.** Roles are assigned **per project**; Admin is global and, by default, **cannot** review or approve. Permissions are a static matrix in code, unit-tested, and exported into the admin guide.
- **API tokens** for CLI/CI: scoped to project + permission set; can never review, approve, release or administer.
- **Four-eyes policy engine** (default policy, configurable by Admin, change itself logged and printed in records):
  - approver role = Safety approver; approver ∉ {author, reviewer}; optional "reviewer = approver allowed" switch;
  - reviewer ≠ author (GATE 2 decision D-12, ADR-0021; SR-044); configurable like the rest of the policy;
  - re-authentication within 5 minutes (local password, or OIDC `max_age`/`prompt=login`);
  - non-empty reason;
  - the approval statement (ADR-0009) binds approver, role, policy ID and version, reason, time and **record hash**.
- **Record hash** = `H(record, canonical JSON)` (domain-separated semantic hash, ADR-0005; IR_SPEC §11) of: input snapshot IDs, SF-mapping version, validation-plan version, rule-set and catalogue versions, tool version, analysis output hash, dispositions, final revalidation scope, change classification answers, and the active four-eyes policy ID and version. This list is the single source; ARCHITECTURE §14 and THREAT_MODEL §8.4 refer to it. An approval is valid only while its record hash equals the current one (FR-054). Mapping approval (J2 step 5) uses the same engine.
- **Sessions:** server-side, `HttpOnly`/`Secure`/`SameSite=Strict` cookies, CSRF tokens, idle 30 min / absolute 12 h.
- **Break-glass** local admin: disabled by default; every use logged and flagged in the audit view.

## Consequences

- No XML-signature code in our server; SAML risk stays in mature IdP/broker products.
- Simple, explainable authorisation that can be printed in every record (EP-10).
- Customers with SAML-only IdPs and no broker are blocked until v1.x (ask in interviews, Q-C13).
- Separation-of-duty is enforced by code and visible in evidence; organisations with tiny teams can relax "reviewer ≠ approver", and that choice is printed.

## Sources (accessed 2026-12-15)
- openidconnect-rs: https://github.com/ramosbugs/openidconnect-rs (MIT; relying-party code flow).
- Keycloak: https://github.com/keycloak/keycloak (Apache-2.0; SAML and OIDC).
