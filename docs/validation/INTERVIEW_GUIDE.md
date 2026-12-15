# Problem-interview guide (45 minutes)

**Owner:** founder · **Written:** 2026-12-15 · **Goal:** ≥20 interviews (see `GO_NO_GO.md`)

**Method:** "Mom Test" style (Rob Fitzpatrick, *The Mom Test*, 2013).
- Ask about **past behaviour and real numbers**, not opinions or hypotheticals.
- Talk less than 30% of the time.
- Do **not** pitch until the last 8 minutes.
- Compliments ("great idea!") are not data. Commitments (time, data, money) are.

**Language:** questions are in English with German translations in *italics*. In German interviews use the Sie-Form, unless the person offers "Du".

**Before the interview:**
- Read their LinkedIn profile and the company website (products, platforms, job ads).
- Write down 3 hypotheses to test, from `docs/research/00-SYNTHESIS.md` "Unknowns only customer interviews can answer".
- Prepare the note template (§4).
- Ask permission to record. If they say no, take notes and type them up the same day.

---

## 1. Rules for the interviewer

1. **Past, specific, real:** "Tell me about the last time…" beats "Would you…?".
2. **Dig on every number:** "How do you know?" "Who was involved?" "What did it cost?"
3. **No leading words:** do not say "painful", "difficult" or "AI". Let them choose the words.
4. **Silence is a tool:** wait 3 seconds after each answer. People add the important part.
5. **Never argue.** If they say "we have no problem", ask: "What did the last acceptance look like?"
6. **Do not reveal secrets you are not allowed to hear.** Say early that they should not tell you anything confidential beyond what they are comfortable with. An NDA comes later, for a pilot.
7. **Wording:** LogicProof would be "decision support". Never say "certify", "guarantee" or "replace the acceptance".

---

## 2. Script (45 minutes)

### Block 0: Opening (0:00–0:03)

> "Thank you for your time. I'm researching how machine builders handle changes to safety-related PLC code: the impact analysis, the re-tests and the records. I'm not selling anything today. I'd like to hear about your real experience, especially recent examples. Please don't share anything confidential. Is it OK if I record this for my notes only? It will not be shared."

*„Vielen Dank für Ihre Zeit. Ich untersuche, wie Maschinenbauer mit Änderungen an sicherheitsrelevantem SPS-Code umgehen: Auswirkungsanalyse, Wiederholungstests und Dokumentation. Ich verkaufe heute nichts. Mich interessiert Ihre tatsächliche Erfahrung, am liebsten konkrete Beispiele aus letzter Zeit. Bitte erzählen Sie nichts Vertrauliches. Darf ich das Gespräch nur für meine Notizen aufzeichnen? Es wird nicht weitergegeben."*

### Block 1: Context (0:03–0:08)

| # | EN | DE |
|---|---|---|
| 1.1 | What is your role, and what does your team do? How many people write PLC code, and how many work on safety? | *Was ist Ihre Rolle, und was macht Ihr Team? Wie viele Personen programmieren SPS, wie viele beschäftigen sich mit Sicherheitstechnik?* |
| 1.2 | What kinds of machines do you build, and roughly how many per year? Series or special machines? | *Welche Art von Maschinen bauen Sie, und etwa wie viele pro Jahr? Serien- oder Sondermaschinen?* |
| 1.3 | Which safety controllers do you use today: Siemens F-CPU, GuardLogix, Pilz, others? What share each? Which TIA Portal / Studio 5000 versions? | *Welche Sicherheitssteuerungen setzen Sie heute ein (Siemens F-CPU, GuardLogix, Pilz, andere) und zu welchem Anteil? Welche TIA-Portal- bzw. Studio-5000-Versionen?* |
| 1.4 | How much of your safety behaviour depends on standard code, for example mode selection, muting, HMI parameters or interlocks? | *Wie viel des Sicherheitsverhaltens hängt von Standardcode ab, z. B. Betriebsartenwahl, Muting, HMI-Parameter, Verriegelungen?* |

### Block 2: The last real safety change (0:08–0:20). The core of the interview.

