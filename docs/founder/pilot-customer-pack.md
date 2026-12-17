# Pilot customer pack: what we need from the first pilot customer

**What it is for:** one place that says what the first concierge pilot customer must provide,
in which order, and how, with links to the documents that already describe each step. The
pilot method itself is `docs/validation/CONCIERGE_PILOT.md` (8 weeks, 2–3 real changes,
customer effort about 15–20 hours, ESTIMATE in that document).

**Who:** the founder prepares it and walks the customer through it; on the customer side, the
safety engineer who signs acceptances and the head of controls (CONCIERGE_PILOT §3).

**Time (ESTIMATE):** 1 h for the founder to prepare the pack for one customer. Customer effort:
see CONCIERGE_PILOT §3.

**What LogicProof does in the pilot, in words the customer can rely on:** LogicProof
**flags** which safety functions a PLC change may affect, **suggests** a re-test scope with
its reasons, and produces **evidence** (an evidence path per safety function, a signed change
record) for review by the customer's qualified person. It does not perform the acceptance,
does not replace the vendor procedure (Siemens safety printout, compare and functional
tests; Rockwell safety signature and validation), does not compute or check F-signatures or
safety signatures, and a verdict it cannot decide is shown as **Unknown**, never as
"not affected". (`docs/user-guide/reports.md`, `CONCIERGE_PILOT.md` §1, ADR-0030.)

## 1. Order of steps

| # | Step | Customer provides | Depends on | Detail |
|---|---|---|---|---|
| 1 | NDA signed | Signature (mutual NDA; our template from counsel or theirs) | Counsel's answer to L-20 ([lawyer-brief.md](lawyer-brief.md)) | CONCIERGE_PILOT §5 "NDA first"; check for a clause that lets us keep anonymised learnings (counts, no code, no names) |
| 2 | Kick-off, success criteria, data-handling plan | 1.5 h of the safety engineer and head of controls | 1 | CONCIERGE_PILOT §3 week 0, §5, §8 |
| 3 | Synthetic-first dry run on their machine | A Linux host or VM, admin access for 1 h | 2; release-key decision D-09 if the bundle is signed with a real key | §2 below |
| 4 | Safety-function list | Risk assessment / SRS / validation plan, read on site | 2 | CONCIERGE_PILOT §6 step 1; register format `crates/lp-safety/REGISTER_FORMAT.md` |
| 5 | Exports: accepted baseline and changed version | Exports made by the customer in their own licensed tool | 1, 3 | §3 below |
| 6 | Collective F-signature / safety signature values | Read by the customer from their own tool | 5 | CONCIERGE_PILOT §6 step 2 item 2 |
| 7 | Typed vendor-compare list (optional, recommended) | The list of changed blocks from the vendor compare, typed by a named person | 5 | §3.3 below |
| 8 | Review sessions | 3–4 h on site, Q&A hours | 4–7 | CONCIERGE_PILOT §3 weeks 5–8 |

## 2. Synthetic-first dry run (before any customer export)

Purpose: prove on the customer's own machine that LogicProof installs, keeps the analyzer
sandbox on, and runs the whole review journey, using only SYNTHETIC data. No customer code is
touched until this passes.

1. **Host:** a Linux machine on the customer site that meets `deploy/README.md` (supported
   distributions in `deploy/CLEAN_VM_RUNBOOK.md` §1: Debian 12, Ubuntu 24.04, RHEL 9 or
   Rocky/Alma 9, x86-64, systemd). Windows servers are not in pilot scope (ADR-0030
   condition 2, ADR-0033).
2. **Install and check:** follow `deploy/CLEAN_VM_RUNBOOK.md` §2 steps 1–8 with the customer's
   administrator watching. The check script runs an analysis of the SYNTHETIC press fixture,
   a disposition for every finding, an approval by a second account and an offline
   `logicproof verify` of the signed record. Keep `report.txt`.
3. **Walk through** the same journey in the browser with the safety engineer: dashboard,
   analysis page with findings and dispositions, approval with password, the signed change
   record, the traceability graph. The public demo (https://logicproof-demo.vercel.app,
   SYNTHETIC data, no backend) shows the same pages if a live walk-through is not possible.
4. **Decide** with the customer's administrator: TLS reverse proxy (`deploy/README.md`
   "TLS reverse proxy"), file store (default) or PostgreSQL (`docs/user-guide/postgresql-store.md`),
   local accounts (SSO is not in pilot scope without an external review, ADR-0041),
   `two_admin_rule` if two or more people administer the server (`deploy/README.md`
   "Configuration"), backups (`deploy/README.md` "Backup and restore").
5. **Remove the test accounts and data** created by the check, or reinstall, before real
   use (`deploy/CLEAN_VM_RUNBOOK.md` step 10 for uninstall).

Send back to the lead: `report.txt`, the step-0 values of the runbook, and the customer's
decisions in step 4. Customer code is not part of this.

## 3. Exports: what to ask for and how the customer makes them

Rules (CONCIERGE_PILOT §5): the **customer** makes the exports, in **their** licensed tool,
on **their** machine. Exports never leave the customer's premises: no e-mail, no cloud
storage, no upload to us. We do not use TIA Openness to produce data for F-system
acceptance, and we do not ask for know-how-protection passwords.

