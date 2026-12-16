# Release key custody — PROPOSAL for the founder (D-09)

> **Status: PROPOSAL, not a decision.** ADR-0021 D-09 and ARCHITECTURE Appendix B item 5 make
> release-key custody a founder decision. ADR-0030 condition 6 requires it "before any bundle
> leaves our hands signed with a non-test key". This document prepares that decision. It
> generates no key and changes no code. Prepared 2026-12-16. Items marked `UNVERIFIED` were not
> checked against a primary source.

## 1. What the key protects

The release key signs `MANIFEST.dsse.json` of every offline bundle. The manifest is a DSSE
envelope over an in-toto statement. It lists every file of the bundle with its SHA-256, size
and executable bit, plus version, target, source commit and SOURCE_DATE_EPOCH (ADR-0012,
`lp_evidence::bundle`). Customers check it with `logicproof verify-bundle` before installing.
`install.sh --verify-with ... --pubkey ...` does the same. Whoever holds the private key can
ship an "official" update to every customer (THREAT_MODEL A-4, T-103). The controls the design
asks for are:

| Requirement | Source |
|---|---|
| Release signing offline, on hardware tokens, two-person rule | THREAT_MODEL SR-101 |
| Key fingerprints published out of band | SR-104; SECURE_DEVELOPMENT §12.2 item 3 |
| Successor key pre-announced in a signed bundle; signed revocation notice | SR-106; SECURE_DEVELOPMENT §12.3 |
| Offline root key (hardware token, two custodians) signing an *expiring* release key; root fingerprint in contract and admin guide | ADR-0012 "Keys" (marked ASSUMPTION there) |
| CI cannot release alone | ADR-0012 consequences |

Not covered here: the customer's own **server** signing key (`server.key`, signs approvals and
records on the customer host; deploy/README "Keys"), and Authenticode for the Windows export agent.
Authenticode needs a publicly trusted certificate with the key in a hardware module, which the
CA/Browser Forum has required since 1 June 2023 (SECURE_DEVELOPMENT §12.2). That is a separate
purchase once L-02 allows the agent.

## 2. What the tooling supports today (read from the code, 2026-12-16)

| Command | What it does | Custody-relevant facts |
|---|---|---|
| `logicproof keygen --out <prefix>` | Writes an Ed25519 key pair: `<prefix>.key` and `<prefix>.pub`. Prints the key id. | The private key is an **unencrypted** PKCS#8 PEM (RFC 8410), mode 0600 on Unix. It is the format `openssl genpkey -algorithm ed25519` writes. Existing files are never overwritten. Key id = SHA-256 of the DER SubjectPublicKeyInfo. |
| `logicproof sign-bundle --key <file> --target <triple> --source-date-epoch <s> [--source-commit <id>] <folder>` | Hashes every file and writes `SHA256SUMS` and `MANIFEST.dsse.json`. | Needs the **whole unpacked bundle folder** on the signing machine. Refuses if either file already exists. Ed25519 is deterministic (RFC 8032), so the same files and key give byte-identical output. |
| `logicproof verify-bundle --pubkey <file> <folder>` | Checks the signature against **one** trusted public key, then checks every file. | There is **no key delegation** (root to signing key), no expiry and no revocation list in the verifier. A customer pins exactly one key. |
| `deploy/bundle/build-bundle.sh --key <file>` / `just bundle key=<file>` | Builds, then calls `sign-bundle`. | The key must be on the build machine at build time. Without `--key`, a throwaway TEST key signs the bundle and the build warns. Keys are never read from the repository. |
| `lp_evidence::Signer` trait | `sign(message) -> [u8; 64]` | Designed for a PKCS#11 token or a signing module later (doc comment in `keys.rs`). Only the file-based `FileSigner` exists today. |

Consequences:
- An offline signing ceremony works today, in one of two ways:
  - **(i)** Run `build-bundle.sh --key` on the offline machine. Build dependencies must be cached
    there: the deploy/README says no network is needed once they are.
  - **(ii)** Build online with the TEST key and copy the archive to the offline machine. There,
    unpack it, delete `MANIFEST.dsse.json` and `SHA256SUMS`, and run `sign-bundle` with the
    target, epoch and commit from the test manifest. Then repack with the exact `tar`/`gzip`
    flags of `build-bundle.sh` and regenerate the `.sha256`.

  (ii) is error-prone. A small "build unsigned, sign later" mode in `build-bundle.sh` would
  remove the manual steps. That script belongs to the deploy workstream, so this is only a
  proposal.
- "Offline root + expiring signing key" (ADR-0012) and "signed revocation / successor"
  (SR-106) need **new code**: a delegation statement and verifier support. See §4.
- "Hardware token" needs a new `Signer` implementation and a token dependency (licence check
  per DP-1). See §3 option C.

## 3. Options

### A. One offline Ed25519 key, file-based, two custodians (works today, no code)
- Generate the key on a dedicated offline machine with full-disk encryption, using
  `logicproof keygen` from a reviewed build. Write the fingerprint down in a signed ceremony
  record (SECURE_DEVELOPMENT §12.3).
- Keep two encrypted copies of the key file on removable media, in two locations: for example
  a safe at the office and a bank deposit box. The encryption tool is to be chosen (e.g. LUKS
  or age), `UNVERIFIED` for our process. Media and passphrase are held by different people, so
  that signing needs both: this is the two-person rule.
