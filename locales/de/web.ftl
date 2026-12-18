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
nav-account = Konto
home-disclaimer = Nur Entscheidungsunterstützung. LogicProof führt keine Abnahme von Änderungen durch; eine qualifizierte Person prüft und gibt jedes Ergebnis frei.
# UX-Q11: neu (Barrierefreiheit, WCAG 2.2.1), Prüfung ausstehend.
session-warning = Ihre Sitzung endet in etwa { $minutes } Minuten, weil keine Aktivität erfolgt ist. Eingegebener, noch nicht gesendeter Text geht dann verloren.
session-stay = Angemeldet bleiben

## Bewertungen, Status, Rollen

verdict-affected = Betroffen
verdict-not-affected = Nicht betroffen
verdict-unknown = Unbekannt
count-unknown = { $n } unbekannt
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
dashboard-intro = Was Ihre Aktion braucht, steht oben: Prüfungen, die auf Ihre Entscheidung warten, Ihre offenen Analysen und Erwähnungen. Darunter die zuletzt markierten Sicherheitsfunktionen und Ihre Projekte.
dashboard-empty = Sie sind noch in keinem Projekt Mitglied. Bitten Sie einen Administrator, Sie hinzuzufügen.
dashboard-empty-admin = Es gibt noch keine Projekte. Legen Sie eines auf der Projektseite an.
dashboard-admin-note = Als Administrator sehen Sie nur die Anzahl der Analysen. Inhalte von Analysen sehen Projektmitglieder.
dashboard-counts = Analysen nach Status
dashboard-waiting = Wartet auf Ihre Entscheidung
dashboard-waiting-none = Keine Prüfung wartet auf Ihre Entscheidung.
dashboard-flags = Zuletzt markierte Sicherheitsfunktionen
dashboard-flags-intro = Bewertungen „Betroffen“ und „Unbekannt“ aus den neuesten Analysen.
dashboard-flags-none = Keine Bewertung „Betroffen“ oder „Unbekannt“.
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
# UX-Q11: neu (ADR-0032, Zwei-Administratoren-Regel), Prüfung ausstehend.
users-two-admin-on = Die Zwei-Administratoren-Regel ist eingeschaltet: Ein Konto wird erst Administrator, wenn eine Administration es beantragt und eine zweite, unabhängige Administration bestätigt.
users-two-admin-off = Die Zwei-Administratoren-Regel ist ausgeschaltet: Eine Administration kann ein anderes Konto allein zum Administrator machen. Die Betriebsanleitung empfiehlt die Regel für Standorte mit zwei oder mehr Administrationen.
user-you = Sie
user-admin-pending = Nein; beantragt von { $name }, wartet auf eine zweite Administration
user-admin-requested = Administratorrechte für { $username } beantragt. Eine zweite, unabhängige Administration muss bestätigen. Der Antrag steht im Audit-Protokoll.
user-admin-confirmed = Administratorrechte für { $username } bestätigt. Die Änderung steht im Audit-Protokoll.
user-admin-requested-by-you = Von Ihnen beantragt; eine andere Administration muss bestätigen.
user-created-admin-requested = Administratorrechte sind beantragt; eine zweite Administration muss sie auf dieser Seite bestätigen.
user-confirm-admin = Administrator bestätigen
user-confirm-admin-for = Administrator bestätigen: { $username }
user-pending-heading = Wartet auf eine zweite Administration ({ $n })
user-pending-intro = Nach der Zwei-Administratoren-Regel bestätigt eine zweite Administration jeden Antrag. Der Server verweigert die Bestätigung durch eine Administration, die das Konto der beantragenden Person kontrolliert oder von ihr kontrolliert wird (eine hat die andere angelegt oder deren Passwort gesetzt).
user-pending-item = { $name } ({ $username }): Administratorrechte beantragt von { $by }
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
banner-blocking-body = Bewertungen, die von nicht lesbaren Inhalten abhängen, werden als Unbekannt angezeigt. Prüfen Sie den Einlesebericht, bevor Sie sich auf diese Analyse stützen.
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
sf-summary = { $affected } betroffen, { $unknown } unbekannt, { $notAffected } nicht betroffen; insgesamt { $changes ->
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
# Ein Eintrag für einen variablen Array-Index nennt die erreichten Array-Elemente (ADR-0061).
sf-incomplete-elements = { $n ->
    [one] { $n } Element erreicht
   *[other] { $n } Elemente erreicht
}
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

## Abgleich mit dem Herstellervergleich (WEB-09)
# UX-Q11: neue Texte (WEB-09, Barrierefreiheitsprüfung 2026-12-16) — Prüfung durch den Gründer / eine muttersprachliche Sicherheitsfachkraft ausstehend.

recon-heading = Abgleich mit dem Herstellervergleich
recon-none = Für diese Analyse wurde keine Liste aus dem Herstellervergleich angegeben; die Änderungen von LogicProof wurden daher nicht mit dem Herstellervergleich abgeglichen. Maßgeblich bleibt der Herstellervergleich; prüfen Sie ihn wie gewohnt.
recon-intro = Eine Person hat die Bausteine, die der Herstellervergleich als geändert zeigt, in eine Liste übertragen. LogicProof vergleicht diese Liste mit den Bausteinen, die es als geändert erkennt, und markiert jede Abweichung zur Klärung durch eine Person. Maßgeblich bleibt der Herstellervergleich. Der Abgleich ändert keine Bewertung auf dieser Seite.
recon-typed-by = Erfasst von
recon-typed-by-author = { $name } (angemeldete Autorin bzw. angemeldeter Autor; vom Server festgehalten)
recon-typed-by-stated = { $name } (angegeben, nicht authentifiziert)
recon-filter = Vergleichsfilter
recon-filter-f-blocks = Nur F-Bausteine
recon-filter-f-cert = Nur F-Bausteine, engerer Herstellerfilter (welche Bausteine er umfasst, ist nicht verifiziert)
recon-filter-standard-blocks = Nur Standardbausteine
recon-filter-all = Kein Filter (alle Bausteine verglichen)
recon-listed = Bausteine in der Liste
recon-listed-n = { $n ->
    [one] { $n } Baustein
   *[other] { $n } Bausteine
}
recon-source = Quelle, wie erfasst
recon-signatures = Gesamtsignatur F, alt und neu (wie erfasst)
recon-to = geändert zu
recon-differences = { $n ->
    [one] LogicProof markiert { $n } Abweichung zwischen seinen Änderungen und der Liste
   *[other] LogicProof markiert { $n } Abweichungen zwischen seinen Änderungen und der Liste
}
recon-differences-body = Jede Abweichung ist blockierend: Klären Sie sie mit der Entwicklung und erfassen Sie für jede eine Bewertung unter „Befunde und Bewertungen“, bevor die Analyse zur Prüfung gesendet oder freigegeben wird.
recon-no-differences = Keine Abweichung zwischen den Änderungen von LogicProof und der erfassten Liste innerhalb des Vergleichsfilters.
recon-count = { $status }: { $n }
recon-group-n = ({ $n ->
    [one] { $n } Eintrag
   *[other] { $n } Einträge
})
recon-status-only-vendor = Nur in der Herstellerliste
recon-status-only-logicproof = Nur in LogicProof
recon-status-no-match = Keine eindeutige Zuordnung
recon-status-signature = Gesamtsignatur F weicht ab
recon-status-matched = Übereinstimmend
recon-status-out-of-scope = Außerhalb des Filters
recon-meaning-only-vendor = Der Herstellervergleich zeigt eine Änderung, die LogicProof innerhalb des Vergleichsfilters nicht erkennt. Mögliche Ursachen: Der Export ist unvollständig, der Baustein wird vom System erzeugt, oder LogicProof hat eine Änderung übersehen. Prüfen Sie den Baustein im Herstellervergleich, bevor Sie entscheiden; hat LogicProof eine Änderung übersehen, melden Sie dies als Produktfehler.
recon-meaning-only-logicproof = LogicProof erkennt eine Änderung, die die erfasste Liste nicht zeigt. Prüfen Sie, ob beim Erfassen ein Baustein ausgelassen wurde und ob der Herstellervergleich den Filter { $filter } verwendet hat.
recon-meaning-no-match = Der erfasste Name oder die Bausteinnummer bezeichnet nicht genau einen Baustein; LogicProof kann ihn daher nicht zuordnen. Prüfen Sie Name und Nummer in der Liste.
recon-meaning-signature = Die erfassten Gesamtsignaturen F passen nicht zu den Änderungen an F-Bausteinen, die LogicProof erkennt. Prüfen Sie die Signaturen anhand der Ausdrucke beider Versionen.
recon-meaning-matched = Die Liste nennt den Baustein, und LogicProof erkennt eine Änderung darin. Hier ist nichts zu klären; die Auswirkung auf Sicherheitsfunktionen steht in den Bewertungen oben.
recon-meaning-out-of-scope = LogicProof erkennt eine Änderung in diesen Bausteinen, nach der Einordnung von LogicProof liegen sie aber außerhalb des Vergleichsfilters ({ $filter }); die Liste bestätigt sie daher weder, noch widerspricht sie ihnen. Ihre Auswirkung auf Sicherheitsfunktionen steht in den Bewertungen oben. Diese Gruppe wird auf dieser Seite aus der Änderungsliste ermittelt; sie ist nicht Teil des signierten Abgleichsergebnisses.
recon-number = Bausteinnummer { $n }
recon-vendor-note = Anmerkung in der Liste:
recon-seen = LogicProof erkennt:
recon-seen-categories = Änderungen, die LogicProof erkennt:
recon-candidates = { $n ->
    [one] { $n } mögliche Erklärung (angeboten, nie automatisch angewendet)
   *[other] { $n } mögliche Erklärungen (angeboten, nie automatisch angewendet)
}
recon-invisible-named = Nicht einsehbarer Inhalt, in der Liste genannt (unveränderter Zustand nicht belegt)
recon-established = Nicht einsehbarer Inhalt, innerhalb des Filters und nicht genannt (unveränderter Zustand aus der Liste übernommen, Regel V4)
recon-notes = Hinweise aus dem Abgleich
recon-binding-heading = So bindet der Änderungsnachweis diese Liste
recon-binding-intro = Der Änderungsnachweis bindet diese Liste (record-binding/2): den SHA-256 der Datei, den Hash ihres Inhalts und die Person, die sie erfasst hat. logicproof verify --vendor-compare berechnet beide Hashes neu und führt die Analyse mit der Liste erneut aus. Ändert sich die Listendatei nach der Analyse, verweigert der Server die Freigabe.
recon-binding-file = Listendatei
recon-binding-sha256 = SHA-256 der Datei
recon-binding-sha256-older = für Analysen vor dieser Serverversion nicht angezeigt (siehe Audit-Protokolleintrag des Imports)
recon-binding-content-hash = Inhalts-Hash
recon-binding-typed-by = Erfasst von (pseudonyme Kennung)
recon-binding-recon-hash = Abgleichs-Hash
recon-banner = { $n ->
    [one] LogicProof und die erfasste Herstellerliste weichen an { $n } Stelle ab
   *[other] LogicProof und die erfasste Herstellerliste weichen an { $n } Stellen ab
}
recon-banner-body = Jede Abweichung ist blockierend. Lesen Sie den Abgleich, bevor Sie entscheiden.
recon-banner-show = Abgleich anzeigen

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
approve-reason-help = Mindestens { $min } Zeichen.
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
# UX-Q11: neu (ADR-0032), Prüfung ausstehend.
account-controlled-by = kontrollierende Administration: { $list }
account-controlled-none = kontrollierende Administration: keine festgehalten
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
error-store-unavailable = Der Server erreicht seine Datenbank gerade nicht. Versuchen Sie es in einer Minute erneut; wenn das Problem bleibt, wenden Sie sich an die Administration.
error-analysis-internal = Die Analyse konnte nicht abgeschlossen werden. Details stehen im Serverprotokoll.
error-api-not-found = Diese Funktion ist auf dem Server nicht verfügbar.
error-auth-required = Bitte melden Sie sich an.
error-auth-expired = Ihre Sitzung ist abgelaufen. Bitte melden Sie sich erneut an.
error-auth-invalid = Benutzername oder Passwort ist falsch.
error-auth-locked = Zu viele Fehlversuche. Warten Sie einige Minuten und versuchen Sie es erneut.
error-csrf-invalid = Die Anfrage wurde abgewiesen, weil die Seite veraltet ist. Laden Sie die Seite neu und versuchen Sie es erneut.
error-login-missing = Geben Sie Benutzername und Passwort ein.
error-input-missing = Füllen Sie alle Pflichtfelder aus.
# UX-Q11: neu, Prüfung ausstehend.
error-fields-missing = Füllen Sie die Pflichtfelder aus: { $fields }.
error-input-name = Geben Sie einen Projektnamen ein (1 bis 120 Zeichen, keine Steuerzeichen).
error-input-title = Geben Sie einen Titel ein (1 bis 200 Zeichen, keine Steuerzeichen).
error-input-folder = Ein Projektordner konnte nicht als TIA-Portal-Export gelesen werden.
error-input-register-invalid = Das Register der Sicherheitsfunktionen konnte nicht gelesen werden. Prüfen Sie, ob es gültiges Register-JSON ist.
error-input-hints-invalid = Die Datei mit Modellhinweisen konnte nicht gelesen werden.
error-inputs-changed = Die Eingabedateien oder die Analyseeinstellungen des Servers haben sich nach der Analyse geändert. Legen Sie eine neue Analyse mit den aktuellen Dateien an.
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
error-analysis-too-large = Das Projekt ist zu groß für die Grenze der Graphgröße der Analyse (Servereinstellung analysis.max_counted_nodes). Es wurde nichts analysiert und kein Ergebnis gespeichert. Analysieren Sie einen kleineren Ordner, oder fragen Sie die Administration, ob dieser Server genug Speicher hat, um die Grenze im Abschnitt analysis der Serverkonfiguration zu erhöhen.
error-job-limit = Zu viele Ihrer Analysen warten oder laufen. Starten Sie diese, wenn eine davon fertig ist.
error-job-not-found = Der Analyseauftrag existiert nicht. Aufträge bleiben bei einem Neustart des Servers nicht erhalten.
error-job-invalid = Der Analyseauftrag konnte vom Analyseprozess nicht gelesen werden.
error-job-version = Der Analyseprozess hat eine andere LogicProof-Version als der Server. Bitten Sie die Administration, passende Versionen zu installieren.
error-sandbox-unavailable = Die Analyse wurde nicht gestartet: Die vorgeschriebene Betriebssystem-Isolierung (Sandbox) für den Analyseprozess ist auf diesem Server nicht verfügbar. Bitte wenden Sie sich an die Administration.

## Professionelle Oberfläche und Kontrolle durch die Nutzer (ADR-0049). Entwurf, muttersprachliche Prüfung offen.
nav-menu = Menü
nav-settings = Einstellungen
nav-help = Hilfe
account-intro = Ihr Passwort und wie Ihr Konto eingerichtet wurde. Anzeigeeinstellungen finden Sie unter Einstellungen.
not-found-body = Diese Adresse führt zu keiner Seite von LogicProof. Prüfen Sie den Link oder beginnen Sie neu.
not-found-dashboard = Zur Übersicht
undo = Rückgängig
retry = Erneut versuchen
load-failed = Die Seite konnte nicht geladen werden.
toast-region = Meldungen
toast-dismiss = Schließen: { $text }
confirm-cancel = Abbrechen
toc-label = Auf dieser Seite
action-print = Drucken
analysis-go-review = Zur Prüfung
verdict-help-summary = Was bedeuten die Bewertungen?
verdict-help-more = Alle Begriffe in der Hilfe
help-verdict-unknown = LogicProof kann nicht entscheiden, zum Beispiel weil Code fehlt, geschützt ist oder nicht analysiert werden konnte. Eine Person muss diese Sicherheitsfunktion prüfen. Unbekannt wird nie als nicht betroffen behandelt.
help-verdict-affected = Mindestens eine Änderung erreicht über einen Nachweispfad einen Ausgang dieser Sicherheitsfunktion. Die vorgeschlagenen Nachprüfungen sind ein Ausgangspunkt; den Umfang entscheidet eine Person.
help-verdict-not-affected = Im analysierten Code erreicht keine Änderung einen Ausgang dieser Sicherheitsfunktion. Das gilt nur für die Eingaben, die LogicProof erhalten hat.

## Tabellen
table-count = { $n ->
    [one] 1 Zeile
   *[other] { $n } Zeilen
}
table-showing = Zeilen { $from } bis { $to } von { $n } (von { $total } insgesamt)
table-no-match = Keine Zeile passt zu „{ $q }“.
table-clear-filter = Filter leeren
table-pages = Seiten von { $caption }
table-page = Seite { $page } von { $pages }
table-previous = Vorherige Seite
table-next = Nächste Seite

## Übersicht als Arbeitsliste
queue-heading = Braucht Ihre Aktion
queue-reviews = { $n ->
    [one] 1 Prüfung wartet auf Ihre Entscheidung
   *[other] { $n } Prüfungen warten auf Ihre Entscheidung
}
queue-mine = { $n ->
    [one] 1 Ihrer Analysen ist offen
   *[other] { $n } Ihrer Analysen sind offen
}
queue-mentions = { $n ->
    [one] 1 ungelesene Erwähnung
   *[other] { $n } ungelesene Erwähnungen
}
queue-mine-heading = Ihre offenen Analysen
queue-mine-intro = Analysen, die Sie erstellt haben und die ein Entwurf sind oder an Sie zurückgegeben wurden.
queue-mine-none = Keine Ihrer Analysen ist offen.
queue-mentions-heading = Ungelesene Erwähnungen
queue-mentions-none = Keine ungelesene Erwähnung.
dashboard-projects-heading = Ihre Projekte

## Projekte, Projekt und Releases
projects-intro = Die Projekte, in denen Sie Mitglied sind. Öffnen Sie ein Projekt, um eine Analyse zu starten oder seine Releases zu sehen.
projects-filter = Projekte filtern
project-created = Projekt { $name } ({ $id }) wurde angelegt.
analyses-filter = Analysen filtern
members-filter = Mitglieder filtern
new-analysis-jump = Neue Analyse
releases-go-create = Neues Release
releases-filter = Releases filtern
releases-serials-filter = Seriennummern filtern
users-filter = Konten filtern
users-none = Es gibt noch keine Konten.

## Befunde, Entwürfe und Zähler
findings-show-legend = Befunde anzeigen
findings-show-all = Alle ({ $n })
findings-show-open = Ohne Bewertung ({ $n })
findings-open-none = Jeder blockierende Befund hat eine Bewertung.
draft-restored = Ihr noch nicht gesendeter Text wurde wiederhergestellt (nur auf diesem Gerät gespeichert).
draft-discard = Wiederhergestellten Text verwerfen
draft-discarded = Wiederhergestellter Text verworfen.
counter-sentence = { $chars } Zeichen, { $words } Wörter: nötig sind mindestens { $min } Zeichen und { $minWords } Wörter.
counter-sentence-ok = { $chars } Zeichen, { $words } Wörter: lang genug.
counter-chars = { $chars } Zeichen: nötig sind mindestens { $min }.
counter-chars-ok = { $chars } Zeichen: lang genug.
sendback-reason-help = Mindestens { $min } Zeichen. Die Autorin oder der Autor sieht diese Begründung.

## Bestätigungen
confirm-approve-title = { $id } freigeben?
confirm-approve-body = Der Server signiert den Änderungsnachweis mit dem Nachweis-Hash { $hash } in Ihrem Namen und trägt Ihre Freigabe mit Ihrer Begründung in das Audit-Protokoll ein.
confirm-approve-after = Eine Freigabe wird danach nicht bearbeitet. Ändert sich später eine Bewertung, wird die Freigabe zurückgezogen und die Analyse geht zurück in die Prüfung.
confirm-approve-ok = Freigeben und signieren
confirm-reject-title = { $id } ablehnen?
confirm-reject-body = Eine abgelehnte Analyse kann nicht wieder geöffnet werden; es muss eine neue Analyse angelegt werden. Ihre Begründung sieht die Autorin oder der Autor; sie steht im Audit-Protokoll.
confirm-reject-ok = Analyse ablehnen
confirm-needs-analysis-title = { $id } zur Nacharbeit zurückgeben?
confirm-needs-analysis-body = Die Autorin oder der Autor kann die Bewertungen ändern und die Analyse erneut zur Prüfung senden. Ihre Begründung wird angezeigt und im Audit-Protokoll festgehalten.
confirm-needs-analysis-ok = Zurückgeben
confirm-disp-title = Bewertung von { $subject } ändern?
confirm-disp-body = { $id } ist freigegeben. Eine geänderte Bewertung zieht die Freigabe zurück und gibt die Analyse zurück in die Prüfung; das Audit-Protokoll hält fest, was sich geändert hat.
confirm-disp-ok = Ändern und Freigabe zurückziehen
confirm-release-title = Release { $label } anlegen?
confirm-release-body = { $n ->
    [one] Der Server erstellt das Nachweispaket aus 1 freigegebenen Änderung ({ $ids }) und trägt das Release in das Audit-Protokoll ein.
   *[other] Der Server erstellt das Nachweispaket aus { $n } freigegebenen Änderungen ({ $ids }) und trägt das Release in das Audit-Protokoll ein.
}
confirm-release-permanent = Ein Release kann danach weder gelöscht noch bearbeitet werden. Eine spätere Änderung braucht ein neues Release.
confirm-release-ok = Release anlegen
confirm-user-sessions = Die Änderung steht im Audit-Protokoll und beendet die Sitzungen des Kontos.
confirm-user-disable-title = Konto { $username } sperren?
confirm-user-disable-body = Die Person kann sich nicht mehr anmelden, bis eine Administratorin oder ein Administrator das Konto wieder freischaltet.
confirm-user-disable-ok = Konto sperren
confirm-user-revoke-title = { $username } die Administratorrechte entziehen?
confirm-user-revoke-body = Die Person kann danach keine Konten, Projekte oder Rollen mehr verwalten.
confirm-user-revoke-ok = Administratorrechte entziehen
confirm-user-grant-title = { $username } zum Administrator machen?
confirm-user-grant-body = Administratoren verwalten Konten, Projekte und Rollen. Mit der Zwei-Administratoren-Regel muss eine zweite Administratorin oder ein zweiter Administrator bestätigen.
confirm-user-grant-ok = Zum Administrator machen
confirm-user-unlink-title = Single-Sign-on-Verknüpfung von { $username } entfernen?
confirm-user-unlink-body = Die Person kann sich nicht mehr per Single Sign-on anmelden, bis das Konto wieder verknüpft ist.
confirm-user-unlink-ok = Verknüpfung entfernen

## Tastenkürzel
kbd-open = Tastenkürzel
kbd-heading = Tastenkürzel
kbd-intro = Einzeltasten wirken, wenn der Cursor nicht in einem Textfeld steht. Drücken Sie die Tasten nacheinander, nicht gleichzeitig.
kbd-off-note = Einzeltasten-Kürzel sind ausgeschaltet. Schalten Sie sie unten oder in den Einstellungen ein.
kbd-never = Kürzel senden, geben frei oder löschen nie etwas; sie bewegen nur den Fokus und öffnen Seiten.
kbd-close = Schließen
kbd-or = oder
kbd-col-keys = Tasten
kbd-col-action = Aktion
kbd-scope-global = Überall
kbd-scope-analysis = In einer Analyse
kbd-scope-trace = In einem Rückverfolgungsgraphen
kbd-help = Diese Liste der Kürzel anzeigen
kbd-search = Zum Filterfeld der Seite
kbd-go-dashboard = Zur Übersicht
kbd-go-projects = Zu den Projekten
kbd-go-settings = Zu den Einstellungen
kbd-go-help = Zur Hilfe
kbd-escape = Dialog oder Menü schließen
kbd-next-item = Nächste Sicherheitsfunktion oder nächster Befund
kbd-previous-item = Vorherige Sicherheitsfunktion oder vorheriger Befund
kbd-review = Zum Abschnitt Prüfung
kbd-trace-toggle = Zwischen Graph und Tabelle wechseln

## Einstellungen (nur in diesem Browser gespeichert)
settings-heading = Einstellungen
settings-intro = Anzeigeeinstellungen für Sie auf diesem Gerät. Sie werden nur in diesem Browser gespeichert und nie an den Server gesendet.
settings-saved-local = Änderungen wirken sofort und bleiben in diesem Browser gespeichert.
settings-not-kept = Dieser Browser erlaubt LogicProof nicht, Einstellungen zu speichern. Sie gelten, bis Sie die Seite schließen.
settings-language-heading = Sprache
settings-language = Sprache der Oberfläche
settings-language-auto = Wie im Browser
settings-language-en = English
settings-language-de = Deutsch
settings-language-help = Berichte haben eine eigene Sprache, die Sie beim Herunterladen wählen.
settings-appearance-heading = Darstellung
settings-theme = Farbschema
settings-theme-system = Wie im Betriebssystem
settings-theme-light = Hell
settings-theme-dark = Dunkel
settings-density = Abstände in Tabellen und Listen
settings-density-comfortable = Großzügig
settings-density-comfortable-help = Mehr Abstand zwischen Zeilen; leichter zu lesen und zu treffen.
settings-density-compact = Kompakt
settings-density-compact-help = Mehr Zeilen auf dem Bildschirm; Bedienelemente bleiben mindestens 24 Pixel groß.
settings-motion = Bewegung
settings-motion-system = Wie im Betriebssystem
settings-motion-reduce = Bewegung immer reduzieren
settings-work-heading = Arbeit
settings-time = Zeitangaben
settings-time-utc = UTC (wie in den Nachweisen)
settings-time-local = Ortszeit dieses Geräts
settings-time-example = Beispiel: { $example }
settings-time-help = Nachweise und Audit-Protokoll speichern immer UTC. Zeigen Sie auf eine Zeitangabe, um den gespeicherten Wert zu sehen.
settings-start = Startseite nach der Anmeldung
settings-start-dashboard = Übersicht
settings-start-projects = Projekte
settings-rows = Zeilen pro Tabellenseite
settings-keys-heading = Tastatur
settings-keys-help = Einzeltasten-Kürzel wie „j“ oder „?“ können die Spracheingabe stören. Schalten Sie sie hier aus; Tab, Eingabe und Escape wirken weiter.
settings-shortcuts-on = Einzeltasten-Kürzel an
settings-device-heading = Dieses Gerät
settings-device-intro = Noch nicht gesendete Texte (Begründungen, Kommentare) bleiben bis zu 30 Tage in diesem Browser gespeichert, damit sie nicht verloren gehen. Beim Senden werden sie gelöscht.
settings-drafts-count = { $n ->
    [0] Es sind keine ungesendeten Texte gespeichert.
    [one] 1 ungesendeter Text ist gespeichert.
   *[other] { $n } ungesendete Texte sind gespeichert.
}
settings-drafts-delete = Ungesendete Texte löschen
settings-drafts-deleted = { $n ->
    [one] 1 ungesendeter Text gelöscht.
   *[other] { $n } ungesendete Texte gelöscht.
}
settings-reset = Einstellungen zurücksetzen
settings-reset-done = Einstellungen auf die Vorgaben zurückgesetzt.

## Hilfe und Glossar
help-heading = Hilfe und Glossar
help-intro = Die Begriffe von LogicProof in einfachen Worten. LogicProof markiert und schlägt vor; die im Nachweis genannten Personen entscheiden.
help-keys-intro = Jede Aktion geht allein mit der Tastatur. Einzeltasten-Kürzel sind freiwillig und lassen sich in den Einstellungen ausschalten.
help-verdicts-heading = Bewertungen
help-verdicts-intro = Jede Sicherheitsfunktion des Registers erhält pro Analyse eine Bewertung, angezeigt mit Zeichen und Wort, nie nur durch Farbe.
help-rules-heading = Regeln V1 bis V5
help-rules-intro = Die Bewertung folgt festen Regeln. Die Seite einer Sicherheitsfunktion nennt die Regel, die entschieden hat.
help-qualifiers-heading = Zusätze zu „Betroffen“
help-qualifier-restart-only = Auf jedem Pfad haben sich nur Startwerte, Remanenz-Kennzeichen oder Anlaufcode geändert. Die Änderung wirkt, wenn Startwerte geladen werden; wann genau, hängt vom Hersteller ab (UNVERIFIED).
help-qualifier-timing = Auf jedem Pfad hat sich nur ein Zeitwert oder eine Zeiteinstellung geändert.
help-qualifier-context-merged = Jeder Pfad fasst Aufrufkontexte zusammen; den Pfad gibt es für diese Instanz vielleicht nicht.
help-qualifier-coarse = Jeder Pfad führt über eine Anweisung, deren genaues Verhalten an den Anschlüssen LogicProof nicht verifiziert hat.
help-dispositions-heading = Bewertungen von Befunden
help-dispositions-intro = Eine Person erfasst für jeden blockierenden Befund eine Bewertung, bevor die Analyse zur Prüfung gehen kann.
help-status-heading = Status einer Analyse
help-status-draft = Die Autorin oder der Autor arbeitet daran: Bewertungen können erfasst und geändert werden.
help-status-in-review = Zur Prüfung gesendet; wartet auf die Entscheidung einer freigebenden Person.
help-status-needs-analysis = Mit Begründung zurückgegeben; die Autorin oder der Autor kann sie ändern und erneut senden.
help-status-approved = Eine freigebende Person hat sie signiert. Änderungsnachweis und Freigabeerklärung stehen auf der Analyseseite.
help-status-rejected = Mit Begründung abgelehnt; kann nicht wieder geöffnet werden. Legen Sie eine neue Analyse an.
help-review-heading = Prüfung und Nachweise
help-four-eyes = Vier-Augen-Prinzip
help-four-eyes-text = Wer eine Analyse erstellt hat, kann sie nicht freigeben. Standardmäßig kann auch nicht freigeben, wer die Bewertung eines blockierenden Befunds erfasst oder zuletzt geändert hat; die Analyseseite nennt die geltende Richtlinie. Der Server setzt diese Regeln durch, nicht die Seite.
help-evidence-path = Nachweispfad
help-evidence-path-text = Die Kette von Elementen von einer Änderung bis zu einem Ausgang einer Sicherheitsfunktion, die zur Bewertung geführt hat. Jeder Schritt lässt sich im Code nachprüfen.
help-unchanged-affected = Unverändert, aber betroffen
help-reconciliation = Abgleich mit dem Herstellervergleich
help-record = Signierter Änderungsnachweis
help-record-text = Der Server signiert Analyseergebnis, Bewertungen und Freigabe mit seinem Schlüssel. Der Nachweis lässt sich später offline prüfen.
help-hash = Nachweis-Hash
help-hash-text = Ein Fingerabdruck (SHA-256) des Nachweises. Gleiche Eingaben ergeben immer denselben Hash; ein veränderter Nachweis fällt also auf.
help-stale = Zurückgezogene Freigabe
help-stale-text = Eine Freigabe wird zurückgezogen, wenn sich danach eine Bewertung ändert oder der Server einen anderen Regelsatz verwendet. Das Audit-Protokoll behält die zurückgezogene Freigabe.

## UI-Folgearbeiten (ADR-0052): Befehlspalette, Tastenbelegung, Anmeldung, gerenderte Änderungen, Rückverfolgung
## Entwurf für die muttersprachliche Prüfung.
palette-open = Befehle
palette-heading = Gehe zu oder tue
palette-search = Seiten und Aktionen suchen
palette-help = Tippen Sie zum Filtern. Pfeil hoch und runter wählen, Eingabe führt aus, Escape schließt. Nichts hier sendet, gibt frei oder signiert.
palette-results = Seiten und Aktionen
palette-count = { $n ->
    [one] 1 Treffer
   *[other] { $n } Treffer
}
palette-none = Nichts passt zu „{ $q }“.
palette-group-page = Auf dieser Seite
palette-group-go = Gehe zu
palette-group-prefs = Anzeige und Tastatur
palette-go-words = gehe öffnen seite
palette-section-words = abschnitt springen
palette-trace-words = trace rückverfolgung rückverfolgungsgraph graph pfad
palette-trace-current = Rückverfolgungsgraph der aktuellen Sicherheitsfunktion
palette-trace-of = Rückverfolgungsgraph von { $sf } { $name }
palette-go-analysis = Analyse { $aid }
palette-go-changes = Gerenderte Änderungen von { $aid }
palette-go-project = Projekt { $pid }
palette-go-releases = Releases von { $pid }
palette-shortcuts = Tastenkürzel anzeigen
palette-shortcuts-words = tasten tastatur kürzel
palette-keys-off = Einzeltasten-Kürzel ausschalten
palette-keys-on = Einzeltasten-Kürzel einschalten
palette-lang = Sprache: { $lang }
palette-theme-light = Farbschema: hell
palette-theme-dark = Farbschema: dunkel
palette-theme-system = Farbschema: wie im Betriebssystem
kbd-palette = Befehlspalette: Seiten und Aktionen suchen
kbd-go = „Gehe zu“ beginnen (dann die zweite Taste)
kbd-next-finding = Nächster Befund
kbd-previous-finding = Vorheriger Befund
kbd-next-function = Nächste Sicherheitsfunktion
kbd-previous-function = Vorherige Sicherheitsfunktion
kbd-evidence = Nachweispfad der aktuellen Sicherheitsfunktion
kbd-comment = Den aktuellen Befund kommentieren
kbd-choice-1 = Erste Bewertung des aktuellen Befunds wählen (Sie speichern sie selbst)
kbd-choice-2 = Zweite Bewertung des aktuellen Befunds wählen (Sie speichern sie selbst)
kbd-choice-3 = Dritte Bewertung des aktuellen Befunds wählen (Sie speichern sie selbst)
kbd-next-change = Nächste Änderung
kbd-previous-change = Vorherige Änderung
kbd-diff-layout = Zwischen nebeneinander und untereinander wechseln
kbd-scope-changes = In gerenderten Änderungen
kbd-scope-go = Nach der „Gehe zu“-Taste
kbd-layout-note = Tasten werden am getippten Zeichen erkannt und funktionieren daher auch mit deutscher Tastatur. Tasten, die dort AltGr oder Umschalt brauchen, lassen sich auf Buchstaben ändern.
kbd-change-keys = Tasten in den Einstellungen ändern
help-back-to-sign-in = Zurück zur Anmeldung
login-help-heading = Probleme bei der Anmeldung?
login-help-password = Passwort vergessen? Bitten Sie eine Administratorin oder einen Administrator dieses Servers, ein neues zu setzen. Ein Zurücksetzen per E-Mail gibt es nicht.
login-help-locked = Nach { $attempts } Fehlversuchen ist das Konto { $minutes } Minuten gesperrt. Versuchen Sie es danach erneut.
login-help-session = Eine Sitzung endet nach { $idle } Minuten ohne Aktivität und spätestens nach { $hours } Stunden. Nicht gesendete Texte bleiben in diesem Browser erhalten.
login-help-sso = Wenn Ihr Standort { $provider } nutzt, verwenden Sie die Schaltfläche oben. Ihr Konto muss vorher von der Administration angelegt oder bestätigt worden sein.
login-help-cookie = LogicProof braucht sein Sitzungs-Cookie für diese Seite. Erlauben Sie Cookies für diese Adresse.
login-username-missing = Geben Sie Ihren Benutzernamen ein.
login-password-missing = Geben Sie Ihr Passwort ein.
login-show-password = Passwort anzeigen
login-caps-lock = Die Feststelltaste ist aktiv.
settings-diff = Gerenderte Änderungen
settings-diff-auto = Nebeneinander auf breiten Bildschirmen, untereinander auf schmalen
settings-diff-auto-help = Unter etwa 640 Pixeln stehen alte und neue Version immer untereinander.
settings-diff-side = Nebeneinander
settings-diff-stacked = Untereinander (alt über neu)
settings-keymap-heading = Tastenbelegung
settings-keymap-help = Tippen Sie ein Zeichen in ein Feld, um es für diese Aktion zu verwenden; es gilt sofort. Eine Taste, die eine andere Aktion auf derselben Seite schon nutzt, wird nicht gespeichert. Tasten werden am getippten Zeichen erkannt (unabhängig vom Tastaturlayout).
settings-keymap-col-where = Wo
settings-keymap-col-key = Taste
settings-keymap-col-default = Vorgabe
settings-key-label = Taste für: { $action }
settings-key-saved = { $action }: jetzt „{ $key }“.
settings-key-empty = Tippen Sie ein Zeichen. Die Taste bleibt „{ $key }“.
settings-key-invalid = Verwenden Sie ein sichtbares Zeichen, kein Leerzeichen. Die Taste bleibt „{ $key }“.
settings-key-conflict = „{ $typed }“ ist schon für „{ $other }“ belegt. Nicht gespeichert; die Taste bleibt „{ $key }“. Ändern Sie zuerst die andere Aktion oder wählen Sie eine andere Taste.
settings-key-is-default = (Vorgabe)
settings-key-reset = Zurück auf „{ $key }“
settings-key-reset-label = Zurück auf „{ $key }“: { $action }
settings-keys-reset = Tastenbelegung zurücksetzen
settings-keys-reset-done = Tastenbelegung auf die Vorgaben zurückgesetzt.
settings-keys-changed = { $n ->
    [0] Alle Tasten entsprechen den Vorgaben.
    [one] 1 Taste geändert.
   *[other] { $n } Tasten geändert.
}
settings-drafts-policy-on = Die Administration hat diesen Server so eingestellt, dass nicht gesendete Texte auf diesem Gerät beim Abmelden gelöscht werden.
settings-drafts-policy-off = Beim Abmelden bleiben nicht gesendete Texte erhalten. Löschen Sie sie auf einem gemeinsam genutzten Rechner hier.
diff-page-layout = Anordnung
diff-page-layout-side = Nebeneinander
diff-page-layout-stacked = Untereinander
diff-page-cmd-side = Alt und neu nebeneinander zeigen
diff-page-cmd-stacked = Alt über neu zeigen (untereinander)
diff-page-position = Änderung { $n } von { $total }
diff-page-previous = Vorherige Änderung
diff-page-next = Nächste Änderung
diff-page-full-size = Zeichnung in voller Größe
diff-page-table-side = Tabellenansicht: { $side }
diff-page-side-empty = In dieser Version nichts.
trace-cmd-toggle = Zwischen Graph und Tabelle wechseln
trace-cmd-path = Zum Änderungspfad
trace-error-help = Der Graph wird aus der gespeicherten Analyse erstellt. Bleibt er nicht verfügbar, öffnen Sie die Analyse: Ihre Nachweispfade enthalten dieselbe Kette in Worten.
trace-summary-rule = Entschieden durch
trace-summary-no-path = keiner gemeldet
trace-summary-steps = { $n ->
    [one] 1 Schritt
   *[other] { $n } Schritte
}
trace-summary-shown = Angezeigt
trace-summary-counts = { $nodes } Elemente, { $edges } Verbindungen
trace-keys-off = Tasten: Tab springt in den Graphen, Pfeiltasten wechseln zwischen Elementen, Eingabe oder Leertaste zeigt die Details eines Elements.