| # | EN | DE |
|---|---|---|
| 2.1 | Think of the **last time** someone changed safety-related code **after FAT**. What was the change, and why? | *Denken Sie an das **letzte Mal**, als **nach der FAT** sicherheitsrelevanter Code geändert wurde. Was wurde geändert, und warum?* |
| 2.2 | Walk me through what happened, step by step, from the request to the machine running again. Who did what? Where: office, site, remote? | *Gehen Sie bitte Schritt für Schritt durch, was passiert ist, von der Anforderung bis die Maschine wieder lief. Wer hat was gemacht? Wo: Büro, Baustelle, remote?* |
| 2.3 | How did you find out **which safety functions** were affected? What did you look at: compare editor, cross-references, the safety printout, Excel, memory? | *Wie haben Sie herausgefunden, **welche Sicherheitsfunktionen** betroffen waren? Was haben Sie sich angesehen: Vergleichseditor, Querverweise, Sicherheitsausdruck, Excel, Erfahrung?* |
| 2.4 | Siemens' manual asks you to check also **unchanged** safety data that may be affected. How did you do that check this time? | *Das Siemens-Handbuch verlangt, auch **unveränderte** sicherheitsrelevante Daten zu prüfen, die betroffen sein könnten. Wie haben Sie diese Prüfung diesmal gemacht?* |
| 2.5 | How long did the whole acceptance take, in person-hours, and how long was the machine not producing? How do you know? | *Wie lange hat die gesamte Abnahme gedauert, in Personenstunden, und wie lange stand die Maschine? Woher wissen Sie das?* |
| 2.6 | What was documented, and where is it stored today? Could you find it again for an auditor? | *Was wurde dokumentiert, und wo liegt es heute? Könnten Sie es für einen Prüfer wiederfinden?* |
| 2.7 | What went wrong or almost went wrong? | *Was ist schiefgegangen oder wäre beinahe schiefgegangen?* |
| 2.8 | How often does a change like this happen per machine, or per year across all your machines? | *Wie oft kommt so eine Änderung pro Maschine bzw. pro Jahr über alle Maschinen vor?* |

**Dig deeper:** "Was this typical?" *(„War das typisch?")* · "What was the biggest one in the last year?" *(„Was war die größte im letzten Jahr?")*

### Block 3: Time per review and choice of re-tests (0:20–0:26)

| # | EN | DE |
|---|---|---|
| 3.1 | For a small safety change, how many hours go into the impact analysis alone, before testing? And for a large one? | *Wie viele Stunden kostet bei einer kleinen Änderung allein die Auswirkungsanalyse, vor dem Testen? Und bei einer großen?* |
| 3.2 | How did you decide **which validation tests to repeat** last time? Is there a written rule, or is it the engineer's judgement? | *Wie haben Sie letztes Mal entschieden, **welche Validierungstests wiederholt werden**? Gibt es eine schriftliche Regel, oder ist es die Einschätzung des Ingenieurs?* |
| 3.3 | Have you ever repeated **all** tests just to be safe? What did that cost? | *Haben Sie schon einmal **alle** Tests wiederholt, um sicherzugehen? Was hat das gekostet?* |
| 3.4 | Have you ever **missed** a test that should have been repeated? How was it found? | *Ist es schon vorgekommen, dass ein Test **nicht** wiederholt wurde, der hätte wiederholt werden müssen? Wie wurde das entdeckt?* |

### Block 4: Mapping between safety functions, code and tests (0:26–0:29)

| # | EN | DE |
|---|---|---|
| 4.1 | Where is the list of safety functions for a machine: risk assessment, SRS, SISTEMA, Safexpert, Excel? Can you show me the format (without content)? | *Wo steht die Liste der Sicherheitsfunktionen einer Maschine: Risikobeurteilung, Sicherheitsanforderungsspezifikation, SISTEMA, Safexpert, Excel? Können Sie mir das Format zeigen (ohne Inhalt)?* |
| 4.2 | Is there a written link from each safety function to the F-blocks / I/O and to the validation test? Who keeps it up to date? When was it last updated? | *Gibt es eine schriftliche Zuordnung jeder Sicherheitsfunktion zu F-Bausteinen / E/A und zum Validierungstest? Wer pflegt sie? Wann wurde sie zuletzt aktualisiert?* |
| 4.3 | Do you use the Siemens Safety Validation Assistant or a similar tool? What for? | *Nutzen Sie den Siemens Safety Validation Assistant oder ein ähnliches Werkzeug? Wofür?* |