Two versions are needed for each change: the **accepted baseline** and the **changed**
version, each in its own folder. On the server they go into the input share, for example
`/srv/logicproof/inputs/<line>/<change>/old` and `.../new` (`deploy/README.md`
"Configuration").

### 3.1 Siemens TIA Portal (first choice)

LogicProof reads SimaticML XML, SIMATIC SD (`.s7dcl` + `.s7res`) and ST/SCL source
(`logicproof --help`; `docs/research/02-plc-formats.md`). What our research says about the
export paths (sources and their confidence are in that file):

- **SIMATIC SD** (V20+, extended in V21): via the Version Control Interface. The setting
  recorded in our research is Extras > Settings > Version Control Interface > Export
  formats = "SIMATIC SD (s7dcl, s7res)" (`02-plc-formats.md`). Whether F_LAD/F_FBD **code**
  blocks can be exported to SD is `UNVERIFIED` (VCI lists F-DB and F-UDT); know-how-protected
  blocks are excluded from SD.
- **SimaticML** via the customer's existing Openness setup, if they already use one. Siemens
  states Openness must not be used for F-acceptance data; our analysis is a separate,
  supporting analysis (L-03). Know-how-protected blocks exported without unlocking contain
  only the public interface; LogicProof treats their content as not visible (verdicts that
  depend on it become Unknown).
- The **collective F-signature** is not in the export files. The customer reads it from
  their safety printout or safety administration and gives it to us as a value
  (CONCIERGE_PILOT §6 step 2).

Exact menu paths differ between TIA Portal versions; the customer's engineer confirms them
in their version. If exports are not possible, CONCIERGE_PILOT §5 describes the fully manual
fallback inside TIA Portal.

### 3.2 Rockwell Studio 5000 (only if the customer is Rockwell-only)

- **L5X** export of the project from Logix Designer (Save As / Export). Our sources for the
  export options are search snippets of Rockwell help pages that returned HTTP 403, so the
  details are `UNVERIFIED` (`02-plc-formats.md`). Source-protected content is encoded in
  L5X and is treated as not visible.
- The **safety signature** is read by the customer in their tool.
- Before a Rockwell pilot: Rockwell manuals reviewed by hand (L-45,
  [pilot-readiness.md](pilot-readiness.md) §3.9).

### 3.3 Typed vendor-compare list (optional, recommended)

The customer's engineer runs the vendor's own compare (TIA compare editor offline/offline
with the safety criterion; CONCIERGE_PILOT §6 step 4) and types the changed blocks into a
small JSON file (`crates/lp-impact/VENDOR_COMPARE_FORMAT.md`, format
`logicproof.vendor-compare/1`; a LogicProof file, not a vendor format). LogicProof
reconciles it with its own change list; every difference becomes a blocking finding that a
person must disposition, and the record binds the list and who typed it
(`logicproof record --vendor-compare <file> --vendor-compare-typed-by <id>`; the analysis
page shows the reconciliation, `docs/user-guide/FINDINGS_AND_COMMENTS.md`).

### 3.4 Safety-function register

LogicProof analyses only **confirmed** safety functions from a register file
(`crates/lp-safety/REGISTER_FORMAT.md`, `logicproof.sf-register/1`).
`logicproof safety suggest` prints draft entries from fixed rules; a person at the customer
confirms or corrects every entry, using the names and PLr/SIL from the customer's own
documents (CONCIERGE_PILOT §6 step 1: "Do not invent or rename safety functions").

## 4. What the customer receives

- The analysis in the web app and as a report (`docs/user-guide/reports.md`: HTML, JSON,
  SARIF; English or German; PDF is not available, HTML can be printed).
- Per safety function: Affected / Unknown / Not affected with the rule and evidence path; a
  suggested re-test scope with reasons; flags from the safety rule checks
  (`docs/user-guide/safety-rule-checks.md`).
- After approval by their qualified person: a signed change record that can be checked
  offline (`logicproof verify`), and optionally a release evidence pack
  (`docs/user-guide/release-pack.md`).
- German texts are drafts until the native review is done
  ([german-review/README.md](german-review/README.md)); tell a German-speaking customer.

## 5. Checklist for the founder before the first real export

- [ ] NDA signed (L-20 answered by counsel)
- [ ] Data-handling plan agreed (CONCIERGE_PILOT §5), deletion confirmation template ready
- [ ] Dry run (§2) passed on the customer host; `report.txt` received
- [ ] VM install session passed on the same distribution ([vm-install-session.md](vm-install-session.md))
- [ ] Release-key custody decided (D-09) if the bundle is signed with a non-test key
- [ ] Licence questions for the offline bundle answered (L-39, L-37..L-40)
- [ ] Vulnerability disclosure policy live (L-30)
- [ ] Screen-reader test and German review done, or the customer told they are pending
- [ ] Professional indemnity insurance for a paid pilot (CONCIERGE_PILOT §5)
- [ ] Patent FTO before a paid pilot (L-16)

**Send back to the lead after the pilot starts:** anonymised learnings only (counts of
block types, languages, constructs, timings; CONCIERGE_PILOT §5 "What we take away"), any
product defects the reviewers recorded (an administrator can export them from the audit
log; nothing is sent automatically), and the customer's feedback per success criterion.
