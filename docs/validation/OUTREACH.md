# Outreach messages (EN and DE)

**Owner:** founder · **Written:** 2026-12-15 · **Use with:** `ICP_AND_TARGET_LIST.md` (who, where, legal hygiene) and `INTERVIEW_GUIDE.md` (what to ask)

## 0. Principles

1. **Lead with their work, not our product.** The hook is a real, verified sentence from the Siemens safety manual. SIMATIC Safety V21.1 (11/2026), §11.10 "Acceptance of Changes", step 2: *"From these changes, determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed."* Source: `docs/research/04-competition.md` [S28], lead-verified. Most safety engineers know this step and know it is manual.
2. **Ask for experience, not for a meeting about a product.** In the discovery phase we really are not selling. Say so only while it is true.
3. **No AI words, no fear marketing, no fake urgency.** Do not write "AI-powered", "revolutionary" or "Are you ready for 2027?". The 20 Jan 2027 date may appear as a fact, never as a threat.
4. **Short.** One idea per message. One clear question. Easy to answer from a phone.
5. **Sie-Form in German.** Use "Herr/Frau + surname" in DACH unless the person writes "Du" first. Many engineers on LinkedIn use "Du"; mirror them.
6. **Never claim** that LogicProof certifies, guarantees, is approved by Siemens/TÜV/DGUV, or already has customers.
7. **Legal:** in Germany, e-mail only with consent or prior contact (see `ICP_AND_TARGET_LIST.md` §3). LinkedIn connection notes are **max 200 characters** (LinkedIn Help, accessed 2026-12-15).

### The "busy safety engineer" test (apply to every message before sending)

| # | Question | Pass if… |
|---|---|---|
| 1 | Can they read it in 10 seconds? | ≤ 4 short sentences (connection notes ≤ 200 characters) |
| 2 | Is it about **their** problem in **their** words? | Mentions Abnahme / acceptance of changes, impact analysis, re-tests, F-CPU |
| 3 | Is it credible? | Cites the Siemens manual step correctly; no buzzwords; no exaggeration |
| 4 | Is the ask small and clear? | One question, or 20–30 minutes, with an easy "no" |
| 5 | Is there something in it for them? | Summary of what other teams do (anonymised), or a free sample analysis later |
| 6 | Does it sound like a human? | Would you send it to a former colleague? |

Each message below has a short **self-check**. Placeholders are in `{curly braces}`. Connection-note lengths were checked with a script on 2026-12-15: 155–178 characters with the placeholder text. A real name up to about 20 characters still fits under 200. Check again after editing.

---

## 1. LinkedIn connection notes (≤ 200 characters)

### 1.1 To a functional-safety / controls engineer

**EN (A)**
```
Hi {First}, I'm researching how machine builders do the impact analysis when safety PLC code changes after FAT. I'm not selling anything. Could I learn from your experience?
```
**DE (A)**
```
Guten Tag Herr {Name}, ich untersuche, wie Maschinenbauer bei Änderungen am Sicherheitsprogramm die Auswirkungsanalyse machen. Kein Verkauf. Darf ich von Ihrer Erfahrung lernen?
```
*Self-check:* specific (impact analysis, after FAT), honest, small ask. **Pass.**

**EN (B), referencing the Siemens step**
```
Hi {First}, Siemens' safety manual says the impact analysis at change acceptance must include unchanged data. I'm studying how teams do that in practice. Open to connect?
```
**DE (B)**
```
Guten Tag Frau {Name}, laut Siemens-Handbuch umfasst die Auswirkungsanalyse bei der Abnahme von Änderungen auch unveränderte Daten. Wie machen Sie das in der Praxis?
```
*Self-check:* the DE (B) note asks a question in the note itself. That works well with engineers. **Pass.**

### 1.2 To a head of controls / engineering manager

**EN**
```
Hi {First}, I'm talking to heads of controls about how much time safety re-validation after code changes really takes. 20 min of your view would help me a lot. Open to connect?
```
**DE**
```
Guten Tag Herr {Name}, ich spreche mit Leitern Steuerungstechnik darüber, wie viel Zeit die Re-Validierung nach Änderungen am Sicherheitsprogramm kostet. Darf ich mich vernetzen?
```
*Self-check:* uses their metric (time). **Pass.**

### 1.3 To a CE coordinator

