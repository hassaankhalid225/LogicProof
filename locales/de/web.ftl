# LogicProof Web-App — Deutsch (ADR-0017). Begriffe nach Glossar (DESIGN_SYSTEM §9.2, PRD §15).
# Arbeitsübersetzung: Prüfung durch eine muttersprachliche Sicherheitsfachkraft ausstehend (UX-Q11).

## Rahmen

app-name = LogicProof
app-tagline = Auswirkungsanalyse sicherheitsrelevanter Änderungen in SPS-Code
nav-language = Sprache
nav-theme = Darstellung
theme-light = Hell
theme-dark = Dunkel
skip-to-content = Zum Hauptinhalt springen
signed-in-as = Angemeldet als
admin = Administrator
logout = Abmelden
loading = Wird geladen…
not-found-heading = Seite nicht gefunden
back-to-projects = Zurück zu den Projekten
home-disclaimer = Nur Entscheidungsunterstützung. LogicProof führt keine Abnahme von Änderungen durch; eine qualifizierte Person prüft und gibt jedes Ergebnis frei.

## Bewertungen, Status, Rollen

verdict-affected = Betroffen
verdict-not-affected = Nicht betroffen
verdict-unknown = Unbestimmt
count-unknown = { $n } unbestimmt
count-affected = { $n } betroffen
count-not-affected = { $n } nicht betroffen
status-draft = Entwurf
status-in-review = In Prüfung
status-approved = Freigegeben
status-rejected = Abgelehnt
status-needs-analysis = Nacharbeit nötig
role-viewer = Leser
role-author = Autor
role-safety-reviewer = Sicherheitsprüfer
role-safety-approver = Sicherheitsfreigeber
role-release-manager = Release-Verantwortlicher
role-auditor = Auditor
roles-none = keine Rolle
optional = (optional)
required = (Pflichtfeld)

## Anmeldung

login-heading = Anmelden
login-intro = Melden Sie sich mit dem Konto an, das Ihr Administrator auf diesem Server für Sie angelegt hat.
login-username = Benutzername
login-password = Passwort
login-busy = Anmeldung läuft…
login-submit = Anmelden
login-sso-not-configured = Single Sign-on ist auf diesem Server nicht eingerichtet.

## Projekte

projects-heading = Projekte
projects-empty = Sie sind noch in keinem Projekt Mitglied. Bitten Sie einen Administrator, Sie hinzuzufügen.
projects-empty-admin = Es gibt noch keine Projekte. Legen Sie unten das erste an.
projects-caption = Projekte, in denen Sie Mitglied sind
col-project = Projekt
col-my-roles = Meine Rollen
col-analyses = Analysen
col-in-review = In Prüfung
project-create-heading = Projekt anlegen
project-create-name = Projektname
project-create-submit = Projekt anlegen
project-roles-note = Administratoren legen Projekte an und vergeben Rollen; sie können Analysen weder erstellen noch prüfen oder freigeben.
project-heading-fallback = Projekt
breadcrumb-label = Navigationspfad
project-my-roles = Ihre Rollen in diesem Projekt: { $roles }
analyses-heading = Änderungsanalysen
analyses-empty = Noch keine Änderungsanalysen.
col-analysis = Analyse
col-status = Status
col-verdicts = Bewertungen
col-author = Autor
col-created = Erstellt

## Neue Analyse

new-analysis-heading = Neue Änderungsanalyse
new-analysis-intro = Vergleicht zwei exportierte Projektordner auf diesem Server. Pfade sind relativ zu { $root }.
new-analysis-title = Titel
new-analysis-old-path = Ordner der alten Version
new-analysis-new-path = Ordner der neuen Version
new-analysis-register-path = Register der Sicherheitsfunktionen (JSON)
new-analysis-hints-path = Modellhinweise (JSON)
new-analysis-paths-help = Schrägstriche verwenden, zum Beispiel press/old. Pfade außerhalb von { $root } und symbolische Links werden abgewiesen.
new-analysis-busy = Analyse läuft…
new-analysis-submit = Analyse starten

## Analyseseite

