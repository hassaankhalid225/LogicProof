# Landing page draft (EN and DE)

**Owner:** founder · **Written:** 2026-12-15 · **Purpose:** a simple page that explains the pilot offer and collects pilot requests. It is not a launch page.

**Rules for this page:**
- No logos, testimonials, customer counts or statistics until they are real and approved in writing.
- No "AI-powered". No "certified", "compliant" or "guaranteed".
- Honest about the stage: the software is in development; pilots are delivered with a semi-manual method.
- Trademark notice at the bottom. No vendor logos.
- Contact form with explicit consent checkbox (this also creates lawful e-mail consent; see `ICP_AND_TARGET_LIST.md` §3). Privacy policy and imprint are required (lawyer to check).
- No tracking or analytics cookies by default. That matches our on-prem promise.

---

## EN version

### Hero

**Headline:** Know which safety functions a PLC change touches, before you accept it.

**Subhead:** LogicProof helps machine builders with the impact analysis at the acceptance of changes. It shows the safety functions affected by a code change, including through standard code, and suggests which validation tests to repeat. Your safety engineer reviews and signs the result. Your code stays on your premises.

**Primary CTA:** Request a pilot · **Secondary CTA:** See how it works

*Small line under the CTA:* Siemens S7 F-CPU first; Rockwell GuardLogix next. Pilots now open for machine builders in DACH.

### The problem (short)

> When you accept a change to a safety program, Siemens' safety manual asks you to "determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed." (SIMATIC Safety V21.1, §11.10)

Compare tools show **which blocks** changed. They do not show **which safety functions** are affected, or **which tests** you must repeat. Today that step is mostly manual work.

### Three value points

1. **See the impact, not just the diff.** Changed blocks, tags and parameters are traced to the safety functions from your risk assessment. This includes paths through standard code: mode selection, muting, HMI parameters, interlocks.
2. **Re-test what matters, and say why.** You get a suggested re-validation scope: which tests to repeat and which not, with a clear reason for each. Your engineer decides.
3. **A record you can file.** The impact analysis is documented with version identification and file hashes. It is ready to attach to your acceptance documentation and technical file.

### How it works

1. **Export:** you export the accepted and the changed project from your own TIA Portal (or Studio 5000).
2. **Map:** your safety functions (from the risk assessment) are linked to I/O, F-blocks and the standard code that feeds them. The first time, we do this with you.
3. **Analyse:** each change is traced to the safety functions it touches, directly or through unchanged code. Uncertain cases are flagged, never hidden.
4. **Review and sign:** your safety engineer reviews the evidence paths and the suggested re-tests, then signs the record. The vendor acceptance procedure stays as it is.

### Trust

- **On-premises.** Analysis runs on your laptop or server. No upload, no cloud, no telemetry.
- **Deterministic.** Same inputs, same results. Every finding links to the exact code location and the reason.
- **Decision support, not certification.** LogicProof does not certify conformity and does not replace the Siemens or Rockwell acceptance procedure. A qualified person at your company decides.
- **Respects vendor rules.** We read exports you create with your own licensed tools. We do not break know-how protection.
- **Machinery Regulation context.** From 20 January 2027, the EU Machinery Regulation (EU) 2023/1230 applies, including Annex III 1.1.9 and 1.2.1. LogicProof helps you keep clear records of safety-software changes. The identification and intervention logging required on the machine itself remain functions of your machine.

### FAQ

**Does my code leave my company?**
No. In pilots we work on your laptop or engineering PC, on site, under NDA. Nothing is uploaded.

**Is this a certification or a TÜV/notified-body approval?**
No. It is a supporting analysis that your responsible person reviews. It can help you prepare for audits, but it does not replace them.

**Which platforms do you support?**
Siemens S7 F-CPUs with TIA Portal first. Rockwell GuardLogix with Studio 5000 is next. Others, such as CODESYS and TwinCAT, are planned later, based on demand.

**Do you use AI?**
The impact analysis is rule-based and explainable. We do not use cloud AI on your code.

**We already use Git / a backup tool. Why this?**
Version control shows that something changed, and who changed it. LogicProof shows what the change means for your safety functions and re-tests. It is meant to work next to your existing tools.

**Does this replace the safety printout or the F-signature?**
No. Those remain the basis of your acceptance. LogicProof adds the impact analysis and the re-test reasoning.

**What about know-how-protected blocks?**
They are treated as black boxes with their interface. The report shows clearly where the analysis could not look inside.

**What does a pilot involve?**
8 weeks, one machine type, 2–3 real changes, about 15–20 hours of your team's time, and a fixed price. You get an impact-analysis report and a clear result against agreed success criteria. See the one-page pilot offer.

**Is the product finished?**
Not yet. We are working with a small number of pilot customers now. Pilot results shape the product.

### CTA section

**Headline:** Try it on one real change.

