# ADR-0017: Internationalisation approach (EN/DE)

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-074; FR-060, FR-070, FR-082; NFR-010, NFR-070; PRD §15 glossary; ARCHITECTURE §13, §17

## Context

English and German are required for UI, reports, errors and docs (NFR-070). Record language can differ from UI language (FR-082). Terms must follow the glossary (PRD §15, e.g. "Auswirkungsanalyse", "Rückwirkungsfreiheit"). The wording lint (FR-070) must work in both languages. Determinism: translations must not change analysis hashes (NFR-010). Strings are needed in Rust (reports, CLI, API errors) and in TypeScript (web UI).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Project Fluent everywhere** (`fluent-rs` MIT/Apache-2.0; `fluent.js` incl. `@fluent/react` Apache-2.0) | One message format and one set of `.ftl` files for Rust and web; good plural/case handling for German; translators see full sentences with variables | Smaller ecosystem than i18next; we write a little glue |
| B. i18next (web) + gettext or own tables (Rust) | Popular in web | Two formats; duplicated strings; drift between report and UI wording |
| C. ICU MessageFormat in both | Standard | Rust support less mature; still two runtimes |

## Decision

- **Fluent** for all user-facing strings: `locales/en/*.ftl`, `locales/de/*.ftl`, shared by `lp-i18n` (Rust) and the web app (`@fluent/react`).
- **Results are language-neutral.** `result.json` and evidence JSON contain codes and parameters (e.g. `finding.code = "IMPACT_AFFECTED"`, `hop.kind = "next_scan"`), never sentences. Text is rendered when a report or screen is produced. A translation fix never changes an analysis output hash; rendered reports record their language and their own hash.
- **Glossary enforcement:** `locales/glossary.csv` (from PRD §15) is checked in CI: glossary terms must be used consistently; banned words checked in both languages (FR-070).
- **Coverage gate:** 100% of keys present in EN and DE (NFR-070).
- **Formats:** dates ISO 8601 in reports and evidence; UI uses locale formats via `Intl` in the browser; Rust reports use a small fixed formatter for numbers (decimal comma in DE). ICU4X (Unicode licence, on the allow-list) only if needed later.
- **Record language** is chosen per record/pack and can differ from the user's UI language (FR-082).
- German texts are reviewed by a native-speaking safety engineer before the first pilot (PRD §15 note).

## Consequences

- One translation workflow for UI and reports.
- Regulatory quotes stay in their original language with source, as the wording rules require.
- Adding a third language later (e.g. Italian, master prompt §3.3) is a matter of `.ftl` files and glossary entries.

## Sources (accessed 2026-12-15)
- fluent-rs: https://github.com/projectfluent/fluent-rs (Apache-2.0/MIT).
- fluent.js and `@fluent/react`: https://github.com/projectfluent/fluent.js (Apache-2.0).
