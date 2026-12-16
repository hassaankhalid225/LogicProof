# ADR-0026: M6-lite gate (evidence record and offline verify) and M5 §h/§i

- **Status:** Accepted, with open conditions
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M6: "Tamper test detects any modification; export reviewed against
  MR §1.1.9/§1.2.1 checklist"), PRD §12.2 row 5 ("M6-lite (record + verify) in v0.5; full pack in
  v1"), ADR-0009, ADR-0010, ADR-0011, ADR-0021 (D-01, D-04, D-05), ADR-0025,
  `crates/lp-evidence/DESIGN_NOTES.md` (EV-01..EV-16), `crates/lp-impact/DESIGN_NOTES.md`
  (RV-01..RV-09, RC-01..RC-09), `crates/lp-impact/VENDOR_COMPARE_FORMAT.md`

## Evidence

| Criterion | Result |
|---|---|
| Signed change record | `logicproof record`: DSSE envelope with an in-toto Statement v1 (ADR-0009); subjects = SHA-256 of every input file of both versions, register, hints, impact report; binding of tool/analysis/catalogue versions, options, snapshot ids, project.sem, diff and impact hashes, verdicts; reviewer decision outside the record hash (ADR-0011). Ed25519 (`ed25519-dalek` 3.0.0, BSD-3-Clause; cargo-deny clean). Byte-identical for the same inputs, decision and key. |
| Offline verify | `logicproof verify`: 26 named checks, incl. re-running the analysis and comparing project.sem, diff and impact hashes; refuses to compare across analysis/canon/catalogue versions (IR-35). Agent cross-checked the DSSE PAE against the DSSE test vector and verified a record with OpenSSL 3.0.13. |
| **Tamper test detects any modification** | `crates/lp-evidence/tests/tamper.rs`: every byte of a record flipped (3 masks, exhaustive), every signed leaf changed, re-signed inconsistent statements, wrong key, any input-file change (content, deletion, addition, rename), audit-log deletion/duplication/reordering/insertion/byte flips/truncation. CLI end-to-end tests. **Lead demo:** changing `AND` → `OR` in one input file after signing → 5 checks FAILED, exit 1; one bit flipped in the record → signature FAILED, exit 1. |
| Audit log | Hash-chained, one canonical JSON entry per line (ADR-0010), signed checkpoints; `append` refuses a broken chain. |
| **Export reviewed against MR 1.1.9 / 1.2.1** | M6-lite has no PDF/HTML pack; the record is the export. The lead checked the mapping table in `lp-evidence/DESIGN_NOTES.md`: every quoted phrase (1.1.9 ¶3 "identified as such", "adequately protected against accidental or intentional corruption", ¶4 "identify the software installed", ¶5 "evidence of", Recital (26) "not affected by the modification", 1.2.1(f) "enabled for five years after such upload", Annex IV Part A (g)) appears in `docs/research/01-regulation.md` with its sources; the table states that the duties stay with the machine and its manufacturer; no CRA clause is mapped (CRA Annex I Part I not quoted in research: UNVERIFIED). |
| M5 §h revalidation scope | Rules S1–S8 + no-test flag; unknown suggests at least what affected would (256-case property); wording bans "skip"/"safely". Lead demo: VT-03 suggested (SF-03 affected, with path); VT-01 not suggested, reason shown. |
| M5 §i vendor-compare reconciliation | No documented machine-readable TIA compare export is cited in research (research/04: printable/PDF), so the input is `logicproof.vendor-compare/1`, a list a person types from the compare, stated in the format doc and the output to be **not a vendor format**. Findings R1–R4 are always blocking. |
| Quality gates (lead, after both merges) | 575 tests passed (+7 ignored), fmt, clippy `-D warnings`, cargo-deny, `just determinism`; existing impact output and pinned hashes unchanged without the new flags. |

## Decision

**M6-lite passes.** The tamper criterion is met for the record, its inputs and the audit log. The
MR review is a desk check of the mapping against the verified research quotes; the review of the
full v1 pack against MR 1.1.9 / 1.2.1 and DGUV GS-IFA-M25 by an FS advisor (PRD §12.2) is still
required before v1. M5 §h and §i are accepted.

## Decisions on the open questions

- **EV-01:** M6-lite keeps the full binding and the reviewer's decision in one `change-record/v1`
  statement. v1 splits approval into `approval/v1` with server-side status (ADR-0009); verifiers
  must keep accepting M6-lite records.
- **EV-13:** unencrypted CLI key protected by file mode 0600 is accepted for v0.5 pilots only;
  the encrypted server key (D-04) and PKCS#11 (D-01) come with v1. Windows key-file ACL checks
  (Q-EV-3) are a v1 item; until then the CLI warns that it cannot check permissions on Windows.
- **Predicate base URI (Q-EV-1):** keep `https://logicproof.invalid/…` until the founder owns a
  domain; verifiers accept the `.invalid` base for old records permanently.
- **Q-EV-4:** `record` does not append to the audit log in v0.5 (the log belongs to the v1
  server); the CLI audit commands stay available for pilots.
- **RC-07 (typed vendor list establishing "unchanged" for protected blocks):** accepted only
  because it can only remove `unknown`/V4 for blocks the list does **not** name inside a known
  filter scope and with no other LogicProof change. Condition: before v0.5, `record` must bind
  the vendor-compare file (hash) and who typed it whenever it was used; until then, records made
  without it are not affected and `impact --vendor-compare` output is not evidence-bound.
- **EV-08:** the duplicated impact pipeline in `lp-cli/src/evidence.rs` becomes a shared helper
  (follow-up).

## Open conditions

1. Bind the vendor-compare list into `record` (see RC-07) before v0.5.
2. v1: approval/v1, server signing key, PKCS#11, WORM retention (≥ 5 years for 1.2.1(f) logs,
   10 years for technical documentation, Art. 10(3)), PDF/HTML pack, FS-advisor review.
3. Reviewer identity is caller-stated (`reviewer_authenticated: false`) until SSO/RBAC (M7);
   retention of names stays D-02 / L-31 (counsel).
4. The validation plan with code links and tags (S3/S4) has no file format yet; it goes with the
   register extension in M7.
5. ADR-0022..0025 caveats carry forward (no real TIA exports, UNVERIFIED vendor behaviour).
