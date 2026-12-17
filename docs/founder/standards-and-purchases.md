# Standards and other purchases

**What it is for:** our research could read only tables of contents, previews and secondary
sources of the key standards. Clause wording in our docs is therefore quoted only where a
verified public source exists, and several items stay `UNVERIFIED`
(`docs/research/01-regulation.md` open questions 3–4; `docs/research/09-gap-closing-log.md`
rows 4a, 4b; `docs/research/00-SYNTHESIS.md` risk 10, "Buy the standards"). Buying the
standards lets the functional-safety advisor and the lead check our evidence-pack fields and
report wording against the real text.

**Who:** the founder orders; the lead (or the FS advisor) reads the clauses listed below.

**Time (ESTIMATE):** 30 min to order. Reading the named clauses: half a day.

**Licence note:** standards are sold for named users. Do not commit the PDFs or paste their
text into the repository; we cite clause numbers and quote only short passages where the
licence allows (ask the seller or counsel if unsure).

## 1. Buy now (named in STATUS "Next steps")

Prices below were read on the shop page on 2026-12-17. A price we could not read is marked
`UNVERIFIED`. VAT, user count and format change the price; check in the cart.

| Standard | Why we need it | Official shop page (read 2026-12-17) | Price seen |
|---|---|---|---|
| **ISO 13849-1:2023** Safety of machinery — Safety-related parts of control systems — Part 1: General principles for design | Clauses 7.4, 10.6.3, 10.9 and the modification text, to check our evidence fields and the inference "10.9 = validation of maintenance requirements" (`01-regulation.md` open question 3) | ISO: https://www.iso.org/standard/73481.html — **blocked automated reading (HTTP 403)**, check by hand | ISO price `UNVERIFIED` |
| same, German national edition **DIN EN ISO 13849-1:2023-12** (190 pages; replaces the 2016-06 edition) | Same content as EN ISO 13849-1:2023 with German text; useful for the German review and German customers | DIN Media: https://www.dinmedia.de/en/standard/din-en-iso-13849-1/367893072 | From **337.50 EUR incl. VAT** (PDF, German); PDF English translation 421.90 EUR; redline incl. German 409.10 EUR (page states VAT inclusion for the headline price only) |
| **IEC 61508-3:2010** Functional safety of E/E/PE safety-related systems — Part 3: Software requirements (Edition 2.0, 2010-04-30, 234 pages, stability date 2027) | Clause 7.8.2.2–7.8.2.4 (impact analysis of modifications), which secondary sources do not quote; 7.8.2.8 (a)–(e) as a record schema (`09-gap-closing-log.md` item 4b and conclusion 6) | IEC Webstore: https://webstore.iec.ch/en/publication/5517 | **CHF 405** (single user; the page did not tie the price to a format) |
| **EN 50742:2026** Safety of machinery — Protection against corruption | The harmonised-standard candidate for the Machinery Regulation's corruption requirement; check our "evidence, not conformity" wording against it | CENELEC does not sell standards; buy from a national body. Catalogue status from our research: published, DOR 2026-11-13, DAV 2026-11-20, DOP 2027-11-30, "Citation expected for Directive 2023/1230" (CENELEC project 77624; `09-gap-closing-log.md` row 1c, read 2026-12-15/16). **Our 2026-12-17 attempt to re-open the catalogue page failed** (session-bound link). German national edition: only the **draft** E DIN EN 50742 (VDE 0113-742):2026-03 (140 pages, objection deadline 2026-04-20) was found, at https://www.vde-verlag.de/standards/1101006/e-din-en-50742-vde-0113-742-2026-03.html; no final DIN EN 50742 page was found | Final edition price `UNVERIFIED`; the draft page shows no price ("-.- €") |

**Recommended order:** IEC 61508-3 and DIN EN ISO 13849-1 (or ISO 13849-1) now; EN 50742
when the German national edition (DIN EN 50742 / VDE 0113-742) or another national edition
is on sale. Ask DIN Media or VDE Verlag for its date.

Alternative to buying single parts: IEC offers "IEC 61508:2010 CMV", a commented version of
Parts 1–7 (IEC 61508-3 page links to it; separate product, price not read). The research notes
it as an alternative (`09-gap-closing-log.md` recommended step 3).

## 2. Useful later (named in our research; not pilot-blocking)

| Standard | Why | Shop page (read 2026-12-17) | Price seen |
|---|---|---|---|
| IEC 62061:2021+AMD1:2024 CSV (Edition 2.1, 2024-03-28, 289 pages) Safety of machinery — Functional safety of safety-related control systems | Machinery functional safety route besides ISO 13849; whether EN IEC 62061 will be cited under the MR is `UNVERIFIED` (`01-regulation.md`) | https://webstore.iec.ch/en/publication/93654 | **CHF 790** (one user) |
| IEC 61131-3:2025 (Edition 4.0, 2025-05-22, 518 pages) Programmable controllers — Part 3: Programming languages | Edition 4 changes (Annex B: removed/deprecated features) for the ST/SCL parser (`03-analysis-techniques.md` open question 2) | https://webstore.iec.ch/en/publication/68533 | **CHF 475** (electronic, one user) |
| IEC TS 63074:2023 (Edition 1.0, 2023-02-09, 30 pages) Safety of machinery — Security aspects related to functional safety of safety-related control systems | Security ↔ functional safety link for CRA/MR wording | https://webstore.iec.ch/en/publication/69228 | **CHF 210** (one user) |

## 3. Other purchases on the founder list (no shop prices here)

| Item | Depends on | Source |
|---|---|---|
| TIA Portal + STEP 7 Safety licence (our own test exports) | Counsel's answer to L-42 | STATUS Next steps 6 |
| Hardware tokens for the release key (option C) and a Windows Authenticode certificate | D-09 decision; L-02 | `docs/security/RELEASE_KEY_CUSTODY.md` §5 |
| Professional indemnity insurance | Before the first paid pilot | `docs/validation/CONCIERGE_PILOT.md` §5 |
| FTO attorney, licence/contract lawyer, FS advisor | Budget (STATUS open questions) | [lawyer-brief.md](lawyer-brief.md) |

## 4. What to send back, and what it closes

- A note of what was bought (edition, language, format, licence type) and where the files
  are stored (outside the repository).
- Then the lead or FS advisor reads ISO 13849-1:2023 7.4, 10.6.3, 10.9 and IEC 61508-3:2010
  7.8.2.x and records findings in `docs/research/09-gap-closing-log.md` (rows 4a, 4b), without
  copying standard text beyond short quotes. This closes research gaps 4a and 4b and removes
  `UNVERIFIED` marks that depend on them.