- Signing: ceremony (i) or (ii) above. A second person rebuilds the same commit and checks that
  `SHA256SUMS` matches before the signature leaves the room. This works because builds on one
  machine are reproducible (deploy/README "Building a bundle"). Cross-machine
  reproducibility has not been compared yet.
- Pros: no code change. Small attack surface. Matches what verify-bundle does today.
- Cons: the key never expires. Rotating it means every customer must re-pin out of band. A
  stolen key can only be revoked by notices, and offline customers may never see them. The key
  sits unencrypted in RAM and on the offline disk while signing. SR-101 asks for hardware
  tokens, so this option is a partial departure from SR-101.

### B. Offline root key + expiring signing key (ADR-0012 design; needs code)
- The root key (offline, rarely used) signs a **delegation statement**: the signing key's
  public key, a validity window and the allowed purpose (`bundle`). Customers pin only the root
  fingerprint.
- Code changes needed:
  - a delegation statement type in `lp-evidence` (DSSE, like the others);
  - `logicproof delegate-key --root <key> --subkey <pub> --not-after <date>`;
  - `sign-bundle` writes the delegation into the bundle;
  - `verify-bundle --root <pub>` checks the chain.

  Expiry against SOURCE_DATE_EPOCH, not wall-clock time, because customer hosts may be
  offline with wrong clocks. That choice needs an ADR. Revocation and successor notices
  (SR-106) fit the same statement type.
- Pros: the signing key can rotate on a schedule, e.g. yearly, without customers re-pinning.
  The root is exposed only at delegation ceremonies. This is the design ADR-0012 already
  assumes.
- Cons: about one milestone task of code, tests and fuzzing (new parser input). It adds a
  verification path that must be reviewed by two people (SECURE_DEVELOPMENT CR-2: signing).

### C. Hardware token for the root and/or signing key
- The key is generated inside a token and cannot be exported. The token PIN plus physical
  possession give the two-person split.
- Ed25519 support differs by token and firmware. Which tokens sign Ed25519 through a
  standard interface (PKCS#11 or OpenPGP card) is `UNVERIFIED` and must be checked against
  the vendor's documentation before buying. If a token supports only ECDSA P-256, ADR-0009
  (Ed25519) would need an amendment, and every verifier with it.
- Backup: a non-exportable key cannot be copied. Either (a) generate the key outside and
  import it into two tokens, which weakens "never exported", or (b) use two tokens with two
  independent root keys, both pinned by customers. (b) needs B-style multi-key verification.
- Pros: meets SR-101 literally. Theft of a file or disk no longer means theft of the key.
- Cons: needs a token `Signer` with FFI or a vendor library, a new dependency (licence and
  supply-chain review), and a purchase. The token must sit on the offline signing machine.

### D. Two-person rule: procedure vs. cryptography
- **Procedural** (works with A, B or C): two named custodians. Founder and deputy are the
  roles VULNERABILITY_HANDLING §11 already names. Split media and passphrase (or token and
  PIN). Ceremony log with date, people, commit, fingerprints and bundle hash. An independent
  rebuild check before signing.
- **Cryptographic** (2-of-2 signatures, the verifier needs both): needs verifier changes like
  B. It doubles the custody effort. Not proposed for pilots.

## 4. Recommendation (proposal)

1. **Before the first pilot bundle (no code change): option A plus procedural D.** Generate
   one Ed25519 key in a recorded ceremony on an offline machine and treat it from day one as
   the future **root** key. Keep two encrypted copies with media and passphrase split between
   two custodians. Sign pilot bundles with ceremony (i) and an independent rebuild check.
   Publish the fingerprint out of band (contract, delivery note, operator guide, phone
   confirmation). Pilot customers pin this key.
2. **Before general availability: option B.** Implement delegation in `lp-evidence` and the
   CLI. The key from step 1 becomes the root and signs a one-year signing key. Pilot customers
   keep their pin, so no re-pinning is needed. Add the successor and revocation statements
   (SR-106) at the same time.
3. **Option C for the root once a token is verified.** Choose a token with verified Ed25519
   support and a licence-compatible interface, and move the root onto it. This can happen
   with step 2 or later. Keep the Windows Authenticode HSM certificate separate (L-02).
4. Ask the deploy workstream for a "build unsigned, sign separately" mode in `build-bundle.sh`,
   so the signing machine does not need the build toolchain.

Why this order: it lets pilots start with tools that exist and have been reviewed. It keeps
the pilot pin valid through the later move to B and C. It puts the new verification code (B)
through a normal milestone with fuzzing and two reviewers, instead of rushing it before
pilots.

## 5. Decisions needed from the founder
- [ ] Accept, change or reject the recommendation in §4.
- [ ] Name the two custodians and the two storage locations.
- [ ] Choose the media encryption tool and the offline signing machine.
- [ ] Choose the channels for publishing the fingerprint (contract annex, operator guide, website).
- [ ] Set the rotation period for the signing key in option B (proposed: 1 year).
- [ ] Budget for hardware tokens (option C) and the Authenticode certificate (L-02).

When decided, record the decision as an ADR that amends ADR-0012 "Keys". Then update the
"Release signing key" row in deploy/README "Keys", which says "open supplier decision" today.
