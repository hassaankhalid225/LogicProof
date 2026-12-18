# ADR-0063: Release key custody (D-09): one offline root key now, an expiring signing key before general availability

- **Status:** Accepted (2026-12-18)
- **Date:** 2026-12-18
- **Deciders:** founder (plan, custodians, storage, signing machine); lead (the items the founder
  delegated, see "Who decided what")
- **Amends:** ADR-0012 "Keys" (release signing key)
- **Related:** ADR-0009 (Ed25519), ADR-0021 D-09, ADR-0030 condition 6,
  `docs/security/RELEASE_KEY_CUSTODY.md` (the proposal, options A–D),
  `docs/security/SECURE_DEVELOPMENT.md` §12.3 (ceremony record), SR-101, SR-106,
  `deploy/README.md` "Keys"

## Context

The offline bundle is signed with a throwaway TEST key. ADR-0030 condition 6 requires a custody
decision "before any bundle leaves our hands signed with a non-test key". The proposal in
`RELEASE_KEY_CUSTODY.md` §4 recommends option A plus the procedural two-person rule (D) now,
option B (offline root + expiring signing key) before general availability, and option C
(hardware token) for the root once a token with verified Ed25519 support is chosen.

## Decision

1. **Plan (founder: "Accept").** The recommendation of `RELEASE_KEY_CUSTODY.md` §4 is adopted:
   - **Now, before the first pilot bundle:** one Ed25519 key generated with `logicproof keygen`
     from a reviewed build in a recorded ceremony on the offline signing machine. It is treated
     from day one as the future **root** key. Pilot bundles are signed with it after an
     independent rebuild check (`SHA256SUMS` matches).
   - **Before general availability:** option B. The root signs a delegation to an expiring
     signing key; customers keep their pin of the root. Successor and revocation statements
     (SR-106) come with it. Code, tests and fuzzing go through a normal milestone with two
     reviewers (SECURE_DEVELOPMENT CR-2).
   - **Later:** option C for the root, once a token's Ed25519 support through a standard
     interface is verified from vendor documentation (today UNVERIFIED).
2. **Custodians (founder).** Two people: the founder (Hassaan Khalid) and a co-founder or
   business partner, to be named in the ceremony record before the key is generated. One holds
   the encrypted media, the other the passphrase; signing needs both. Until the second
   custodian is named, no non-test key is generated.
3. **Storage (founder).** Two encrypted copies of the key file on removable media: one in a safe
   at the founder's home, one in a bank locker. The passphrase is never stored with the media.
4. **Offline signing machine (founder).** A spare laptop, wiped, used only for key ceremonies and
   signing; wireless disabled and never connected to a network after set-up.
5. **Encryption (lead, delegated).** The signing machine runs a Linux distribution that the
   bundle supports, installed with LUKS full-disk encryption; the removable media are LUKS
   volumes too. Reason: `logicproof keygen` and `sign-bundle` are built and tested on Linux, and
   LUKS is part of the distribution installer, so no extra tool or purchase. The exact
   commands are written into the ceremony procedure and tried once with a TEST key before the
   real ceremony (UNVERIFIED until then).
6. **Fingerprint publication (lead, delegated).** The root key's fingerprint is published out of
   band through (a) an annex of each pilot contract, (b) the operator guide shipped with the
   bundle, and (c) a phone or video confirmation with the customer's IT contact at first
   install. A website is added once LogicProof has its own product site; the founder's
   personal site is not used for it.
7. **Rotation (lead, delegated).** The option-B signing key is valid for **1 year**, measured
   against `SOURCE_DATE_EPOCH` (customer hosts may be offline with wrong clocks; the exact rule
   gets its own ADR with option B). The root does not rotate on a schedule.
8. **Budget (lead, delegated).** No purchase for pilots. A hardware token is bought only after
   its Ed25519 support is verified, before general availability. The Windows Authenticode
   certificate (L-02) is bought only before a Windows pilot; pilots stay Linux-only until the
   Windows review is done (ADR-0033).

## Who decided what

The founder chose items 1–4 on 2026-12-18. For items 5–8 the founder wrote "I don't know,
do what is best", and the lead chose the proposal's recommended defaults. The founder can change
any of them before the key ceremony.

## Consequences

- ADR-0030 condition 6 is closed as a decision. The key ceremony itself is still to do (two
  people, about 2–3 hours; ESTIMATE), after the second custodian is named and the offline
  laptop is prepared.
- `deploy/README.md` "Keys" now points to this ADR instead of "open supplier decision".
- Pilot bundles stay signed with the TEST key, and are not given to a customer, until the
  ceremony record (date, people, commit, fingerprint, bundle hash) exists.
- Option B is a planned engineering task before general availability.
- The CRA support period (also listed under D-09) is a separate question for counsel (L-35);
  it is not decided here.

## Open items

- Name the second custodian (founder).
- Prepare the offline laptop and two USB drives (founder).
- Write and dry-run the ceremony procedure with a TEST key (lead), then hold the ceremony.
