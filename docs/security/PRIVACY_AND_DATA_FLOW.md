# PRIVACY_AND_DATA_FLOW — LogicProof

| | |
|---|---|
| **Status** | Draft for GATE 2 |
| **Date** | 2026-12-15 |
| **Owner** | Product-security engineer (Claude), for the founder |
| **Inputs** | CLAUDE.md ground rule 4; PRD NFR-030, NFR-031, NFR-050, FR-065, FR-066, FR-081; `docs/legal/POLICIES_DRAFT.md` §7; `docs/legal/LICENSE_REVIEW_BRIEF.md` L-20; GDPR (EU) 2016/679 |
| **Related** | `docs/architecture/THREAT_MODEL.md`, `SECURE_DEVELOPMENT.md`, `VULNERABILITY_HANDLING.md` |

> **Not legal advice.** GDPR text quoted below was read from the Official Journal text on 2026-12-15. Legal characterisations are assumptions for counsel to confirm.

---

## Contents
1. Summary
2. Data inventory: what data exists where
3. Data-flow diagram
4. The no-telemetry commitment in technical terms
5. GDPR: user identities in a 10-year audit log
6. Data handling during pilots
7. Support and diagnostics
8. Open questions (incl. new legal questions)
9. Sources

---

## 1. Summary

- **Customer PLC code never leaves the customer's site by default.** LogicProof runs on the customer's host; the vendor (we) has no access unless the customer opens a channel.
- **No telemetry, no call-home, no update check, no licence check over the network.** All outbound connections are off by default and go only to hosts the customer names (IdP, Git server, mail server, S3 endpoint).
- The commitment is enforced in **architecture, build, runtime, deployment and tests** (§4).
- The audit log keeps **personal data** (who did what) for **up to 10 years** by default. This is needed for the evidence purpose but must be squared with GDPR storage limitation and erasure rights. We propose pseudonymous actor IDs in the hash chain and a separate identity register; the legal basis and retention need counsel (§5; L-31, L-32).
- During pilots, we prefer working on the customer's premises or machines; any data we hold follows POLICIES_DRAFT §7 (§6).

---

## 2. Data inventory: what data exists where

All locations are on the **customer's** infrastructure unless stated. "Personal data" = may contain information about identifiable persons.

