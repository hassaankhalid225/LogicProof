# ADR-0016: Windows export agent technology and gating by L-02

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-003; FR-004, FR-005, FR-009; NFR-023; ADR-0001 (agent only after L-02); L-02, L-03, L-24; `docs/legal/POLICIES_DRAFT.md` §5.2; research/02 §1.1, §1.4, §1.5, "Implications"; ARCHITECTURE §8.3

## Context

An optional agent on the customer's Windows engineering PC would use TIA Portal Openness to export blocks (SimaticML and SIMATIC SD), tag tables and PLC data types, and read per-block F-signatures ("a first indication about changes to F-blocks", V19 Openness manual; research/02 §1.4). Facts and constraints:

- Openness is a .NET API shipped with TIA Portal. Developers reference `Siemens.Engineering.dll` from the TIA install with "CopyLocal" = "False" (research/02 §1.5). We must never ship that DLL (POLICIES §5.1).
- **Runtime:** Siemens' own NuGet package `Siemens.Collaboration.Net.TiaPortal.Openness.Extensions` (V21) lists **.NET Framework 4.8 (net48)** as its target; no .NET 8 or .NET Standard target is listed; it states V21 extensions are "only compatible with TIA Portal V21 and above". The official Openness system requirements for V21 could not be read (docs.tia.siemens.cloud returned HTTP 401 to our fetch), so "Openness V21 requires .NET Framework 4.8" is `UNVERIFIED` from a primary manual page, but all available evidence points that way. research/02 "Implications" also assumed .NET Framework 4.8.
- **.NET 8 is out of support since 10 November 2026**; .NET 10 is the current LTS (support until 14 November 2028) (Microsoft .NET support policy). So ".NET 8" is not a candidate in any case.
- Add-Ins built for V20 and earlier "no longer work in V21" (research/02 §1.1). V21 ships "new modular TIA Portal Openness libraries".
- Siemens: "The use of Openness in productive operation is not permitted"; Openness must not be used to generate data for F-acceptance (research/02 §1.4; L-03).
- ADR-0001: the agent is built **only after legal question L-02 is answered**.

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. C# on .NET Framework 4.8 (net48), console app** | Matches the only target framework we found for Siemens' own Openness packages; .NET Framework 4.8 is part of Windows, so no runtime install; one process loads the customer's `Siemens.Engineering.dll` | Old framework; fewer modern language/runtime features; separate build per TIA major version may be needed (V21 breaking changes) |
| B. C# on .NET 10 (LTS) | Modern runtime | No evidence that Openness assemblies load into .NET (Core) processes; would need an out-of-process bridge to a net48 host anyway |
| C. Two processes: net48 "Openness host" + .NET 10 or Rust front-end | Modern UI/CLI front-end | Two processes and IPC for a small tool; more to sign and explain |
| D. TIA Add-In (workflow Add-In, runs before safety compile; F-079) | Integrated in TIA, prints into safety summary (research/04) | v1.x Could; V21 Add-In model changed; more Siemens coupling; separate legal question |

## Decision

1. **Do not build the agent before L-02 is answered** (ADR-0001). Until then, `agents/tia-export/` holds only a README, and ingestion uses user-made exports (SimaticML via VCI or the customer's own tooling; SIMATIC SD via VCI). Spike S-07a writes the **export runbook** for those paths.
2. **When L-02 allows it: Option A**, a small **C# console app on .NET Framework 4.8**:
   - one build per supported TIA major version (V19, V20, V21), selected at runtime from the installed TIA version;
   - loads `Siemens.Engineering.dll` from the customer's install (CopyLocal=False); never bundles, copies or decompiles it;
   - **read-only:** exports blocks (SimaticML; SD where supported), tag tables, PLC data types; reads per-block offline F-signatures via `SafetySignatureProvider` and, on V21 only if confirmed, collective signatures (`UNVERIFIED`, research/02 §1.4); never calls write, compile, download, password or printout APIs (printout: L-24);
   - writes the same folder layout as a manual export plus `agent-manifest.json` (TIA version, agent version, time, method, signature values labelled "first indication (read via Openness)", FR-005);
   - **no network listener, no credentials, no server connection** in v1; the user uploads the folder;
   - **API allowlist test** (FR-004, NFR-023): a build-time check (Roslyn analyzer or IL inspection of our own assembly) fails the build if any Openness member outside the allowlist is referenced; the allowlist is published in the agent's documentation;
   - Authenticode-signed; SBOM; source available to the customer for inspection on request (ASSUMPTION: commercial terms allow this).
3. **Build machines** that compile the agent use Openness assemblies from a TIA install we own and license; assemblies are never committed or cached in shared stores (POLICIES §5.2.2; L-02 question 4).
4. Re-check the runtime decision at that time against the then-current Openness manual (V21/V22) and record the result here.

## Consequences

- Nothing in v0.5 depends on the agent; the product is fully usable with user exports.
- If counsel says no, F-003 is dropped and FR-009 keeps relying on human-entered signatures from the safety printout (already the authoritative source, L7).
- A per-TIA-version build matrix adds Windows CI work later.
- The F-signature values are always labelled "first indication" and never used as the only proof of identity (FR-005).

## Sources (accessed 2026-12-15)
- Siemens Openness Extensions NuGet: https://www.nuget.org/packages/Siemens.Collaboration.Net.TiaPortal.Openness.Extensions/ (owners: Siemens; target net48; "only compatible with TIA Portal V21 and above").
- Microsoft .NET support policy: https://dotnet.microsoft.com/en-us/platform/support/policy/dotnet-core (.NET 8 end of support 10 Nov 2026; .NET 10 LTS to 14 Nov 2028).
- Siemens V21 Openness docs page (not readable, HTTP 401): https://docs.tia.siemens.cloud/r/en-us/v21/tia-portal-openness-api-for-automation-of-engineering-workflows.
- `docs/research/02-plc-formats.md` §1.1, §1.4, §1.5, "Implications"; `docs/legal/LICENSE_REVIEW_BRIEF.md` L-02, L-03.
