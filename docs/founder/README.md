# Founder packets: the human tasks before the first pilot

Everything an agent can do for the first pilot is done or in progress (`docs/STATUS.md`).
What is left needs a person: a payment, a signature, a real VM, a real screen reader, a
native German speaker, a lawyer, a purchase. Each packet below makes one of those tasks as
short as possible: what it is for, who should do it, how long it takes (ESTIMATE), the exact
steps, what to send back, and which condition it closes.

Start with [pilot-readiness.md](pilot-readiness.md). It lists every open item, its owner,
its order and what "done" looks like.

| Packet | For whom | Time (ESTIMATE) | Closes |
|---|---|---|---|
| [pilot-readiness.md](pilot-readiness.md) | Founder | 15 min to read | Overview of all open ADR-0030 conditions and founder items |
| [vm-install-session.md](vm-install-session.md) | Founder or an IT person with a VM host | 1 h per distribution | ADR-0030 condition 1 (fresh install on a clean machine) |
| [screen-reader-test.md](screen-reader-test.md) | A screen-reader user or accessibility tester | 3–4 h per screen reader and browser pair | ADR-0027 condition 1, ADR-0030 condition 5 (manual accessibility pass) |
| [german-review/README.md](german-review/README.md) | A native German functional-safety engineer | 1–2 days for all 1,657 texts; 3–4 h for the web app only | ADR-0027 / ADR-0030 condition 5 (German review), UX-Q08, UX-Q11 |
| [lawyer-brief.md](lawyer-brief.md) | Founder, then counsel | 30 min to send; counsel's time is theirs | P0 items of `docs/legal/OPEN_QUESTIONS.md` |
| [standards-and-purchases.md](standards-and-purchases.md) | Founder | 30 min to order | Research gaps 4a/4b; ISO/IEC clause wording |
| [pilot-customer-pack.md](pilot-customer-pack.md) | Founder, then the pilot customer | 1 h to prepare; customer effort see packet | First concierge pilot (NDA, real exports) |

Rules that apply to every packet:

- **Decision support, not certification.** LogicProof flags, suggests and records evidence.
  A qualified person at the customer decides. No packet asks anyone to say otherwise.
- **Customer code stays at the customer.** Nothing in these packets sends customer exports
  to us or to any cloud service.
- **Facts are sourced.** Every outside fact has a URL and the date it was read
  (2026-12-17 unless stated). Anything we could not check is marked `UNVERIFIED`.
- **What to send back** goes to the lead engineer (the Claude Code session) as files or
  pasted text. The lead updates `docs/STATUS.md` and the ADRs; please do not edit them in
  the packets.