**EN**
```
Hi {First}, I'm researching how CE teams will document safety-software changes under MR Annex III 1.1.9/1.2.1 from Jan 2027. Could I ask you two questions?
```
**DE**
```
Guten Tag Frau {Name}, ich untersuche, wie CE-Teams Änderungen an Sicherheitssoftware nach MVO Anhang III 1.1.9/1.2.1 dokumentieren. Darf ich Ihnen zwei Fragen stellen?
```
*Self-check:* concrete clause; small ask. **Pass.**

---

## 2. LinkedIn follow-ups (after they accept)

### 2.1 Message 1: right after accepting (day 0–1)

**EN**
> Thanks for connecting, {First}.
>
> Short context: I'm an engineer building a tool for one step that is still manual everywhere. Siemens' safety manual (§11.10, acceptance of changes) asks you to "determine the safety-related project data affected" by a change, including data that was not changed.
>
> I want to understand how teams really do this today before I build anything. Could you spare 20–30 minutes in the next two weeks? No pitch. I'll share an anonymised summary of what I learn from other machine builders.

**DE**
> Danke für die Vernetzung, Herr {Name}.
>
> Kurz zum Hintergrund: Ich bin Ingenieur und arbeite an einem Werkzeug für einen Schritt, der überall noch manuell ist. Das Siemens-Sicherheitshandbuch (Kap. 11.10, Abnahme von Änderungen) verlangt, die von einer Änderung betroffenen sicherheitsrelevanten Projektdaten zu ermitteln, auch solche, die gar nicht geändert wurden.
>
> Bevor ich etwas baue, möchte ich verstehen, wie Teams das heute tatsächlich machen. Hätten Sie in den nächsten zwei Wochen 20–30 Minuten Zeit? Kein Verkaufsgespräch. Im Gegenzug teile ich gern eine anonymisierte Zusammenfassung dessen, was ich von anderen Maschinenbauern lerne.

*Note:* the German quote is the founder's paraphrase of the verified English text. Before quoting the German manual verbatim, check the German V21.1 edition.

*Self-check:* explains why, cites the source, gives something back. **Pass.** It is 4 short paragraphs; cut the second if the person is very senior.

### 2.2 Message 2: if no reply after 5–7 days

**EN**
> Hi {First}, one quick question instead of a call, if that's easier: when you last changed safety-related code after FAT, how did you decide which validation tests to repeat? One line is enough. It helps me a lot.

**DE**
> Guten Tag Herr {Name}, eine kurze Frage statt eines Termins, falls das einfacher ist: Als Sie zuletzt nach der FAT sicherheitsrelevanten Code geändert haben, wie haben Sie entschieden, welche Validierungstests wiederholt werden? Eine Zeile genügt und hilft mir sehr.

*Self-check:* answerable in one line; past behaviour (Mom Test). **Pass.**

### 2.3 Message 3: final, after another 7–10 days

**EN**
> Hi {First}, I won't keep writing. If this topic ever becomes urgent (a new series for 2027, a notified-body review, a big field change), I'm happy to talk. Thanks either way.

**DE**
> Guten Tag Herr {Name}, ich möchte nicht weiter stören. Falls das Thema einmal dringend wird, etwa bei einer neuen Baureihe für 2027, einer Baumusterprüfung oder einer größeren Änderung im Feld, melden Sie sich gern. Vielen Dank in jedem Fall.

*Self-check:* polite exit; leaves a door open; names triggers they will recognise. **Pass.**

### 2.4 If they reply "send me info"

**EN**
> Happy to. Honestly, there is no brochure yet: I'm still learning before building. The short version: a tool that shows which safety functions a code change touches, including through standard code, and which validation tests to repeat. Output is a record your safety engineer reviews and signs. It is decision support, not certification, and your code stays on your premises. Would 20 minutes help to see if this is relevant for you?

**DE**
> Gern. Ehrlich gesagt gibt es noch keine Broschüre, denn ich lerne noch, bevor ich baue. Kurzfassung: ein Werkzeug, das zeigt, welche Sicherheitsfunktionen eine Code-Änderung berührt (auch über Standardcode) und welche Validierungstests wiederholt werden sollten. Ergebnis ist ein Dokument, das Ihr Sicherheitsingenieur prüft und freigibt. Entscheidungsunterstützung, keine Zertifizierung; Ihr Code bleibt bei Ihnen. Wären 20 Minuten hilfreich, um zu sehen, ob das für Sie relevant ist?

---

## 3. Cold e-mail sequence (3 steps)

> **Use only where lawful** (see `ICP_AND_TARGET_LIST.md` §3). In Germany, do not send to people with no prior contact or consent. Good uses: after a fair meeting, after a LinkedIn reply agreeing to e-mail, after an introduction, or in countries where a lawyer has confirmed B2B cold e-mail is allowed. Always add your full identity and an easy opt-out line.