| # | Data | Examples | Stored in | Who can access (default) | Personal data? | Default retention | Leaves site? |
|---|---|---|---|---|---|---|---|
| D-01 | Uploaded exports (raw) | SimaticML zip, SD folder, L5X | object-store (content-addressed) | Project members per role | **Maybe**: author names, comments, user names in project metadata | While referenced by a record; records ≥ 5 y / default 10 y | No |
| D-02 | IR, analysis results, coverage | Slices, verdicts, paths | object-store, database | Project members | Inherits from D-01 (names in comments) | As records | No |
| D-03 | Safety-function register, validation plan | CSV/XLSX imports | database (+ raw file in object-store) | Project members | Possibly names of owners | As records | No |
| D-04 | Vendor evidence | Safety-printout PDF, typed collective signature, vendor compare list | object-store, database | Project members | Printout may contain names | As records | No |
| D-05 | Records, dispositions, comments, approvals | Change impact records, reasons | database, object-store (rendered) | Project members; Auditor (read) | **Yes**: names, roles, timestamps, free-text reasons and comments | ≥ 5 y, default 10 y (FR-066) | Only when the customer exports a pack |
| D-06 | **Audit log** | actor, time, action, object hash, previous hash | database (+ signed checkpoints in object-store) | Auditor, Admin (read); nobody can edit | **Yes**: actor identity, time, action | ≥ 5 y, default 10 y (NFR-050) | Anchors (hashes) travel inside packs |
| D-07 | User accounts | username, display name, e-mail (optional), roles, password hash, MFA secret | database | Admin | **Yes** | While active; see §5.4 after deactivation | No |
| D-08 | Session and operational logs | Login events, IP address, errors | database / log files | Admin | **Yes** (IP, user ID) | Short (proposal: 90 days) | No (unless customer ships logs to its SIEM) |
| D-09 | Evidence packs and exports | JSON, HTML, PDF, CycloneDX list | object-store; then customer channels | Release manager, Auditor | **Yes** (names of reviewers/approvers, EP-10) | As records; copies outside our control | **Yes, by customer action** (to assessors) |
| D-10 | Signing keys | Evidence key, checkpoint key (optional; instance key by default, ADR-0010) | key-store | `lp-server` OS user (separate signer user: founder decision D-01, `docs/architecture/CONSISTENCY_REVIEW.md`); key custodians | No | Key lifetime + archive of public keys | No |
| D-11 | Configuration and secrets | DB password, OIDC client secret (agent tokens only if a direct-upload mode is added; none in v1, ADR-0016) | config files / container secrets | Admin | No | While in use | No |
| D-12 | Agent data on engineering PC | Temporary export files, manifest (no token in v1, ADR-0016) | Engineering PC (user profile / temp) | That Windows user | Maybe (as D-01) | Deleted after upload (proposal) | No; the user uploads the files through the browser (v1 agent has no network) |
| D-13 | CLI outputs | JSON, SARIF, HTML | Wherever the user writes them | The user | Maybe | User decides | Only if the user uploads them (e.g. to a CI service) |
| D-14 | Backups | DB dump, object-store copy | Customer backup system | Customer backup admins | Yes (all of the above) | Customer policy | Customer policy |
| D-15 | Support bundle (optional) | Versions, config without secrets, health info, error IDs | Generated on request | Admin, then LogicProof support if sent | Minimised: no code, no names by default | Deleted by us after the case (proposal: 90 days) | **Only if the customer sends it** |

**Data we (the vendor) hold about customers** outside the product: contracts, contact persons, licence keys, list of Member States where LogicProof is installed (for CRA Art. 14), customer security contacts (for advisories). Normal business data; not covered further here.

---

## 3. Data-flow diagram

```mermaid
flowchart TB
  subgraph CUST["Customer site (all customer data stays here by default)"]
    subgraph ENG["Engineering PC"]
      TIA["TIA Portal"] --> AG["export-agent<br/>(D-12)"]
    end
    subgraph USERS["Users"]
      BR["Browser"]
      CLI["cli (D-13)"]
    end
    subgraph SRV["LogicProof server host"]
      API["api-server"]
      WK["analysis-worker<br/>(no network)"]
      EV["evidence-service"]
      DB[("database<br/>D-03, D-05, D-06, D-07, D-08")]
      OS[("object-store<br/>D-01, D-02, D-04, D-09")]
      KS[("key-store D-10")]
    end
    BK[("Backups D-14")]
    IDP["Customer IdP<br/>(optional)"]
    GIT["Customer Git<br/>(optional)"]
    SMTP["Customer mail server<br/>(optional)"]
  end
  ASSESSOR["Assessor / authority<br/>(receives packs D-09<br/>through customer channels)"]
  VENDOR["LogicProof (vendor)"]

  AG -.->|"export files, uploaded by the user (v1: agent has no network)"| BR
  BR <-->|"HTTPS"| API
  API --> OS
  API --> DB
  API <-->|"job spool (files)"| WK
  API --> EV
  EV --> KS
  EV --> DB
  DB -.-> BK
  OS -.-> BK
  API -. "only if Admin enables" .-> IDP
  API -. "only if Admin enables" .-> GIT
  API -. "only if Admin enables" .-> SMTP
  OS -. "customer exports pack" .-> ASSESSOR
  VENDOR -. "signed update bundle<br/>(manual, inbound only)" .-> API
  API -. "support bundle, only if the<br/>customer chooses to send it" .-> VENDOR
```

There is **no automatic flow** from the customer site to the vendor. The only vendor-bound flow is a support bundle the customer chooses to send (D-15), which excludes code and names by default.

