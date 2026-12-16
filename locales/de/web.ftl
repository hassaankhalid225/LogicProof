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
nav-main = Hauptnavigation
nav-dashboard = Übersicht
nav-projects = Projekte
nav-users = Benutzer
nav-account = Passwort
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
project-create-folder = Eingabeordner (optional)
project-create-folder-help = Ein Ordner in der Eingabefreigabe, zum Beispiel linie-3. Analysen dieses Projekts können dann nur darunter lesen. Leer: die ganze Eingabefreigabe.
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

## Übersicht

dashboard-heading = Übersicht
dashboard-intro = Ihre Projekte auf einen Blick: Analysen nach Status, Prüfungen, die auf Ihre Entscheidung warten, und die zuletzt markierten Sicherheitsfunktionen.
dashboard-empty = Sie sind noch in keinem Projekt Mitglied. Bitten Sie einen Administrator, Sie hinzuzufügen.
dashboard-empty-admin = Es gibt noch keine Projekte. Legen Sie eines auf der Projektseite an.
dashboard-admin-note = Als Administrator sehen Sie nur die Anzahl der Analysen. Inhalte von Analysen sehen Projektmitglieder.
dashboard-counts = Analysen nach Status
dashboard-waiting = Wartet auf Ihre Entscheidung
dashboard-waiting-none = Keine Prüfung wartet auf Ihre Entscheidung.
dashboard-flags = Zuletzt markierte Sicherheitsfunktionen
dashboard-flags-intro = Bewertungen „Betroffen“ und „Unbestimmt“ aus den neuesten Analysen.
dashboard-flags-none = Keine Bewertung „Betroffen“ oder „Unbestimmt“.
col-function = Sicherheitsfunktion
col-verdict = Bewertung

## Mitglieder und Konten (Administratoren)

members-heading = Mitglieder
members-none = Dieses Projekt hat noch keine Mitglieder.
col-member = Person
col-username = Benutzername
col-roles = Rollen
members-edit-heading = Rollen festlegen
members-edit-intro = Wählen Sie eine Person und die Rollen, die sie in diesem Projekt hat. Ohne Rollen wird die Person aus dem Projekt entfernt. Jede Änderung wird im Audit-Protokoll festgehalten.
members-person = Person
members-choose = Person auswählen
members-roles = Rollen
members-save = Rollen speichern
members-saved = Rollen von { $name } gespeichert.
members-no-users = Es gibt keine Konten, die hinzugefügt werden können. Legen Sie zuerst auf der Benutzerseite Konten an.
users-heading = Benutzer
users-intro = Lokale Konten auf diesem Server. Administratoren legen Konten an und vergeben Projektrollen; sie können Analysen weder erstellen noch prüfen oder freigeben.
users-caption = Konten
col-display-name = Anzeigename
col-admin = Administrator
yes = Ja
no = Nein
user-create-heading = Benutzer hinzufügen
user-create-username = Benutzername
user-create-username-help = Buchstaben, Ziffern, Punkt, Unterstrich und Bindestrich; höchstens 64 Zeichen.
user-create-display-name = Anzeigename
user-create-password = Erstes Passwort
user-create-password-help = Mindestens 12 Zeichen und nicht der Benutzername. Geben Sie es der Person über einen sicheren Weg weiter; es wird nicht noch einmal angezeigt.
user-create-password-confirm = Passwort wiederholen
user-create-admin = Administratorkonto (verwaltet Projekte, Konten und Rollen; kann nicht prüfen)
user-create-submit = Benutzer hinzufügen
user-create-busy = Wird hinzugefügt…
user-created = Konto { $username } hinzugefügt. Das Passwort wird nicht noch einmal angezeigt.
col-account-status = Status
col-account-actions = Aktionen
user-status-active = Aktiv
user-status-disabled = Gesperrt
user-password-by-other = Passwort von einer Administration gesetzt
user-is-you = Ihr Konto
user-disable = Sperren
user-enable = Entsperren
user-disable-for = Sperren: { $username }
user-enable-for = Entsperren: { $username }
user-grant-admin = Zum Administrator machen
user-revoke-admin = Administratorrecht entziehen
user-grant-admin-for = Zum Administrator machen: { $username }
user-revoke-admin-for = Administratorrecht entziehen: { $username }
user-updated = Konto { $username } geändert. Seine offenen Sitzungen wurden beendet. Die Änderung steht im Audit-Protokoll.
user-reset-heading = Passwort zurücksetzen
user-reset-intro = Setzt ein neues Passwort für ein anderes Konto und beendet dessen Sitzungen. Geben Sie das Passwort über einen sicheren Weg weiter und bitten Sie die Person, es zu ändern. Solange Sie beide Passwörter kennen, kann eine Analyse des einen Kontos nicht vom anderen freigegeben werden (Vier-Augen-Prinzip).
user-reset-person = Konto
user-reset-choose = Konto auswählen
user-reset-password = Neues Passwort
user-reset-confirm = Neues Passwort wiederholen
user-reset-submit = Neues Passwort setzen
user-reset-done = Neues Passwort für { $username } gesetzt. Die Person sollte es auf der Seite „Passwort“ ändern.
account-heading = Ihr Konto
account-password-heading = Passwort ändern
account-password-intro = Geben Sie Ihr aktuelles und ein neues Passwort ein. Ihre anderen Sitzungen werden beendet; diese bleibt angemeldet. Die Änderung steht im Audit-Protokoll.
account-password-current = Aktuelles Passwort
account-password-new = Neues Passwort
account-password-help = Mindestens 12 Zeichen und nicht Ihr Benutzername.
account-password-submit = Passwort ändern
account-password-busy = Wird geändert…
account-password-changed = Ihr Passwort wurde geändert.
account-password-by-other = Ihr Passwort wurde von einer Administration gesetzt. Ändern Sie es jetzt, damit nur Sie es kennen.