### 3.1 E-mail 1 (day 0)

**EN**
**Subject:** Impact analysis at safety change acceptance: how do you do it?

> Dear Mr/Ms {Surname},
>
> When safety-related code on an F-CPU changes, Siemens' safety manual (V21.1, §11.10, step 2) asks the user to determine the safety-related project data affected by the change: "This can also be safety-related project data that has not been changed."
>
> The compare tools show which blocks changed. They do not show which safety functions are affected, or which validation tests to repeat. From what I have read so far, this step is mostly manual: experience, cross-references and spreadsheets.
>
> I am researching how machine builders handle this today, before building anything. Would you have 20–30 minutes in the next weeks to tell me how your team does it? I will share an anonymised summary of the results.
>
> Kind regards,
> {Founder name} · {phone} · {company/address}
> If you prefer not to receive further e-mails from me, just reply "no" and I will not write again.

**DE**
**Betreff:** Auswirkungsanalyse bei der Abnahme von Änderungen: wie machen Sie das?

> Sehr geehrter Herr {Nachname},
>
> wenn sich sicherheitsrelevanter Code auf einer F-CPU ändert, verlangt das Siemens-Sicherheitshandbuch (V21.1, Kap. 11.10, Schritt 2) vom Anwender, die betroffenen sicherheitsrelevanten Projektdaten zu ermitteln, ausdrücklich auch solche, die nicht geändert wurden.
>
> Die Vergleichsfunktionen zeigen, welche Bausteine sich geändert haben. Sie zeigen nicht, welche Sicherheitsfunktionen betroffen sind und welche Validierungstests wiederholt werden sollten. Nach allem, was ich bisher gelesen habe, ist dieser Schritt weitgehend manuell: Erfahrung, Querverweise und Tabellen.
>
> Bevor ich etwas entwickle, möchte ich verstehen, wie Maschinenbauer das heute lösen. Hätten Sie in den nächsten Wochen 20–30 Minuten Zeit, mir zu schildern, wie Ihr Team vorgeht? Eine anonymisierte Zusammenfassung der Ergebnisse stelle ich Ihnen gern zur Verfügung.
>
> Mit freundlichen Grüßen
> {Name} · {Telefon} · {Firma/Anschrift}
> Wenn Sie keine weiteren E-Mails von mir wünschen, antworten Sie einfach mit „nein", dann schreibe ich nicht mehr.

*Self-check:*
- Opens with their duty, cites a verifiable source, honest about the research phase, small ask, gives something back. **Pass.**
- Risk: "From what I have read so far, this step is mostly manual" must stay true. Update it once interviews give real data.
- Do **not** turn it into a statistic ("80% of teams…") without data.

### 3.2 E-mail 2 (day 4–6): one-question version

**EN**
**Subject:** Re: Impact analysis at safety change acceptance

> Dear Mr/Ms {Surname},
>
> If a call is too much, one line would already help: **after your last safety-code change, how long did the acceptance take, and how did you choose the re-tests?**
>
> Kind regards, {Founder name}

**DE**
**Betreff:** AW: Auswirkungsanalyse bei der Abnahme von Änderungen

> Sehr geehrter Herr {Nachname},
>
> falls ein Gespräch zu viel ist, hilft mir schon eine Zeile: **Wie lange hat die Abnahme Ihrer letzten Änderung am Sicherheitsprogramm gedauert, und wie haben Sie die Wiederholungstests ausgewählt?**
>
> Mit freundlichen Grüßen {Name}

*Self-check:* one question, past behaviour, answerable from a phone. **Pass.**

### 3.3 E-mail 3 (day 12–14): close the loop and give value

**EN**
**Subject:** Last note, plus a short summary

> Dear Mr/Ms {Surname},
>
> This is my last e-mail on this. So far I have spoken with {N} controls and safety engineers about accepting changes to safety programs. The most common points were:
> - {anonymised finding 1}
> - {anonymised finding 2}
>
> If this becomes relevant for you (a new machine series for 2027, a type-examination, a larger field change), I'd be glad to talk.
>
> Kind regards, {Founder name}

**DE**
**Betreff:** Letzte Nachricht und eine kurze Zusammenfassung