---

## 4. The no-telemetry commitment in technical terms

### 4.1 The commitment (proposed wording for docs and contracts; counsel to review with L-20)
> "LogicProof does not send any data to LogicProof or to any third party. In its default configuration it makes **no outbound network connections**. It has no telemetry, usage statistics, crash reporting, automatic update checks or online licence checks. Outbound connections happen only to systems that your administrator configures by name: your identity provider (OIDC), your Git server, your mail server, your S3-compatible storage and your OpenTelemetry collector. The analysis component has no network access at all."

### 4.2 Complete list of possible outbound connections
| Connection | Component | Default | Who enables | Purpose | Data sent |
|---|---|---|---|---|---|
| OIDC provider | api-server | Off | Admin (host name) | SSO login | Standard OIDC requests; user's login |
| Git server | api-server / Git fetch helper | Off | Admin (exact host) | Import two refs (FR-007) | Git protocol requests and credentials |
| Mail server (SMTP) | api-server | Off | Admin | Notifications (FR-056) | Notification text (no code) |
| S3-compatible object store | api-server (incl. its evidence module; the worker never accesses it, ARCHITECTURE §4.1) | Off (filesystem default) | Admin | Storage | All stored objects (customer's own storage) |
| OpenTelemetry collector (OTLP) | api-server | Off | Admin (address on the customer network) | Metrics, traces, logs (ARCHITECTURE §16) | Operational telemetry about the instance to the customer's own collector; no code |
| Customer time-stamp authority (RFC 3161) | evidence-service | Off | Admin | Optional time stamps (SR-048) | Hashes only |
| Time synchronisation (NTP) | Host OS | Customer's OS setting | Customer | Clock | — (not a LogicProof connection) |
| export-agent → server | export-agent | **Not in v1** (ADR-0016: no network code; the user uploads the files) | — | — | — |
| **Any LogicProof-operated host** | — | **Never** | — | — | — |

### 4.3 How the commitment is enforced
| Layer | Control | Ref. |
|---|---|---|
| **Architecture** | No component contains a call to any vendor-operated endpoint. All outbound traffic goes through **one egress module** in the api-server that only connects to hosts in an **allowlist that is empty by default** and editable only by Admin (logged) | SR-110, SR-111 |
| **Isolation** | analysis-worker runs in a network namespace without interfaces other than loopback (container `network: none` or equivalent) | SR-030 |
| **Build** | `cargo-deny` bans HTTP/TLS client crates in analysis, parser, verifier and CLI crates; the web app has no analytics SDK; the v1 agent references no HTTP client at all (ADR-0016) | SR-114, SECURE_DEVELOPMENT §10 |
| **Web UI** | Content-Security-Policy `default-src 'self'` (incl. `connect-src`, `font-src`, `img-src`); all fonts, icons and scripts bundled; no external links loaded automatically | SR-017 |
| **Reports** | PDF/HTML renderer runs with network disabled (no remote images, fonts, styles) | SR-028 |
| **Deployment** | Compose/Helm files put data stores and worker on internal networks; admin guide recommends a host firewall rule "deny all egress except listed integrations" | SECURE_DEVELOPMENT §15 |
| **Startup self-report** | On start, the server logs (locally) the list of configured outbound integrations, or "none" | New (proposal) |
| **Transparency** | Admin page "Network": lists every configured outbound host and the last connection time per host | New (proposal) |

### 4.4 How the commitment is tested
| Test | Method | When |
|---|---|---|
| **Egress-blocked journey** (NFR-030) | Run the full stack in a CI network with **no route out**; run journeys J1–J6 (upload, analyse, map, review, approve, release, verify). The journey must pass | Every merge request touching services; nightly |
| **Connection-attempt capture** | In the same run, capture all attempted TCP/UDP connections and DNS queries from all containers (packet capture or a recording DNS server + firewall log); **any** attempt to a host not configured for the test fails the build | Same |
| **Default-config audit** | Fresh install from the offline bundle; check the egress allowlist is empty and integrations are off | Release |
| **Air-gap install test** (FR-083, NFR-031) | Install on a host with no network beyond the LAN; full journey | Release (M8) |
| **Agent egress test** | Run agent on a Windows test VM with firewall logging; no network connection is attempted (v1, ADR-0016) | Release |
| **CLI egress test** | Run CLI commands with network disabled; all succeed (except Git import when explicitly requested) | Every merge request |
| **Dependency drift check** | New dependency adding network capability to a banned crate set fails `cargo-deny` | Every merge request |

**Customer verification.** The admin guide tells customers how to check the commitment themselves: block all egress at the firewall and confirm the product works; review firewall logs for denied attempts from the LogicProof host.

### 4.5 What the commitment does not cover
- Actions of users or admins (exporting packs, sending support bundles, uploading SARIF to a cloud service, configuring a cloud IdP).
- The customer's OS, container runtime or backup tools making their own connections.
- Our public website (normal web logs) and e-mail exchanges.

---

## 5. GDPR: user identities in a 10-year audit log

### 5.1 Why personal data is in the log
The audit log and records must show **who** changed, reviewed, approved and released what, and when (PRD FR-065, EP-10). MR guidance asks that changes "can be traced and recorded" (research/01 §B4), and GS-IFA-M25 asks for logs kept at least 5 years (research/01 §B3). The PRD default is 10 years to match technical-documentation retention under MR Art. 10(3) (research/01 §B1).

### 5.2 Roles (assumption, `UNVERIFIED` legal characterisation; L-20)
- The **customer** (machine builder) is the **controller** for personal data processed in its LogicProof installation (its employees' and contractors' data).
- **LogicProof (vendor)** is **not** a processor for on-prem installs where it has no access. It becomes a **processor** when it processes personal data on the customer's behalf: concierge pilots, remote support, support bundles with personal data (then a DPA under GDPR Art. 28 is needed; L-20).

### 5.3 The tension (GDPR text, verbatim, read 2026-12-15)
- **Storage limitation**, Art. 5(1)(e): personal data shall be "kept in a form which permits identification of data subjects for no longer than is necessary for the purposes for which the personal data are processed".
- **Erasure exception**, Art. 17(3)(b): the right to erasure does not apply "to the extent that processing is necessary: … (b) for compliance with a legal obligation which requires processing by Union or Member State law to which the controller is subject".
- **Legal bases** that may apply, Art. 6(1): "(c) processing is necessary for compliance with a legal obligation to which the controller is subject"; "(f) processing is necessary for the purposes of the legitimate interests pursued by the controller or by a third party, except where such interests are overridden by the interests or fundamental rights and freedoms of the data subject".
- **Data protection by design**, Art. 25(1): the controller shall implement "appropriate technical and organisational measures, such as pseudonymisation, which are designed to implement data-protection principles, such as data minimisation".

**Open point.** It is not clear that the MR (or another law) *requires* the machine builder to keep **names of engineers** in an **engineering-side** approval log for 10 years. MR Art. 10(3) requires technical documentation for at least 10 years; MR 1.2.1(f) requires a log *on the machine*. Whether our engineering-side records are part of the technical documentation that must name persons, and so fall under Art. 6(1)(c) / 17(3)(b), or rest on legitimate interest (Art. 6(1)(f)) with a balancing test, is a **legal question** (L-31).

### 5.4 Design measures (proposed; reconcile with ARCHITECTURE)
| # | Measure | Effect |
|---|---|---|
| PD-1 | **Pseudonymous actor IDs in the hash chain.** Each log entry and signed statement stores a stable random person ID, not the name. A separate **identity register** maps person ID → name, role history, organisation | The chain never needs to change; identity data can follow its own retention rules |
| PD-2 | Evidence packs and records **render** names from the identity register at generation time (EP-10 needs names for assessors). Packs already exported keep names (outside our control; customer's responsibility) | Assessors still see who approved |
| PD-3 | Configurable **identity retention** after an account is deactivated: default = evidence retention (10 years) **or** a shorter customer setting; after expiry, the register entry is replaced by "former user [ID]" plus role | Supports storage limitation if counsel says names are not required for 10 years |
| PD-4 | **No IP addresses, device data or free behaviour tracking in the audit log.** IP addresses live only in short-retention operational logs (D-08; proposal 90 days) | Data minimisation (GDPR Art. 5(1)(c); CRA Annex I Part I(2)(g)) |
| PD-5 | Free-text fields (reasons, comments) show a hint: "Do not enter personal data that is not needed" | Minimisation |
| PD-6 | **Access** (Art. 15): Admin can export all data linked to a person ID (log entries, records, comments) | Supports data-subject requests |
| PD-7 | **Rectification**: wrong display names are corrected in the register; the chain is unchanged | Integrity kept |
| PD-8 | **Erasure** requests: handled by the customer (controller). The product supports deletion of non-evidence data (account, MFA secret, operational logs) and pseudonymisation in the register; evidence records stay as long as retention requires | Balances Art. 17 with evidence integrity |
| PD-9 | **Transparency** text template for customers to inform employees (what LogicProof logs, why, how long) | Supports GDPR information duties (articles not re-read this session) |
| PD-10 | Personal data **inside customer PLC exports** (author names, comments) is part of the customer's engineering data. We do not extract or index it separately; it is shown only where the source is shown | Minimises new processing |

### 5.5 Employee monitoring (Germany)
LogicProof records who did what and when. In Germany, technical systems that can monitor employee behaviour or performance may require works-council co-determination (Betriebsverfassungsgesetz §87(1) no. 6 — text **not** read this session; `UNVERIFIED`). Pilots at German customers may need the works council's agreement before go-live. Product measure: no performance dashboards per person; usage metrics only at project level (PRD §10.2 already uses customer-reported metrics). Legal question L-32.

---

## 6. Data handling during pilots

Applies until the pilot contract templates exist (L-20). **POLICIES_DRAFT §7 is binding**; this section adds technical detail.

### 6.1 Pilot types and data location
| Pilot type | Where analysis runs | Where customer code is | Our access | Personal data processed by us? |
|---|---|---|---|---|
| **Concierge (v0)** — we analyse with scripts | **Preferred:** on a customer machine or on-site laptop that stays on the premises. **Fallback:** our encrypted machine, only with written consent | Customer premises (preferred) or our encrypted device | Named people only | Possibly (names in exports) → DPA if counsel says so |
| **Pilot licence (v0.5)** — CLI on customer hardware | Customer hardware | Customer | None by default | No (unless support) |
| **v1 pilot install** | Customer server | Customer | None by default; remote support only via customer-controlled tools | No (unless support) |

### 6.2 Rules (summary of POLICIES_DRAFT §7 plus technical measures)
1. Before receiving anything: signed NDA + pilot agreement (or NDA + written scope); DPA where needed; agreed file list, transfer channel, storage location, access list, deletion date.
2. Minimum data: only exports needed for the agreed analysis; customer removes unneeded parts.
3. **Storage on our side (fallback only):** full-disk-encrypted device; per-customer encrypted container; access limited to named people; access log; no sync to cloud drives; no backups to cloud; screen lock.
4. **No cloud processing** of content: no cloud LLMs, online diff/XML tools, pastebins, translation services, AI assistants outside our control (POLICIES_DRAFT §7.2.3). This includes our own AI coding assistants: customer code is never pasted into prompts.
5. Customer data never enters product repositories, the corpus repository, bug trackers, chat, marketing material or model training (POLICIES_DRAFT §7.2.4). Bugs found with customer data are reproduced with **synthetic** examples.
6. Transfer: only by the agreed channel (customer-provided encrypted share, or encrypted archive with the password sent out of band). Hash the received files and note the hashes in the access log.
7. Incident (loss, wrong recipient, suspected breach): tell the founder the same day; founder informs the customer per contract and checks notification duties with counsel (POLICIES_DRAFT §7.2.7). If the incident affects the **security of LogicProof** itself, also check CRA Art. 14 (`VULNERABILITY_HANDLING.md` §8).
8. Pilot builds carry a visible "pre-release, for testing" notice (L-22) and run with the same no-outbound defaults.
9. **End of pilot:** return or delete all customer data incl. copies and backups by the agreed date; written deletion confirmation listing what was deleted (with hashes) and how (secure deletion of encrypted containers + key destruction).

### 6.3 Deletion method (technical)
- Data on our side lives in a per-customer encrypted container; deletion = securely delete the container **and destroy its key**. Record date, person, container ID and file hashes in the deletion confirmation.
- On customer systems, LogicProof's deletion follows the retention rules: records younger than the retention period cannot be deleted by normal users (FR-066). For pilot end, the customer may decide to decommission the whole installation (SECURE_DEVELOPMENT §15.2 decommissioning guide).

---

## 7. Support and diagnostics

- **Support bundle** (SR-115): generated only on Admin request; contains versions, configuration without secrets, health checks, error codes, counts (e.g. number of blocks), and hashes — **no code, no names, no free text** by default. The Admin sees the full content before export. Optional "include logs" adds operational logs after a second confirmation.
- **Remote support** only through a tool the customer operates and starts, for a stated purpose and time; the session is logged by the customer.
- **Crash dumps** are not created by default (they may contain code in memory). If needed for a specific bug, the customer enables them temporarily; dumps are treated as customer code (POLICIES_DRAFT §7).

---

## 8. Open questions (incl. new legal questions)

Numbered in `docs/legal/OPEN_QUESTIONS.md` as L-30 to L-36 (see `VULNERABILITY_HANDLING.md` §13 for L-30, L-33 to L-36).

| ID | Question | Priority (proposal) |
|---|---|---|
| **L-31** | Personal data in the engineering-side audit log and records kept up to 10 years: which legal basis (Art. 6(1)(c) legal obligation vs (f) legitimate interest)? Does MR Art. 10(3) / Annex IV require naming the engineers, so that Art. 17(3)(b) applies? Is the pseudonymous-ID + separate identity register design (PD-1 to PD-3) adequate? What retention for names after an employee leaves? Is a DPIA needed? | P1 (P0 for pilots that run v1 with real users) |
| **L-32** | German works-council co-determination (BetrVG §87(1) no. 6, `UNVERIFIED`) and similar rules in other Member States for LogicProof's audit log; what should the customer-facing transparency text and pilot terms say? | P1 |
| PV-Q1 | Default retention for operational logs with IP addresses (proposal 90 days) | Founder / counsel |
| PV-Q2 | Do customers want an option to hide reviewer names in exported packs (show role + pseudonym only)? Would assessors accept it? | Pilot interviews (add to INTERVIEW_GUIDE) |

---

## 9. Sources (all accessed 2026-12-15)

- GDPR, Regulation (EU) 2016/679, OJ text via Publications Office (Art. 5(1)(c), 5(1)(e), 6(1)(c),(f), 15, 17(3), 25(1) read this session): http://publications.europa.eu/resource/celex/32016R0679 ; also https://eur-lex.europa.eu/eli/reg/2016/679/oj
- CRA (EU) 2024/2847, Annex I Part I(2)(g): http://publications.europa.eu/resource/celex/32024R2847
- BetrVG §87 (not retrieved; HTTP 503): https://www.gesetze-im-internet.de/betrvg/__87.html
- Internal: CLAUDE.md; PRD NFR-030/031/050, FR-065/066/081, EP-10; POLICIES_DRAFT §7; LICENSE_REVIEW_BRIEF L-20; research/01 §B1, §B3, §B4.
