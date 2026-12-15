# ADR-0009: Evidence signing and attestation format

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-039, F-050, F-051, F-056; FR-053, FR-060, FR-061, FR-063; NFR-025, NFR-031, NFR-051; EP-13, EP-15; PRD §8.1 principle 3; ARCHITECTURE §12; patent hygiene POLICIES §4 / NG-12

## Context

Evidence (change impact records, release packs, approval statements, analysis runs) must be:
- tamper-evident and verifiable **offline**, for at least 10 years, **without LogicProof** (NFR-051);
- signed with **customer-managed** keys: a key file or the customer's PKI; HSM later (NFR-025);
- rotatable without breaking old signatures (NFR-025);
- built on public, documented formats so an assessor can check them (P6).

PRD §8.1 already chose the in-toto statement layout in a DSSE envelope. This ADR fixes the details.

Patent note: we sign **documents and artefact hashes**, not "signatures formed along safety-relevant program paths". This keeps away from the EP2495625 concept flagged for FTO (POLICIES §4.3; NG-12). Counsel's FTO still applies.

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. DSSE envelope + in-toto Statement v1, Ed25519, offline keys** | Open specs; subject = name + digest list; typed predicates; PAE avoids JSON re-serialisation ambiguity; small verifier | Not a mainstream "document signature" for non-technical readers (mitigated by the PDF/HTML rendering and `VERIFY.md`) |
| B. Sigstore (cosign keyless, Rekor transparency log, Fulcio CA) | Strong public transparency | Needs internet and public infrastructure: incompatible with air-gapped sites and ground rule 4 |
| C. CMS/PKCS#7 or PAdES-signed PDFs | Familiar to PKI teams; PDF readers show signatures | Signs renderings, not the machine-readable evidence; complex ASN.1 stack; PDF signature validation varies by reader |
| D. JWS (RFC 7515) | Widely implemented | Needs its own canonicalisation decisions for payloads; no standard subject/predicate model |

## Decision

1. **Format:** every signed object is a **DSSE envelope** whose payload is an **in-toto Statement v1** (`_type: https://in-toto.io/Statement/v1`, `subject[]` with `name` + `digest.sha256`, `predicateType`, `predicate`). The payload bytes are our canonical JSON (ADR-0005). Signatures are over DSSE `PAE(payloadType, payload)`.
2. **Predicate types** (base URI fixed once the product domain is registered; ASSUMPTION):
   - `<base>/analysis-run/v1`: inputs, tool build, rule-set and catalogue versions, configuration hash, output hash (EP-13);
   - `<base>/change-record/v1`: record hash and status;
   - `<base>/approval/v1`: approver's pseudonymous person ID as authenticated (name resolved from the identity register at render time; PRIVACY_AND_DATA_FLOW.md PD-1), role, policy in force, reason, re-authentication time, record hash (FR-053);
   - `<base>/release/v1`: manifest of all pack elements (EP-15), serial range, previous pack;
   - `<base>/audit-checkpoint/v1`: `(seq, entry_hash, time)` (ADR-0010).
3. **Algorithms:** **Ed25519** by default (`ed25519-dalek`, BSD-3-Clause; we use `verify_strict`). **ECDSA P-256/SHA-256** as an alternative for customer CAs that cannot issue Ed25519 certificates (ASSUMPTION, confirm per pilot). Crypto crates other than ed25519-dalek are chosen at intake under POLICIES §2.5.
4. **Keys:**
   - default: an instance key generated at install, stored as an encrypted PKCS#8 file, passphrase from a secret file readable only by `lp-server`;
   - customer PKI: the instance key's public key is certified by the customer CA (X.509); the chain is embedded in every pack;
   - HSM via PKCS#11: v1.x;
   - **key ID** = SHA-256 of the DER SubjectPublicKeyInfo; all past public keys and certificates stay in the key registry and in packs, so rotation never breaks verification.
5. **Approvals** are signed by the instance key and bind the authenticated approver. They are server attestations of an authenticated human act, and the record says so. Personal smart-card signatures are a v1.x option.
6. **Time:** server time (NTP on the customer network, NFR-052). Optional RFC 3161 timestamps from a customer TSA; no public TSA by default.
7. **Verification:** `lp-evidence` implements verification once; `logicproof verify` uses it; each pack contains `VERIFY.md` describing the manual procedure (SHA-256 list + DSSE PAE + Ed25519/ECDSA check) so third parties can verify with standard tools.

## Consequences

- Fully offline signing and verification; works air-gapped.
- Evidence is machine-verifiable JSON; PDF/HTML are renderings whose hashes are listed in the signed manifest.
- The same format signs our own release bundles (ADR-0012), so we dogfood the verifier.
- Key custody is the customer's job; the admin guide must explain backup of the instance key (loss means new packs use a new key; old packs stay verifiable with the stored public key).
- Approvals are not qualified electronic signatures under eIDAS; we do not claim that (wording rule).

## Sources (accessed 2026-12-15)
- in-toto Statement v1: https://github.com/in-toto/attestation/blob/main/spec/v1/statement.md.
- DSSE envelope: https://github.com/secure-systems-lab/dsse/blob/master/envelope.md; PAE: https://raw.githubusercontent.com/secure-systems-lab/dsse/master/protocol.md.
- ed25519-dalek: https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek (`verify_strict`; forbids unsafe); licence BSD-3-Clause: https://raw.githubusercontent.com/dalek-cryptography/curve25519-dalek/main/ed25519-dalek/LICENSE.
- cosign (for comparison; keyless default, key pairs and offline verification supported): https://github.com/sigstore/cosign.