analysis-title-suffix = Änderungsanalyse
steps-label = Prüfungsfortschritt
step-draft = Entwurf
step-in-review = In Prüfung
step-decision = Entscheidung
meta-author = Autor
meta-created = Erstellt
meta-old = Alte Version
meta-new = Neue Version
meta-files = { $n ->
    [one] { $n } Datei
   *[other] { $n } Dateien
}
meta-register = Register
meta-hints = Hinweise
meta-mode = Analysemodus
meta-impact-hash = Hash der Auswirkungsanalyse
meta-record-hash = Hash des Änderungsnachweises
banner-blocking = Einige Eingabedateien konnten nicht vollständig gelesen werden
banner-blocking-body = Bewertungen, die von nicht lesbaren Inhalten abhängen, werden als Unbestimmt angezeigt. Prüfen Sie den Einlesebericht, bevor Sie sich auf diese Analyse stützen.
banner-incomplete = { $n ->
    [one] { $n } Aufruf konnte nicht aufgelöst werden
   *[other] { $n } Aufrufe konnten nicht aufgelöst werden
}
version-name = { $version ->
    [old] alte Version
    [new] neue Version
   *[other] { $version }
}
sf-heading = Sicherheitsfunktionen
sf-summary = { $affected } betroffen, { $unknown } unbestimmt, { $notAffected } nicht betroffen; insgesamt { $changes ->
    [one] { $changes } Änderung
   *[other] { $changes } Änderungen
}.
sf-none = Das Register enthält keine freigegebenen Sicherheitsfunktionen.
sf-not-analysed = Nicht analysiert (Registerstatus ist nicht freigegeben):
sf-engine-reason = Analysehinweis:
sf-changes = { $n ->
    [one] { $n } Änderung auf dem Pfad
   *[other] { $n } Änderungen auf dem Pfad
}
sf-inputs-changed = Eingänge geändert: { $added } hinzugefügt, { $removed } entfernt
sf-input-added = Hinzugefügt:
sf-input-removed = Entfernt:
sf-incomplete-title = Unvollständiger Nachweis
sf-incomplete-version = In der Version { $version }:
sf-incomplete-top = Die Ausgänge der Sicherheitsfunktion selbst sind betroffen.
evidence-path-label = Nachweispfad für { $sf }
evidence-path-unit-label = Nachweispfad für { $unit }
path-version = Pfad in der Version { $version }
rule-label = Regel { $rule }
rule-V1 = Die Registerzuordnung dieser Sicherheitsfunktion hat sich geändert.
rule-V2 = Eine Änderung erreicht einen Ausgang dieser Sicherheitsfunktion.
rule-V3 = Ein Teil des Codes konnte nicht analysiert werden; eine Bewertung ist nicht möglich.
rule-V4 = Der für eine Bewertung nötige Inhalt ist nicht sichtbar.
rule-V5 = Keine Änderung erreicht einen Ausgang dieser Sicherheitsfunktion.
qualifier-restart-only = Erst nach Neustart
qualifier-timing = Zeitverhalten
qualifier-context-merged = Kontexte zusammengefasst
qualifier-coarse = Grob
edge-D = selber Zyklus
edge-DO = selber oder nächster Zyklus (Reihenfolge unbekannt)
edge-C = selber Zyklus (steuert)
edge-P = über Aufruf
edge-NS = nächster Zyklus
edge-X = anderer Task
edge-E = externes Schreiben (HMI/Kommunikation)
edge-IO = Ein-/Ausgang
edge-R = bei Neustart
category-logic = Logik
category-parameter = Parameter
category-timer-preset = Zeitvorgabe
category-wiring = Verschaltung
category-io-address = E/A-Adresse
category-interface = Schnittstelle
category-call-target = Aufrufziel
category-control-flow = Kontrollfluss
category-order = Reihenfolge
category-attribute = Attribut
category-hmi-access = HMI-Zugriff
category-added = Hinzugefügt
category-removed = Entfernt
category-renamed = Umbenannt
category-moved = Verschoben
change-old = Alt
change-new = Neu
change-source = Quelle:
ua-heading = Unverändert, aber betroffen
ua-intro = Bausteine, die selbst nicht geändert wurden, aber auf einem Pfad von einer Änderung zu einer Sicherheitsfunktion liegen.
ua-functions = betrifft { $list }
f-unit = F-Baustein
none-found = Keine gefunden.
nc-heading = Geändert, aber nicht aufgerufen
nc-intro = Geänderte Bausteine, die kein Task aufruft; sie beeinflussen in dieser Version keine Bewertung.
nc-in = in der Version { $version } nicht aufgerufen ({ $units })
rno-heading = Änderungen ohne Wirkung auf Sicherheitsausgänge
rno-intro = Diese Änderungen wurden verfolgt, erreichen aber keinen Ausgang einer analysierten Sicherheitsfunktion.
rt-heading = Vorgeschlagene Wiederholungsprüfungen
rt-intro = Revalidierungsumfang, vorgeschlagen aus dem Validierungsplan im Register. Den endgültigen Umfang legt eine qualifizierte Person fest.
rt-suggested = { $n ->
    [one] { $n } vorgeschlagene Prüfung
   *[other] { $n } vorgeschlagene Prüfungen
}
rt-not-suggested = { $n ->
    [one] { $n } Prüfung nicht vorgeschlagen
   *[other] { $n } Prüfungen nicht vorgeschlagen
}
rt-none-suggested = Es wird keine Wiederholungsprüfung vorgeschlagen.
rt-items = Weitere zu prüfende Punkte
rt-flags = Hinweise
col-test = Prüfung
col-functions = Sicherheitsfunktionen
col-why = Warum vorgeschlagen
col-why-not = Warum nicht vorgeschlagen
ch-heading = Alle Änderungen ({ $n })
ch-none = Die beiden Versionen unterscheiden sich semantisch nicht.
download-result = Analyseergebnis herunterladen (JSON)

