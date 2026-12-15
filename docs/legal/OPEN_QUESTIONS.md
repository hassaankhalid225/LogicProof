# Open legal and licensing questions

Every licensing or IP question goes here. Not legal advice; a qualified lawyer must review.
Details and context: `docs/research/02-plc-formats.md`, `05-oss-and-corpus.md`, `06-ip.md`, `01-regulation.md`.

| # | Question | Source doc | Raised | Status |
|---|---|---|---|---|
| L-01 | Repository licence: proprietary by default? | — | 2026-12-15 | Open (founder) |
| L-02 | May a third-party commercial tool load `Siemens.Engineering.dll` (TIA Openness) from the customer's install (CopyLocal=False) without a Siemens partner agreement? Do TIA EULA terms restrict automated access or use of exported data? Is Add-In signing needed from V21? | 02 | 2026-12-15 | Open |
| L-03 | Siemens states Openness must not be used "in productive operation" or for F-acceptance data, and that external tools must meet IEC 61508-3 offline-tool requirements. What liability and tool-qualification position should LogicProof take? | 02, 04 | 2026-12-15 | Open |
| L-04 | Rockwell Logix Designer SDK: licence terms; may a third-party tool invoke the customer's SDK; redistribution of clients/wheels? | 02 | 2026-12-15 | Open |
| L-05 | May we embed/redistribute vendor XSDs (SimaticML, L5X, PLCopen TC6, IEC 61131-10) or code generated from them? | 02, 05 | 2026-12-15 | Open |
| L-06 | CODESYS: does reading customer FBS/Git JSON with our parser conflict with licence terms? Are PDE licences needed for CI exports? | 02 | 2026-12-15 | Open |
| L-07 | Beckhoff TwinSAFE XML export is a "T3 tool" interface that will change "due to the legal situation". What obligations apply when we only read it? | 02 | 2026-12-15 | Open |
| L-08 | LGPL-3.0 Rust crates (e.g. RuSTy) in a closed, statically linked binary: allowed? (Assumption: no.) | 05 | 2026-12-15 | Open |
| L-09 | Running GPL/LGPL tools (MATIEC, Blark, iec-checker, `l5x`) as separate processes in CI or as an optional customer-side comparison: OK? | 05 | 2026-12-15 | Open |
| L-10 | Clean-room policy: does studying copyleft grammars create derivative-work risk? | 05 | 2026-12-15 | Open |
| L-11 | OSCAT legacy licence and EPL-2.0 (new OSCAT, PLCverif) code as private test data: allowed? | 05 | 2026-12-15 | Open |
| L-12 | SIMATIC AX Royalty-Free Software License v1.4 field-of-use clause vs use as a multi-vendor test corpus | 05 | 2026-12-15 | Open |
| L-13 | Siemens application examples / Rockwell sample code: internal testing use? Seek written permission? | 05 | 2026-12-15 | Open |
| L-14 | Do TIA / Studio 5000 EULAs restrict storing or publishing XML exported from projects *we* author? | 05 | 2026-12-15 | Open |
| L-15 | Dataset provenance: do AutoPLC (MIT) and PLCHaT (Apache-2.0) validly license OSCAT- and competition-derived content? | 05 | 2026-12-15 | Open |
| L-16 | Patent FTO before pilot sales: EP2495625 (Siemens), US8910131 (Pilz), EP2942683/US9703277 (Rockwell), EP3647943/US12073316 (Siemens), US9032376; full classification and assignee sweep | 06 | 2026-12-15 | Open (needs attorney) |
| L-17 | CRA classification of LogicProof itself (default vs "important" product category) and resulting conformity route | 01 | 2026-12-15 | Open |
| L-18 | Product wording and liability: use of LogicProof output in a customer's MR technical file (decision support, not certification) | 01, 04 | 2026-12-15 | Open |