> Sehr geehrter Herr {Nachname},
>
> dies ist meine letzte E-Mail zu dem Thema. Bisher habe ich mit {N} Steuerungs- und Sicherheitsingenieuren über die Abnahme von Änderungen an Sicherheitsprogrammen gesprochen. Die häufigsten Punkte waren:
> - {anonymisierte Erkenntnis 1}
> - {anonymisierte Erkenntnis 2}
>
> Falls das Thema für Sie relevant wird, etwa bei einer neuen Baureihe für 2027, einer Baumusterprüfung oder einer größeren Änderung im Feld, spreche ich gern mit Ihnen.
>
> Mit freundlichen Grüßen {Name}

*Self-check:* gives real value. **Only send once you have ≥5 interviews**, so that the findings are real. Never invent findings. **Pass** under that condition.

---

## 4. Warm introduction request

### 4.1 Message to the mutual contact

**EN**
> Hi {Contact},
>
> Could you introduce me to {Target name} at {Company}? I'm researching how machine builders handle the impact analysis and re-tests when safety PLC code changes. I'd like 20–30 minutes of {Target}'s experience. It's not a sales call.
>
> Below is a short text you can forward as it is. If it doesn't feel right, no problem at all.
>
> Thanks!
> {Founder}

**DE**
> Hallo {Kontakt},
>
> könntest Du mich mit {Zielperson} bei {Firma} bekannt machen? Ich untersuche, wie Maschinenbauer die Auswirkungsanalyse und die Wiederholungstests bei Änderungen am Sicherheitsprogramm handhaben, und würde gern 20–30 Minuten von {Zielperson}s Erfahrung lernen. Kein Verkaufsgespräch.
>
> Unten ein kurzer Text, den Du einfach weiterleiten kannst. Falls es nicht passt, ist das völlig in Ordnung.
>
> Danke Dir!
> {Gründer}

*(Use "Du" or "Sie" to match your real relationship with the contact.)*

### 4.2 Forwardable blurb (for the contact to send on)

**EN**
> {Founder} is an engineer researching one step in safety-program changes that is still manual: finding which safety functions a change affects (also through standard code) and which validation tests to repeat. He/she is not selling yet and would like 20–30 minutes of your experience. In return you get an anonymised summary of how other machine builders do it.

**DE**
> {Gründer} ist Ingenieur und untersucht einen Schritt bei Änderungen an Sicherheitsprogrammen, der noch weitgehend manuell ist: herauszufinden, welche Sicherheitsfunktionen von einer Änderung betroffen sind (auch über Standardcode) und welche Validierungstests wiederholt werden müssen. Er/Sie verkauft noch nichts und würde gern 20–30 Minuten von Ihrer Erfahrung lernen. Im Gegenzug erhalten Sie eine anonymisierte Zusammenfassung, wie andere Maschinenbauer vorgehen.

*Self-check:* short, forwardable, no product hype. **Pass.**

---

## 5. Message after a trade-fair conversation (creates documented prior contact)

**EN**
> Dear Mr/Ms {Surname}, thank you for the conversation at {Fair} on {date} about accepting changes to safety programs. As agreed, here is my contact. Would {two date options} work for the 30-minute call? Kind regards, {Founder}

**DE**
> Sehr geehrte Frau {Nachname}, vielen Dank für das Gespräch auf der {Messe} am {Datum} zur Abnahme von Änderungen an Sicherheitsprogrammen. Wie besprochen, hier meine Kontaktdaten. Passt Ihnen {zwei Terminvorschläge} für das 30-minütige Gespräch? Mit freundlichen Grüßen {Name}

Log `email_consent = fair-contact` and the date in `targets.csv`.

---

## 6. Partnering message to functional-safety consultancies