### Block 5: Machinery Regulation 1.1.9 / 1.2.1 and the notified body (0:29–0:33)

| # | EN | DE |
|---|---|---|
| 5.1 | What have you **already done** for Annex III 1.1.9 and 1.2.1 of the Machinery Regulation (applies 20 Jan 2027)? Who owns it? | *Was haben Sie für Anhang III 1.1.9 und 1.2.1 der Maschinenverordnung (gilt ab 20.01.2027) **bereits umgesetzt**? Wer ist verantwortlich?* |
| 5.2 | How will your machines show the installed safety-software version and log interventions: PLC log, HMI page, external logger? Who decided? | *Wie werden Ihre Maschinen die installierte Sicherheitssoftware-Version anzeigen und Eingriffe protokollieren (SPS-Log, HMI-Seite, externer Logger)? Wer hat das entschieden?* |
| 5.3 | Has a notified body, DGUV Test or a customer auditor **already asked** about software changes or GS-IFA-M25-style evidence? What exactly did they ask for? | *Hat eine benannte Stelle, DGUV Test oder ein Kunden-Auditor **bereits** nach Software-Änderungen oder Nachweisen im Sinne von GS-IFA-M25 gefragt? Was genau wurde verlangt?* |
| 5.4 | Today, is "Git or a backup tool plus the F-signature" enough for your assessor? Has anyone said so, or said not? | *Reicht Ihrem Prüfer heute „Git bzw. ein Backup-Tool plus F-Signatur"? Hat das jemand so gesagt, oder das Gegenteil?* |

### Block 6: Field changes, incidents and costs (0:33–0:36)

| # | EN | DE |
|---|---|---|
| 6.1 | When service technicians or customers change safety-related code in the field, how do you find out? Do changes come back to your archive? | *Wenn Servicetechniker oder Kunden im Feld sicherheitsrelevanten Code ändern, wie erfahren Sie davon? Fließen die Änderungen zurück in Ihr Archiv?* |
| 6.2 | Can you tell today which F-signature is running on machine serial number X? How? | *Können Sie heute sagen, welche F-Signatur auf Maschine mit Seriennummer X läuft? Wie?* |
| 6.3 | Has a safety-related change ever caused a problem: an incident, a near miss, a finding, a warranty claim, a delayed acceptance? What did it cost? | *Hat eine sicherheitsrelevante Änderung schon einmal ein Problem verursacht: Unfall, Beinaheunfall, Feststellung, Gewährleistungsfall, verzögerte Abnahme? Was hat das gekostet?* |

### Block 7: Tools in use (0:36–0:38)

| # | EN | DE |
|---|---|---|
| 7.1 | Which tools do you use for versioning and backup of PLC projects: Git, TIA Multiuser, octoplant/versiondog, Copia, CodeShuttle, AssetCentre, folders? | *Welche Werkzeuge nutzen Sie für Versionierung und Backup von SPS-Projekten: Git, TIA Multiuser, octoplant/versiondog, Copia, CodeShuttle, AssetCentre, Ordner?* |
| 7.2 | What did you **try** for the impact-analysis problem and stop using? Why? | *Was haben Sie für die Auswirkungsanalyse schon **ausprobiert** und wieder aufgegeben? Warum?* |
| 7.3 | Are your engineering PCs offline or restricted? Can external software be installed? | *Sind Ihre Engineering-PCs offline oder eingeschränkt? Darf externe Software installiert werden?* |

### Block 8: Budget owner and buying process (0:38–0:40)

| # | EN | DE |
|---|---|---|
| 8.1 | The last time your team bought an engineering tool (e.g. a version-control or test tool), who found it, who decided, and who paid? How long did it take? | *Als Ihr Team zuletzt ein Engineering-Werkzeug gekauft hat (z. B. Versionsverwaltung oder Testwerkzeug): Wer hat es gefunden, wer entschieden, wer bezahlt? Wie lange hat es gedauert?* |
| 8.2 | Which budget does safety and CE work come from: controls, R&D, quality, product compliance? | *Aus welchem Budget kommen Sicherheits- und CE-Themen: Steuerungstechnik, Entwicklung, Qualität, Produktkonformität?* |
| 8.3 | Up to what amount can your department decide without a higher approval? Is IT or security involved for on-prem software? | *Bis zu welchem Betrag kann Ihre Abteilung ohne höhere Freigabe entscheiden? Sind IT oder Informationssicherheit bei On-Prem-Software beteiligt?* |

