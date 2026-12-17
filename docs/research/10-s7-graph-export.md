# 10 — S7-GRAPH export format: what public sources document (ADR-0054 item 4)

Research note only. No code in this wave: S7-GRAPH blocks stay **opaque** (lp-simaticml
`OpaqueReason::Graph`; `NetworkSource/Graph/vN` files are reported as unsupported, FR-002).

## Summary

The public TIA Portal Openness system manual confirms that GRAPH blocks export to SimaticML
XML, names the schema file (`SW.PlcBlocks.Graph_v4.xsd`, installed with TIA Portal) and
shows small fragments (`Steps`/`Step`, `Transitions`/`Transition`, `StepName`,
`TransitionName`, an empty `Actions`). It does **not** print the schema or describe the
structure of a whole GRAPH export (branches, connections, action tables, interlock and
supervision networks, the sequence's runtime semantics). The Siemens GRAPH application
example describes how an engineer configures steps, action qualifiers, interlocks and
supervisions, in prose, without the export format. No public, readable source found in this
round documents the export format completely enough to lower a GRAPH sequence soundly.
**Recommendation: keep GRAPH opaque.** Reading the XSD on a machine with TIA Portal is
a legal question (licence of the installed schema files), logged below, not a technical one.

## Findings

1. **GRAPH exports to SimaticML with its own compile-unit schema.** "There are seperate
   schemas for the compile units of GRAPH, LAD/FBD, STL and SCL blocks", the GRAPH one at
   `C:\Program Files\Siemens\Automation\Portal V*\PublicAPI\V*\Schemas\SW.PlcBlocks.Graph_v4.xsd`
   [1, §8.5 "Compile unit", p. 827]. Consistent with `docs/research/02-plc-formats.md`
   (XSDs Graph_v4, LADFBD_v3, STL_v3, SCL_v2).
2. **Fragments shown in the manual** [1, §8.5.1.11 "Exporting GRAPH blocks with
   multi-language text", pp. 869–870]: `<Steps><Step Number="1" Init="true" Name="Step1"
   MaximumStepTime="T#10S" WarningTime="T#7S">` with an optional `StepName` of
   `MultiLanguageText` elements; `<Transitions><Transition IsMissing="false" Name="Trans1"
   Number="1" ProgrammingLanguage="LAD">` with an optional `TransitionName`. Import of such
   texts "throws a recoverable exception for the graph versions < V5.0".
3. **Block attributes** exported for GRAPH blocks [1, p. 877]: `AcknowledgeErrorsRequired`,
   `CreateMinimizedDB`, `ExtensionBlockName`, `GraphVersion`, `InitialValuesAcquisition`,
   `LanguageInNetworks`, `LockOperatingMode`, `PermanentILProcessingInMANMode`, `SkipSteps`;
   for GRAPH FBs `WithAlarmHandling`. Several of these change the runtime behaviour of the
   sequence (skipping steps, operating-mode lock, interlock processing in manual mode); an
   analysis would need their semantics, which the manual does not give.
4. **Version changes** [1, pp. 1031, 1063]: V16 merged the `ProgrammingLanguage` values
   `GRAPH_SEQUENCE`, `GRAPH_ACTIONS`, `GRAPH_ADDINFOS` into `GRAPH`; `GraphVersion` became a
   `System.Version`; GRAPH V4 added `ExtensionBlockName` and `InvalidValuesAcquisition`; the
   GRAPH export gained an "additional empty action: `<Actions />`". The format therefore
   changes between GRAPH versions; the public sample files seen earlier were
   `NetworkSource/Graph/v6` (`crates/lp-simaticml/M2_VERIFICATION.md`).
5. **Engineering semantics in prose only** [2]: steps with actions that each have a
   mandatory qualifier and an optional interlock (p. 12: calling instructions "always requires
   the qualifier N"); interlock: "An action marked with "C" will only be executed when the
   interlocking condition of the step applies"; a false interlock blocks the action but "advancing
   to the next step is not prohibited" (p. 16); supervisions and alarms (pp. 16–21); control
   of the sequence through the GRAPH FB interface (§4.3, p. 38). The document does not show the
   XML, the order in which transitions, actions and supervisions are evaluated within a cycle,
   or the full qualifier list with timing behaviour.
6. **Not found / not read:** the XSD itself (only installed with TIA Portal; no public copy
   read), a full GRAPH export example in a Siemens document, the TIA Portal V17–V21 Openness
   manuals' GRAPH sections (later manuals may say more: UNVERIFIED), and the TIA Portal GRAPH
   online help for the qualifier semantics.

## Sources

1. Siemens AG, *SIMATIC TIA Portal Openness: Automating creation of projects*, System
   Manual, 11/2019 (TIA Portal V16), online help printout.
   https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf
   — accessed 2026-12-17 (text extracted locally with `pdftotext`; page numbers as printed).
2. Siemens AG, *Automation of Sequential Processes with GRAPH in the TIA Portal for S7-1500*,
   application example, Entry ID 109759822, V1.0, 09/2018.
   https://support.industry.siemens.com/cs/attachments/109759822/109759822_GRAPH_TIAPortal_V15_V1.0_en.pdf
   (served from cache.industry.siemens.com) — accessed 2026-12-17.
3. Web search, 2026-12-17: no further public document with the GRAPH SimaticML structure
   (results: the two above, the SCE training document "sce-052-100-graph-s7-1500" (not read),
   a DMC blog post on reading Openness XML (no GRAPH content)).

## Confidence

High that the format exists, is per-version and is defined by an installed XSD (stated in
[1]). High that the public manual does not document the full structure (the GRAPH sections are
the two fragments above). Medium that no other public source does: only one search round,
and the V17–V21 manuals and the SCE document were not read.

## Open questions

- **L (legal):** may LogicProof read `SW.PlcBlocks.Graph_v4.xsd` (or later) from a customer's
  TIA Portal installation, or ship knowledge derived from it? Needs the TIA Portal licence
  terms for the PublicAPI schema files. To be logged in `docs/legal/OPEN_QUESTIONS.md` by the
  lead (this agent does not edit that file in this wave).
- Do the V17–V21 Openness manuals or the GRAPH online help document the export structure and
  the per-cycle evaluation order? (Next research round.)
- Which GRAPH versions occur in pilot customers' projects (format differs per version)?

## Implications for LogicProof

- GRAPH stays opaque: an op whose effects are unknown, so every function that reaches a GRAPH
  block is **unknown**, never "not affected" (unchanged behaviour).
- A future GRAPH reader needs, before code: the XSD (legal clearance), the evaluation order of
  transitions/actions/supervisions per cycle, the qualifier semantics (N, S, R, D, L, CALL and
  the interlock-conditioned forms), and how the block attributes in finding 3 change execution.
  A sound first step could lower only *structure* (which locations a sequence reads and
  writes, all-to-all, like an unknown stateful instruction) — that would still widen but could
  name the written locations instead of `Top`. That needs the XSD too.
