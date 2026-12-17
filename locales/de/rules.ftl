# LogicProof Sicherheitsregel-Prüfungen — Deutsch (lp-rules Regelsatz logicproof.safety-rules,
# ADR-0038). Gemeinsam für die Prüfseite der Web-App und den Bericht (lp-report). Schlüssel
# müssen in jeder Sprache existieren (NFR-070). Titel und Meldungen werden NACH dem Hashen aus
# Regel-Id und Parametern des Befunds erzeugt: der gehashte Regelbericht behält den englischen
# Text der Analyse, der daneben angezeigt wird.
# Wortwahl: POLICIES_DRAFT §6 (weist hin, schlägt vor, Nachweis; nie zertifiziert, garantiert).

## Regeltitel (Regelsatz 2026.1)

rule-RC-01-title = Von HMI oder Kommunikation beschreibbare Stelle auf einem Sicherheitspfad
rule-RC-02-title = Überbrückungs-, Muting- oder Override-Signal im Standardprogramm auf einem Sicherheitspfad geschrieben
rule-RC-03-title = Sicherheitsausgang oder Sicherheitsdaten außerhalb des Sicherheitsprogramms geschrieben
rule-RC-04-title = Geänderter Timer-Zeitwert auf einem Sicherheitspfad
rule-unknown-title = Regel { $rule } (dieser LogicProof-Version nicht bekannt)

## Befundmeldungen (Parameter: location, function, unit)

rule-RC-01-message = { $location } kann von außerhalb der SPS beschrieben werden (HMI, SCADA oder ein Kommunikationspartner) und erreicht einen Ausgang von { $function }. Ein Schreibzugriff von außen kann jederzeit erfolgen.
rule-RC-02-message = { $location } sieht wie ein Überbrückungs-, Muting- oder Override-Signal aus und wird im Standardprogramm ({ $unit }) geschrieben, auf einem Pfad zu einem Ausgang von { $function }.
rule-RC-03-message = { $location } wird vom Standardprogramm ({ $unit }) geschrieben, außerhalb des Sicherheitsprogramms.
rule-RC-04-message = Ein Timer-Zeitwert wurde geändert ({ $location }), auf einem Pfad zu einem Ausgang von { $function }. Das Zeitverhalten liegt außerhalb des Analysemodells: Prüfen Sie die Reaktionszeit.

## Prüfstatus je Regel (RULES.md §1.3)

rule-status-checked = Geprüft
rule-status-partial = Teilweise geprüft
rule-status-not-checked = Nicht geprüft
rule-status-help-checked = Die Regel wurde überall geprüft, wo sie gilt.
rule-status-help-partial = Einige Teile konnten nicht geprüft werden; sie sind aufgeführt. Dass dort kein Befund steht, ist kein Nachweis, dass das Muster fehlt.
rule-status-help-not-checked = Die Regel konnte gar nicht geprüft werden; die Begründung sagt warum. Dass kein Befund steht, ist kein Nachweis, dass das Muster fehlt.

## Schweregrad und Nachweise

rule-severity-high = Hoch
rule-severity-medium = Mittel
rule-severity-low = Niedrig
rule-evidence-writable = Beschreibbar über
rule-evidence-channel = Geschrieben über (angegeben)
rule-evidence-declared-in = Angegeben in
rule-evidence-matched = Passender Name
rule-evidence-written = Was geschrieben wird
rule-evidence-old = Alter Wert
rule-evidence-new = Neuer Wert
rule-path-widened = Der Pfad führt über ein vergröbertes Konstrukt: die Abhängigkeit ist möglich, aber nicht genau gezeigt.
rule-engine-message = Text der Analyse (Englisch, wie gehasht)