### Block 9: Short concept and willingness-to-pay probe (0:40–0:43)

Only now describe the concept, **in two sentences**:

> "Imagine a tool on your own network that reads your TIA or Studio 5000 export, shows which safety functions a change touches (including through standard code), and lists the validation tests to repeat, with the reasoning. Your safety engineer reviews and signs the record. It is decision support, not certification."

*„Stellen Sie sich ein Werkzeug in Ihrem eigenen Netz vor, das Ihren TIA- oder Studio-5000-Export liest, zeigt, welche Sicherheitsfunktionen eine Änderung berührt (auch über Standardcode), und die zu wiederholenden Validierungstests mit Begründung auflistet. Ihr Sicherheitsingenieur prüft und unterschreibt das Ergebnis. Entscheidungsunterstützung, keine Zertifizierung."*

**9.1 First reaction** (listen; do not defend):
- EN: "Where would this help, and where would it not?"
- DE: *„Wo würde das helfen, und wo nicht?"*

**9.2 Van Westendorp-style questions.** Price per controls team (up to ~10 engineers), per month, on-prem. Ask all four; write the numbers down.

| # | EN | DE |
|---|---|---|
| a | At what monthly price would it be **so cheap** that you'd doubt its quality? | *Ab welchem Monatspreis wäre es **so billig**, dass Sie an der Qualität zweifeln würden?* |
| b | At what price would it be **a good deal**, cheap but acceptable? | *Bei welchem Preis wäre es **ein gutes Angebot**, günstig, aber glaubwürdig?* |
| c | At what price would it start to feel **expensive**, but you'd still consider it? | *Ab welchem Preis wäre es **teuer**, Sie würden es aber noch in Betracht ziehen?* |
| d | At what price would it be **too expensive** to consider at all? | *Ab welchem Preis wäre es **zu teuer**, um es überhaupt in Betracht zu ziehen?* |

**9.3 Anchor probe at €1k / €2k / €4k per month** (only after 9.2, so you do not anchor their answers):
- EN: "If it cost **€2,000 per month** for your team, who would have to approve it, and what would you need to see first?" Then ask the same for **€1,000** and **€4,000**: "Would that change who decides, or whether you'd consider it?"
- DE: *„Wenn es **2.000 € pro Monat** für Ihr Team kosten würde: Wer müsste das freigeben, und was müssten Sie vorher sehen?"* Then: *„Und bei **1.000 €** bzw. **4.000 €**? Würde sich ändern, wer entscheidet oder ob Sie es in Betracht ziehen?"*

**Caution:** stated prices are weak signals. People say yes to be polite. A **commitment** in Block 10 (sample export, NDA, paid pilot) is the real signal. Record WTP answers, but weight commitments much higher in `GO_NO_GO.md`.

**Price hypotheses** (for the interviewer only; unvalidated, master prompt §3.5): paid pilot €3k–6k for 8 weeks; team plan €1k–2k per month.

### Block 10: The ask (0:43–0:45)

Always end with a concrete, small next step. Choose one:

| Ask | EN | DE |
|---|---|---|
| **Pilot** (strong pain, has authority) | "We are running a few 8-week pilots where we do this analysis on one of your real changes, on your premises, under NDA, and you get the report. Would you like to look at the one-page offer?" | *„Wir führen einige 8-wöchige Pilotprojekte durch: Wir machen diese Analyse an einer Ihrer realen Änderungen, bei Ihnen vor Ort und unter NDA, und Sie erhalten den Bericht. Darf ich Ihnen das einseitige Angebot schicken?"* |
| **Sample export** (interested, cautious) | "Would you be able to share one old or anonymised project export, under NDA and on your laptop only, so we can test whether our analysis is useful for you?" | *„Könnten Sie uns ein altes oder anonymisiertes Projekt zur Verfügung stellen, unter NDA und nur auf Ihrem Laptop, damit wir prüfen können, ob unsere Analyse für Sie nützlich ist?"* |
| **Referral** (low pain or no authority) | "Who else should I talk to, inside your company or at other machine builders?" | *„Mit wem sollte ich noch sprechen, in Ihrem Haus oder bei anderen Maschinenbauern?"* |
| **Follow-up** | "May I send you the anonymised summary and get back to you in 4–6 weeks?" | *„Darf ich Ihnen die anonymisierte Zusammenfassung schicken und mich in 4–6 Wochen wieder melden?"* |