**Text:** An 8-week pilot on one machine type. On your premises, under NDA, fixed price. If the report does not help your team, you will know in 8 weeks.

**Form fields:**
- name;
- company;
- role;
- e-mail;
- phone (optional);
- safety platform (Siemens F / GuardLogix / other);
- message (optional);
- checkbox: "I agree that LogicProof may contact me by e-mail about this request. Privacy policy."

**Button:** Request a pilot

### Footer

Imprint · Privacy policy · Contact

*Siemens, SIMATIC and TIA Portal are trademarks of Siemens AG. Rockwell Automation, Studio 5000 and GuardLogix are trademarks of Rockwell Automation, Inc. LogicProof is not affiliated with, endorsed by or sponsored by these companies.*

---

## DE version

### Hero

**Überschrift:** Wissen, welche Sicherheitsfunktionen eine SPS-Änderung berührt, bevor Sie sie abnehmen.

**Unterzeile:** LogicProof unterstützt Maschinenbauer bei der Auswirkungsanalyse im Rahmen der Abnahme von Änderungen. Es zeigt, welche Sicherheitsfunktionen von einer Code-Änderung betroffen sind (auch über Standardcode), und schlägt vor, welche Validierungstests wiederholt werden sollten. Ihr Sicherheitsingenieur prüft und gibt das Ergebnis frei. Ihr Code bleibt in Ihrem Haus.

**Primärer Button:** Pilotprojekt anfragen · **Sekundärer Button:** So funktioniert es

*Kleine Zeile darunter:* Zuerst Siemens S7 F-CPU, danach Rockwell GuardLogix. Pilotprojekte für Maschinenbauer in der DACH-Region.

### Das Problem (kurz)

> Bei der Abnahme von Änderungen am Sicherheitsprogramm verlangt das Siemens-Handbuch, die von den Änderungen betroffenen sicherheitsrelevanten Projektdaten zu ermitteln (Auswirkungsanalyse), ausdrücklich auch solche, die nicht geändert wurden. (SIMATIC Safety V21.1, Kap. 11.10)

*(Note: this is a paraphrase of the verified English text. Before publishing, quote the German edition verbatim or keep the paraphrase without quotation marks.)*

Vergleichsfunktionen zeigen, **welche Bausteine** sich geändert haben. Sie zeigen nicht, **welche Sicherheitsfunktionen** betroffen sind und **welche Tests** Sie wiederholen müssen. Heute ist dieser Schritt weitgehend Handarbeit.

### Drei Nutzenversprechen

1. **Die Auswirkung sehen, nicht nur den Unterschied.** Geänderte Bausteine, Variablen und Parameter werden den Sicherheitsfunktionen aus Ihrer Risikobeurteilung zugeordnet, auch über Pfade im Standardcode wie Betriebsartenwahl, Muting, HMI-Parameter und Verriegelungen.
2. **Gezielt nachtesten, mit Begründung.** Sie erhalten einen Vorschlag für den Umfang der Re-Validierung: welche Tests zu wiederholen sind und welche nicht, jeweils mit nachvollziehbarer Begründung. Die Entscheidung trifft Ihr Ingenieur.
3. **Ein Dokument für Ihre Akte.** Die Auswirkungsanalyse wird mit Versionskennung und Datei-Hashes dokumentiert, bereit für Ihre Abnahmedokumentation und die technischen Unterlagen.

### So funktioniert es

1. **Exportieren:** Sie exportieren das abgenommene und das geänderte Projekt aus Ihrem eigenen TIA Portal (oder Studio 5000).
2. **Zuordnen:** Ihre Sicherheitsfunktionen aus der Risikobeurteilung werden mit E/A, F-Bausteinen und dem versorgenden Standardcode verknüpft. Beim ersten Mal machen wir das gemeinsam mit Ihnen.
3. **Analysieren:** Jede Änderung wird zu den Sicherheitsfunktionen verfolgt, die sie direkt oder über unveränderten Code berührt. Unsichere Fälle werden markiert, nie ausgeblendet.
4. **Prüfen und freigeben:** Ihr Sicherheitsingenieur prüft die Nachweispfade und die vorgeschlagenen Wiederholungstests und gibt das Dokument frei. Das Abnahmeverfahren des Steuerungsherstellers bleibt unverändert.

### Vertrauen