## Prüfung

review-aside-label = Prüfung und Nachweis
review-heading = Prüfung
review-policy = Richtlinie { $policy }: Freigabe durch einen { $role }, der die Analyse nicht erstellt hat; eine Begründung mit mindestens { $min } Zeichen ist nötig.
review-errors-title = Die Aktion wurde nicht ausgeführt
review-submit-intro = Die Analyse zur Prüfung senden. Danach kann sie nicht mehr geändert werden.
review-waiting-submit = Der Autor hat diese Analyse noch nicht zur Prüfung gesendet.
review-cannot-approve = Sie können diese Analyse nicht freigeben
review-final-in-review = Wartet auf die Entscheidung eines Prüfers.
review-final-approved = Freigegeben. Der signierte Änderungsnachweis steht unten bereit.
review-final-rejected = Abgelehnt. Eine abgelehnte Analyse kann nicht wieder geöffnet werden; legen Sie stattdessen eine neue Analyse an.
review-final-needs-analysis = Zur weiteren Analyse an den Autor zurückgegeben.
action-submit = Zur Prüfung senden
action-approve = Auswirkungsanalyse freigeben
action-reject = Ablehnen
action-needs-analysis = Zur Nacharbeit zurückgeben
done-submit = Zur Prüfung gesendet.
done-approve = Freigegeben. Der signierte Änderungsnachweis wurde erstellt.
done-reject = Abgelehnt.
done-needs-analysis = An den Autor zurückgegeben.
approve-heading = { $id } freigeben
approve-what = Sie geben die Auswirkungsanalyse mit dem Nachweis-Hash { $hash } frei. Der Server signiert einen Änderungsnachweis mit seinem Schlüssel und ergänzt das Audit-Protokoll.
approve-reason = Begründung
approve-reason-help = Mindestens { $min } Zeichen ({ $n } eingegeben).
approve-statement = Ich habe die Bewertungen, Nachweispfade und vorgeschlagenen Wiederholungsprüfungen geprüft und gebe diese Auswirkungsanalyse als Grundlage für den Revalidierungsumfang frei. LogicProof ist Entscheidungsunterstützung; die Entscheidung treffe ich.
approve-password = Ihr Passwort
approve-password-help = Geben Sie Ihr Passwort erneut ein, um zu bestätigen, dass Sie diese Entscheidung treffen.
sendback-heading = Zurückgeben oder ablehnen
sendback-reason = Begründung
approval-heading = Signierter Änderungsnachweis
approval-by = Freigegeben von
approval-at = Freigegeben am
approval-reason = Begründung
approval-policy = Richtlinie
approval-file-hash = SHA-256 der Datei
approval-key = Signaturschlüssel
approval-download-record = Änderungsnachweis herunterladen
approval-download-key = Öffentlichen Schlüssel herunterladen
verify-heading = Nachweis offline prüfen
verify-intro = Führen Sie den Befehl auf einem Rechner mit denselben Eingabeordnern aus. Er berechnet die Analyse neu und prüft die Signatur; er nutzt kein Netzwerk.
history-heading = Verlauf
history-created = Erstellt
history-submit = Zur Prüfung gesendet
history-approve = Freigegeben
history-reject = Abgelehnt
history-needs-analysis = Zur Nacharbeit zurückgegeben
history-audit = Audit-Eintrag { $seq }

