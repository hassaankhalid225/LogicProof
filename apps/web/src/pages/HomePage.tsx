import { Localized } from "@fluent/react";

type Verdict = { id: string; glyph: string; className: string };

// Glyphs give a non-colour channel for each verdict (DESIGN_SYSTEM §2.3, §7.4).
const VERDICTS: readonly Verdict[] = [
  { id: "verdict-affected", glyph: "▲", className: "lp-verdict lp-verdict--affected" },
  { id: "verdict-not-affected", glyph: "○", className: "lp-verdict lp-verdict--not-affected" },
  {
    id: "verdict-unknown",
    glyph: "?",
    className: "lp-verdict lp-verdict--unknown lp-pattern-unknown",
  },
];

/** Placeholder landing page for the foundation build. */
export function HomePage() {
  return (
    <main className="lp-main" id="main">
      <Localized id="home-heading">
        <h2>Which safety functions does this change touch?</h2>
      </Localized>
      <Localized id="home-intro">
        <p className="lp-prose">…</p>
      </Localized>

      <section className="lp-card" aria-labelledby="status-title">
        <Localized id="home-status-title">
          <h3 id="status-title">Status</h3>
        </Localized>
        <Localized id="home-status-body">
          <p className="lp-prose">…</p>
        </Localized>
      </section>

      <section className="lp-card" aria-labelledby="verdicts-title">
        <Localized id="home-verdicts-title">
          <h3 id="verdicts-title">Verdicts</h3>
        </Localized>
        <ul className="lp-verdicts">
          {VERDICTS.map((v) => (
            <li key={v.id} className={v.className}>
              <span aria-hidden="true">{v.glyph}</span>
              <Localized id={v.id}>
                <span>{v.id}</span>
              </Localized>
            </li>
          ))}
        </ul>
      </section>
    </main>
  );
}