## Neue Analyse

new-analysis-heading = Neue Änderungsanalyse
new-analysis-intro = Vergleicht zwei exportierte Projektordner auf diesem Server. Pfade sind relativ zu { $root }.
new-analysis-title = Titel
new-analysis-old-path = Ordner der alten Version
new-analysis-new-path = Ordner der neuen Version
new-analysis-register-path = Register der Sicherheitsfunktionen (JSON)
new-analysis-hints-path = Modellhinweise (JSON)
new-analysis-paths-help = Schrägstriche verwenden, zum Beispiel press/old. Pfade außerhalb von { $root } und symbolische Links werden abgewiesen.
new-analysis-vendor-heading = Liste aus dem Herstellervergleich (optional)
new-analysis-vendor-intro = Wenn Sie das Ergebnis des Herstellervergleichs in eine Datei logicproof.vendor-compare/1 übertragen haben, gleicht LogicProof sie mit den eigenen Befunden ab. Die Datei, ihr Inhalts-Hash und Sie als angemeldete Person, die sie erfasst hat, werden in den signierten Änderungsnachweis eingebunden.
new-analysis-vendor-compare-path = Liste aus dem Herstellervergleich (JSON)
new-analysis-busy = Analyse läuft…
job-state-queued = Die Analyse wartet und startet, sobald ein Analyseplatz frei ist.
job-state-running = Die Analyse läuft. Diese Seite öffnet das Ergebnis, sobald es vorliegt.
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
meta-vendor-compare = Liste aus dem Herstellervergleich
meta-typed-by = erfasst von { $name }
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
qualifier-restart-only = Startwert oder Anlaufcode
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
approval-download-approval = Freigabeerklärung herunterladen
approval-download-key = Öffentlichen Schlüssel herunterladen
approval-file-note = Die Freigabeerklärung wird vom Server getrennt signiert. Sie nennt die angemeldete freigebende Person und verweist über Datei-Hash und Nachweis-Hash auf den Änderungsnachweis. Der Server verweigert eine Freigabe, wenn eine Administration beide Konten kontrolliert, direkt oder über von ihr eingerichtete Administrationskonten. Ohne die Zwei-Administratoren-Regel kann eine Administration dennoch Konten anlegen, die unabhängig wirken; prüfen Sie die Kontohistorie oben.
approval-author-account = Konto der Autorin bzw. des Autors
approval-approver-account = Konto der freigebenden Person
account-history = angelegt von { $created }; Passwort gesetzt von { $password }; Rollen vergeben von { $roles }
account-unknown = nicht erfasst
account-local-operator = dem Betreiber des Servers (offline)
verify-heading = Nachweis offline prüfen
verify-intro = Führen Sie den Befehl auf einem Rechner mit denselben Eingabeordnern aus. Er berechnet die Analyse neu und prüft die Signaturen des Nachweises und der Freigabeerklärung; er nutzt kein Netzwerk.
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
error-approval-not-found = Für diese Analyse gibt es keine signierte Freigabeerklärung.
error-input-username = Geben Sie einen Benutzernamen ein: 1 bis 64 Buchstaben, Ziffern, Punkte, Unterstriche oder Bindestriche.
error-input-display-name = Geben Sie einen Anzeigenamen ein (1 bis 120 Zeichen, keine Steuerzeichen).
error-input-password = Das Passwort erfüllt die Regeln nicht: mindestens 12 Zeichen, keine Steuerzeichen, nicht der Benutzername.
error-input-password-mismatch = Die beiden Passwörter stimmen nicht überein.
error-user-exists = Ein Konto mit diesem Benutzernamen gibt es bereits.
error-user-self = Ihr eigenes Konto können Sie hier nicht ändern. Bitten Sie eine andere Administration.
error-four-eyes-same-admin = Vier-Augen-Prinzip: Dieselbe Administration hat Ihr Konto und das Konto der Autorin bzw. des Autors eingerichtet (Passwort, bei der Zwei-Administratoren-Regel auch Anlage oder Rollen), direkt oder über ein von ihr eingerichtetes Administrationskonto. Ändern Sie zuerst Ihr eigenes Passwort oder bitten Sie eine freigebende Person, deren Konto jemand anderes eingerichtet hat.
error-user-admin-confirm-same = Zwei-Administratoren-Regel: Die Administration, die diese Berechtigung beantragt hat, kontrolliert Ihr Konto oder Sie kontrollieren ihres (eine hat das andere Konto angelegt oder dessen Passwort gesetzt). Bitten Sie eine von beiden unabhängige Administration um die Bestätigung.
error-server-busy = Der Server prüft gerade viele Passwörter. Versuchen Sie es gleich noch einmal.
error-input-vendor-compare-invalid = Die Liste aus dem Herstellervergleich konnte nicht gelesen werden. Prüfen Sie, ob sie eine gültige Datei logicproof.vendor-compare/1 ist.
error-input-vendor-compare-typed-by = Der Server erfasst Sie als angemeldete Autorin bzw. angemeldeten Autor als die Person, die die Liste aus dem Herstellervergleich erfasst hat. Ein anderer Name kann nicht angegeben werden.
error-input-too-large = Ein Eingabeordner überschreitet die Grenzen der Analyse (Anzahl der Dateien oder Gesamtgröße).
error-analysis-timeout = Die Analyse dauerte länger als das von der Administration festgelegte Zeitlimit und wurde abgebrochen.
error-analysis-memory = Die Analyse brauchte mehr Speicher als das von der Administration festgelegte Limit und wurde abgebrochen.
error-analysis-crashed = Der Analyseprozess wurde unerwartet beendet. Es wurde kein Ergebnis gespeichert. Details stehen im Serverprotokoll.
error-analysis-output-too-large = Das Analyseergebnis ist größer als das von der Administration festgelegte Limit. Es wurde kein Ergebnis gespeichert.
error-analysis-output-invalid = Das Analyseergebnis wurde abgelehnt, weil es die Prüfungen des Servers nicht bestanden hat. Es wurde kein Ergebnis gespeichert.
error-job-limit = Zu viele Ihrer Analysen warten oder laufen. Starten Sie diese, wenn eine davon fertig ist.
error-job-not-found = Der Analyseauftrag existiert nicht. Aufträge bleiben bei einem Neustart des Servers nicht erhalten.
error-job-invalid = Der Analyseauftrag konnte vom Analyseprozess nicht gelesen werden.
error-job-version = Der Analyseprozess hat eine andere LogicProof-Version als der Server. Bitten Sie die Administration, passende Versionen zu installieren.
error-sandbox-unavailable = Die Analyse wurde nicht gestartet: Die vorgeschriebene Betriebssystem-Isolierung (Sandbox) für den Analyseprozess ist auf diesem Server nicht verfügbar. Bitte wenden Sie sich an die Administration.