## Fehler (eine Meldung je API-Fehlercode)

error-generic = Die Anfrage ist fehlgeschlagen (Code { $code }).
error-network-unreachable = Der Server ist nicht erreichbar. Prüfen Sie die Verbindung und versuchen Sie es erneut.
error-server-internal = Der Server konnte die Anfrage nicht ausführen. Details stehen im Serverprotokoll.
error-analysis-internal = Die Analyse konnte nicht abgeschlossen werden. Details stehen im Serverprotokoll.
error-api-not-found = Diese Funktion ist auf dem Server nicht verfügbar.
error-auth-required = Bitte melden Sie sich an.
error-auth-expired = Ihre Sitzung ist abgelaufen. Bitte melden Sie sich erneut an.
error-auth-invalid = Benutzername oder Passwort ist falsch.
error-auth-locked = Zu viele Fehlversuche. Warten Sie einige Minuten und versuchen Sie es erneut.
error-csrf-invalid = Die Anfrage wurde abgewiesen, weil die Seite veraltet ist. Laden Sie die Seite neu und versuchen Sie es erneut.
error-login-missing = Geben Sie Benutzername und Passwort ein.
error-input-missing = Füllen Sie alle Pflichtfelder aus.
error-input-name = Geben Sie einen Projektnamen ein (1 bis 120 Zeichen, keine Steuerzeichen).
error-input-title = Geben Sie einen Titel ein (1 bis 200 Zeichen, keine Steuerzeichen).
error-input-folder = Ein Projektordner konnte nicht als TIA-Portal-Export gelesen werden.
error-input-register-invalid = Das Register der Sicherheitsfunktionen konnte nicht gelesen werden. Prüfen Sie, ob es gültiges Register-JSON ist.
error-input-hints-invalid = Die Datei mit Modellhinweisen konnte nicht gelesen werden.
error-inputs-changed = Die Eingabedateien haben sich nach der Analyse geändert. Legen Sie eine neue Analyse mit den aktuellen Dateien an.
error-path-invalid = Der Pfad ist ungültig. Verwenden Sie einen relativen Pfad mit Schrägstrichen, ohne "..".
error-path-kind = Der Pfad zeigt auf die falsche Art von Eintrag (Ordner statt Datei oder umgekehrt).
error-path-not-found = Unter diesem Pfad gibt es nichts.
error-path-outside-root = Der Pfad führt aus dem erlaubten Eingabeordner heraus.
error-path-symlink = Der Pfad enthält einen symbolischen Link. Symbolische Links werden abgewiesen.
error-project-not-found = Das Projekt existiert nicht oder Sie sind kein Mitglied.
error-analysis-not-found = Die Analyse existiert nicht.
error-record-not-found = Für diese Analyse gibt es noch keinen signierten Nachweis.
error-user-not-found = Der Benutzer existiert nicht.
error-rbac-role = Ihre Rollen in diesem Projekt erlauben diese Aktion nicht.
error-rbac-admin = Administratoren können Analysen weder erstellen noch prüfen oder freigeben.
error-rbac-admin-only = Das kann nur ein Administrator.
error-workflow-status = Diese Aktion ist im aktuellen Status nicht möglich.
error-workflow-not-author = Nur der Autor kann diese Analyse zur Prüfung senden.
error-four-eyes-author = Vier-Augen-Prinzip: Sie haben diese Analyse erstellt; eine andere Person muss sie freigeben.
error-four-eyes-reviewer = Vier-Augen-Prinzip: Sie haben diese Analyse bereits zurückgegeben; eine andere Person muss sie freigeben.
error-reason-missing = Geben Sie eine Begründung ein.
error-reason-too-short = Die Begründung ist zu kurz.
error-reason-invalid = Die Begründung enthält unzulässige Zeichen oder ist zu lang.
error-reauth-failed = Das Passwort ist falsch.
error-reauth-missing = Geben Sie Ihr Passwort ein.
error-statement-unconfirmed = Bestätigen Sie die Freigabeerklärung.