**Close:**
- EN: "Thank you. This was very helpful."
- DE: *„Vielen Dank, das war sehr hilfreich."*

Send a thank-you message within 24 hours that contains the agreed next step.

---

## 3. Question bank (if time allows or the interview goes deep)

- EN: "What happens when the safety engineer is on holiday and a change is needed?" · DE: *„Was passiert, wenn der Sicherheitsingenieur im Urlaub ist und eine Änderung nötig wird?"*
- EN: "Show me the last change-acceptance document (redacted is fine)." · DE: *„Können Sie mir das letzte Abnahmedokument zeigen (gern geschwärzt)?"*
- EN: "How do you handle know-how-protected blocks from suppliers?" · DE: *„Wie gehen Sie mit know-how-geschützten Bausteinen von Zulieferern um?"*
- EN: "How do you check changes made by an integrator or subcontractor?" · DE: *„Wie prüfen Sie Änderungen, die ein Integrator oder Subunternehmer gemacht hat?"*
- EN: "If you could hand one part of the acceptance to a junior engineer, which part would it be?" · DE: *„Wenn Sie einen Teil der Abnahme an einen Junior-Ingenieur abgeben könnten, welchen?"*

---

## 4. Note-taking template (copy for each interview)

Store filled notes **outside Git** (they contain personal and possibly confidential data). Commit only the anonymised synthesis.

```markdown
# Interview #{NN} · {date} · {EN/DE} · recorded: yes/no

Company (code only, e.g. C-07): ___ · Country: ___ · Employees: ___ · Sector: ___
Person (code, e.g. P-07a): role ___ · years in role ___ · buyer/champion/influencer/user/channel
Platforms: Siemens F ___% · GuardLogix ___% · other ___ · TIA/Studio 5000 versions ___
Source of lead: warm intro / LinkedIn / fair / partner / e-mail

## Last real safety change (Block 2)
- What changed and why:
- Steps and people:
- How affected safety functions were found:
- Check of unchanged data (§11.10 step 2):
- Time: analysis ___ h · tests ___ h · downtime ___ h · how they know:
- Records and where stored:
- What went wrong / almost:
- Frequency: ___ per machine/year · ___ per year in total

## Re-tests and mapping (Blocks 3–4)
- Rule for choosing re-tests: written / judgement / all tests
- SF ↔ code ↔ test mapping exists? where? up to date?
- Missed or over-tested examples:

## MR 1.1.9/1.2.1 and notified body (Block 5)
- What is done / planned / owner:
- Assessor questions so far (exact words if possible):
- "Git + signature enough?":

## Field changes, incidents, costs (Block 6)
-

## Tools (Block 7)
-

## Buying (Block 8)
- Last tool purchase: who found / decided / paid / how long:
- Budget source: ___ · sign-off limit: ___ · IT involved: y/n

## Concept reaction and WTP (Block 9)
- Reaction (quotes):
- Van Westendorp: too cheap ___ · good deal ___ · expensive ___ · too expensive ___ (€/month/team)
- €1k: ___ · €2k: ___ · €4k: ___ (who decides, conditions)

## Commitment (Block 10)
- Asked for: pilot / sample export / referral / follow-up
- Result: ___ · next step and date: ___

## Best quotes (verbatim, max 3)
1.
2.
3.

## Surprises / hypotheses changed
-

## Scores (see rubric): Pain _/5 · Urgency _/5 · Budget _/5 · Authority _/5 · Total _/20 · Commitment level _
```

---

## 5. Scoring rubric

Score right after the interview. Use **evidence from the interview only**, not your hopes.