- **On-Premises.** Die Analyse läuft auf Ihrem Laptop oder Server. Kein Upload, keine Cloud, keine Telemetrie.
- **Deterministisch.** Gleiche Eingaben, gleiche Ergebnisse. Jede Feststellung verweist auf die genaue Code-Stelle und die Begründung.
- **Entscheidungsunterstützung, keine Zertifizierung.** LogicProof bescheinigt keine Konformität und ersetzt nicht das Abnahmeverfahren von Siemens oder Rockwell. Die Entscheidung trifft eine fachkundige Person in Ihrem Unternehmen.
- **Herstellerregeln werden eingehalten.** Wir lesen Exporte, die Sie mit Ihren eigenen lizenzierten Werkzeugen erstellen. Know-how-Schutz wird nicht umgangen.
- **Kontext Maschinenverordnung.** Ab dem 20. Januar 2027 gilt die EU-Maschinenverordnung (EU) 2023/1230, einschließlich Anhang III 1.1.9 und 1.2.1. LogicProof hilft Ihnen, Änderungen an Sicherheitssoftware nachvollziehbar zu dokumentieren. Die geforderte Identifikation und Protokollierung von Eingriffen an der Maschine selbst bleibt eine Funktion Ihrer Maschine.

### Häufige Fragen

**Verlässt mein Code das Unternehmen?**
Nein. In Pilotprojekten arbeiten wir auf Ihrem Laptop oder Engineering-PC, vor Ort und unter NDA. Es wird nichts hochgeladen.

**Ist das eine Zertifizierung oder eine Freigabe durch TÜV bzw. eine benannte Stelle?**
Nein. Es ist eine unterstützende Analyse, die Ihre verantwortliche Person prüft. Sie kann bei der Vorbereitung auf Prüfungen helfen, ersetzt diese aber nicht.

**Welche Plattformen werden unterstützt?**
Zuerst Siemens S7 F-CPUs mit TIA Portal, danach Rockwell GuardLogix mit Studio 5000. Weitere Plattformen wie CODESYS oder TwinCAT folgen später, je nach Nachfrage.

**Nutzen Sie KI?**
Die Auswirkungsanalyse ist regelbasiert und nachvollziehbar. Wir setzen keine Cloud-KI auf Ihren Code ein.

**Wir nutzen bereits Git bzw. ein Backup-Werkzeug. Wozu das?**
Die Versionsverwaltung zeigt, dass sich etwas geändert hat und wer es geändert hat. LogicProof zeigt, was die Änderung für Ihre Sicherheitsfunktionen und Wiederholungstests bedeutet. Es soll neben Ihren bestehenden Werkzeugen arbeiten.

**Ersetzt das den Sicherheitsausdruck oder die F-Signatur?**
Nein. Diese bleiben die Grundlage Ihrer Abnahme. LogicProof ergänzt die Auswirkungsanalyse und die Begründung für die Wiederholungstests.

**Was ist mit know-how-geschützten Bausteinen?**
Sie werden als Black Box mit ihrer Schnittstelle behandelt. Der Bericht zeigt klar, wo die Analyse nicht hineinsehen konnte.

**Wie läuft ein Pilotprojekt ab?**
8 Wochen, ein Maschinentyp, 2–3 reale Änderungen, etwa 15–20 Stunden Aufwand für Ihr Team und ein Festpreis. Sie erhalten einen Bericht zur Auswirkungsanalyse und eine klare Bewertung anhand vereinbarter Erfolgskriterien. Details im einseitigen Pilotangebot.

**Ist das Produkt fertig?**
Noch nicht. Wir arbeiten derzeit mit wenigen Pilotkunden. Die Ergebnisse der Pilotprojekte fließen direkt in das Produkt ein.

### CTA-Bereich

**Überschrift:** Testen Sie es an einer realen Änderung.

**Text:** Ein 8-wöchiges Pilotprojekt für einen Maschinentyp. Bei Ihnen vor Ort, unter NDA, zum Festpreis. Wenn der Bericht Ihrem Team nicht hilft, wissen Sie es nach 8 Wochen.

**Formularfelder:**
- Name;
- Unternehmen;
- Funktion;
- E-Mail;
- Telefon (optional);
- Sicherheitsplattform (Siemens F / GuardLogix / andere);
- Nachricht (optional);
- Checkbox: „Ich bin einverstanden, dass LogicProof mich zu dieser Anfrage per E-Mail kontaktiert. Datenschutzerklärung."

**Button:** Pilotprojekt anfragen

### Fußzeile

Impressum · Datenschutz · Kontakt

*Siemens, SIMATIC und TIA Portal sind Marken der Siemens AG. Rockwell Automation, Studio 5000 und GuardLogix sind Marken der Rockwell Automation, Inc. LogicProof steht in keiner Verbindung zu diesen Unternehmen und wird von ihnen weder unterstützt noch gesponsert.*

---

## Checks before publishing

- [ ] Siemens quote checked against the manual edition named (EN verified; DE edition still to check)
- [ ] Legal: imprint, privacy policy, consent text, trademark notice (lawyer)
- [ ] FS advisor reads the page for wrong or overconfident safety wording
- [ ] Every claim on the page can be delivered in a pilot today
- [ ] No analytics or tracking without consent
- [ ] Test: show the page to 3 interviewees and ask "What do you think this does?". If they cannot say it in one sentence, rewrite the hero.