**Why partner:**
- Consultancies do risk assessments, validation and CE work for many machine builders. They see the change process from outside.
- They give the founder **credibility in functional safety** (risk #8 in `00-SYNTHESIS.md`).
- **Do not pitch them as customers.** Offer three things: (1) learning together, (2) co-delivery of concierge pilots (they review the safety reasoning; we deliver the analysis), (3) a referral or revenue share. Terms are to be agreed; do not promise numbers in the first message.

### 6.1 LinkedIn connection note (≤ 200 characters)

**EN**
```
Hi {First}, I'm building a tool for impact analysis of safety-PLC changes (Siemens F, GuardLogix) and look for FS experts to challenge it. Open to a short exchange?
```
**DE**
```
Guten Tag Herr {Name}, ich entwickle ein Werkzeug zur Auswirkungsanalyse bei Änderungen an F-Programmen und suche FS-Experten, die es kritisch prüfen. Kurzer Austausch?
```

### 6.2 First message / e-mail (after consent or prior contact)

**EN**
**Subject:** Impact analysis for safety-program changes: looking for an FS partner

> Dear Mr/Ms {Surname},
>
> I am an engineer working on decision support for one manual step in functional safety: the impact analysis when a safety program changes (Siemens §11.10 step 2; IEC 61508-3 7.8; IFA MM_1 on choosing which tests to repeat).
>
> The idea:
> - map changed code (Siemens F-blocks, and the standard code that feeds them) to the safety functions from the risk assessment;
> - list the validation tests that should be repeated, with the reasoning;
> - produce a record that a qualified person reviews and signs.
>
> It is decision support, never certification, and the customer's code stays on premises.
>
> I am looking for 2–3 FS consultancies to:
> 1. challenge the method (paid advisory hours are possible);
> 2. possibly co-deliver early pilots with machine builders, where you review the safety reasoning;
> 3. possibly refer clients later, on terms we agree together.
>
> Would you have 30 minutes for a first conversation?
>
> Kind regards,
> {Founder} · {phone} · {address}

**DE**
**Betreff:** Auswirkungsanalyse bei Änderungen an Sicherheitsprogrammen: Suche nach FS-Partner

> Sehr geehrter Herr {Nachname},
>
> ich bin Ingenieur und entwickle eine Entscheidungsunterstützung für einen bisher manuellen Schritt der funktionalen Sicherheit: die Auswirkungsanalyse bei Änderungen an Sicherheitsprogrammen (Siemens Kap. 11.10, Schritt 2; IEC 61508-3, 7.8; IFA MM_1 zur Auswahl der zu wiederholenden Tests).
>
> Die Idee:
> - geänderten Code (Siemens F-Bausteine und der Standardcode, der sie versorgt) den Sicherheitsfunktionen aus der Risikobeurteilung zuordnen;
> - die zu wiederholenden Validierungstests mit Begründung auflisten;
> - ein Dokument erzeugen, das eine fachkundige Person prüft und freigibt.
>
> Es handelt sich um Entscheidungsunterstützung, keine Zertifizierung; der Code des Kunden bleibt im Haus.
>
> Ich suche 2–3 FS-Beratungen, die:
> 1. die Methode kritisch prüfen (gern als bezahlte Beratungsstunden);
> 2. eventuell erste Pilotprojekte bei Maschinenbauern gemeinsam mit mir durchführen, wobei Sie die sicherheitstechnische Argumentation prüfen;
> 3. später eventuell Kunden empfehlen, zu gemeinsam vereinbarten Konditionen.
>
> Hätten Sie 30 Minuten für ein erstes Gespräch?
>
> Mit freundlichen Grüßen
> {Name} · {Telefon} · {Anschrift}

*Self-check:*
- Speaks their language (standards, clauses); clear roles; respects their expertise; no inflated claims. **Pass.**
- Risk: consultancies may see us as a threat to billable hours. In the call, frame it as "your experts do more review and less searching".

---

## 7. What not to write (examples)

| Don't | Why | Instead |
|---|---|---|
| "AI-powered safety compliance platform" | Buzzwords; safety engineers distrust AI decisions | "shows which safety functions a change touches" |
| "Be MR-compliant by 2027 with LogicProof" | False: the duty sits on the machine; we do not certify | "records that support your change acceptance and technical file" |
| "Guaranteed", "certified", "TÜV-approved" | Untrue and a liability risk | "decision support; your engineer reviews and signs" |
| "Our customers save 70% time" | No customers, no data | Ask them how long it takes today |
| "Are you ready for 20 January?" | Fear marketing; it annoys experts | State the date as a neutral fact, if at all |

## 8. Tracking

Log every touch in `targets.csv` (`status`, `last_touch_date`, `next_step`). Every Friday, copy these numbers into the weekly table in `GO_NO_GO.md`:
- connection requests sent and accepted;
- replies;
- interviews booked;
- reply rate per message variant (A/B).

After 50 sends per variant, keep the better one.

## Sources (accessed 2026-12-15)
- Siemens SIMATIC Safety V21.1 manual §11.10: see `docs/research/04-competition.md` [S28] (https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf)
- IFA MM_1, IEC 61508-3 7.8: see `docs/research/01-regulation.md` and `07-users-workflows.md`
- LinkedIn invitation note limit: https://www.linkedin.com/help/linkedin/answer/46662
- E-mail law (Germany): https://www.ihk-muenchen.de/ratgeber/recht/werbung-fairer-wettbewerb/marketing-per-email-telefon-brief-etc/