| Score | **Pain intensity** | **Urgency** | **Budget** | **Authority** |
|---|---|---|---|---|
| 1 | No safety changes after FAT, or no problem described | No deadline, no trigger | No budget for tools; "Excel is free" | No influence on tool decisions |
| 2 | Changes happen, minor effort (<2 h per change), no incidents | Vague "sometime" | Small tools only (<€1k per year) | Can recommend only |
| 3 | Real effort (2–8 h analysis per change) or repeats all tests "to be safe" | Trigger in the next 12 months (new series, audit) | Has bought engineering tools in the €5–20k per year range | Influences the decision strongly (champion) |
| 4 | High effort (>8 h per change) **or** a past miss / finding / delay with known cost | Trigger in the next 6 months; MR project running | A budget line exists for MR/CRA or tools; amount named | Decides within their own budget limit |
| 5 | Has **built a workaround** (own Excel macro, script, checklist) **and** describes cost or risk in numbers | Deadline in the next 3 months, or an assessor has already asked | Named budget ≥ €12k per year for this kind of problem | Final decision maker for this budget |

**Commitment level** (separate, the most important signal):
- 0 = none;
- 1 = agreed to a follow-up;
- 2 = introduced a colleague or another company;
- 3 = shared a sample export or a redacted document;
- 4 = signed an NDA for a pilot;
- 5 = LOI or paid pilot.

**Qualified lead** = Pain ≥ 4 **and** Urgency ≥ 3 **and** (Budget + Authority) ≥ 6. Count these in `GO_NO_GO.md`.

---

## 6. Synthesis template (after every 5 interviews, and at the end)

Commit this file (anonymised) as `docs/validation/synthesis-YYYY-MM-DD.md`.

```markdown
# Interview synthesis · {date} · interviews #{from}–#{to} (n = __)

## Sample
| Code | Role | Sector | Size | Platform | Pain | Urg | Bud | Auth | Commit |
|---|---|---|---|---|---|---|---|---|---|

## Key numbers (median, range; n per answer)
- Safety changes after FAT per machine per year:
- Hours of impact analysis per change (small / large):
- Re-test selection: written rule __ / judgement __ / all tests __
- SF ↔ code ↔ test mapping maintained: yes __ / partly __ / no __
- Assessor has asked about software-change evidence: yes __ / no __
- "Git + signature is enough" (their words): yes __ / no __ / unknown __
- Field changes come back to the archive: yes __ / no __
- WTP (Van Westendorp): median "good deal" __ · median "too expensive" __
- Reaction to €1k / €2k / €4k: who decides at each level

## Hypotheses: status
| # | Hypothesis | Evidence for | Evidence against | Status (supported / weakened / killed / open) |
|---|---|---|---|---|
| H1 | Safety code changes after FAT are frequent (≥2 per machine-year) | | | |
| H2 | Impact analysis takes ≥4 h per change and is judgement-based | | | |
| H3 | Standard code feeding safety logic is a real source of missed impacts | | | |
| H4 | Head of controls is the economic buyer | | | |
| H5 | MR 2027 creates urgency in the next 6 months | | | |
| H6 | WTP ≥ €1k/month per team | | | |
| H7 | Customers will share exports under NDA on site | | | |
| H8 | Siemens-first is right (vs Rockwell or others) | | | |

## Top 5 verbatim quotes (anonymised)

## Surprises

## Changes to ICP, messaging or product (with reason)

## Next 5 interviews: who and why
```

---

## 7. Common mistakes to avoid

- Asking "Would you buy…?" or "Is this a good idea?". Ask about the last real change instead.
- Explaining the product for 10 minutes. Two sentences, at minute 40.
- Accepting "it takes a while". Ask: "Last time, how many hours?"
- Counting polite enthusiasm as validation. Only commitments count.
- Interviewing only friends. Aim for at least 50% non-network interviews by interview #20.

## Sources (accessed 2026-12-15)
- Siemens SIMATIC Safety V21.1 §11.10: `docs/research/04-competition.md` [S28]
- MR Annex III 1.1.9/1.2.1, GS-IFA-M25, Commission guide chapter: `docs/research/01-regulation.md`
- Open interview questions: `docs/research/00-SYNTHESIS.md`, `07-users-workflows.md`
- Rob Fitzpatrick, *The Mom Test* (2013). Book, cited for method only.
- Van Westendorp Price Sensitivity Meter: a standard four-question pricing method, used here in simplified form. The sample size is too small for a statistical analysis, so use the answers qualitatively.
