# LogicProof-Webanwendung — Deutsch: Single Sign-on (OpenID Connect, ADR-0041). Wird nach
# web.ftl geladen; jeder Schlüssel muss in jeder Sprache vorhanden sein (NFR-070).
# Formulierungsregeln: POLICIES_DRAFT §6 (weist hin, schlägt vor, Nachweis; nie „zertifiziert“).

## Anmeldeseite

login-sso = Mit { $provider } anmelden
login-sso-or = oder mit einem lokalen Konto anmelden
login-sso-help = Sie werden zu { $provider } und zurück geleitet. Ihr Administrator muss Ihr Konto vorher angelegt oder freigegeben haben.

## Hinweise nach dem Weg über den Identitätsanbieter

sso-notice-linked = Single Sign-on mit { $provider } ist jetzt mit Ihrem Konto verknüpft.
sso-notice-reauth-ok = Ihre Identität wurde bei { $provider } bestätigt. Kehren Sie zum Tab mit dem Freigabeformular zurück, um die Freigabe abzuschließen; diesen Tab können Sie schließen.
sso-notice-dismiss = Schließen
sso-provider-fallback = Ihrem Identitätsanbieter

## Kontoseite

account-sso-heading = Single Sign-on
account-sso-linked = Single Sign-on mit { $provider } ist mit diesem Konto verknüpft.
account-sso-not-linked = Sie können sich statt mit Ihrem Passwort mit { $provider } anmelden, nachdem Sie es mit diesem Konto verknüpft haben. Zum Verknüpfen bestätigen Sie mit Ihrem Passwort und melden sich dann einmal bei { $provider } an.
account-sso-link = { $provider } verknüpfen
account-sso-no-password = Dieses Konto hat kein lokales Passwort: Sie melden sich nur mit { $provider } an. Ein Administrator kann bei Bedarf ein Passwort setzen.
account-sso-list = Verknüpfte Identitäten
account-sso-issuer = Aussteller
account-sso-subject = Subjekt (Identität beim Anbieter)
account-sso-linked-at = Verknüpft
account-sso-linked-by = Verknüpft von
account-sso-by-self = Ihnen, mit Ihrem Passwort als Nachweis
account-sso-by-administrator = Einem Administrator
account-sso-by-just-in-time = Automatisch bei der ersten Anmeldung (Konto aus Single Sign-on angelegt)
account-sso-unlink = Verknüpfung entfernen
account-sso-unlink-question = Verknüpfung mit { $provider } entfernen?
account-sso-unlink-body = Sie können sich nicht mehr mit { $provider } anmelden, bis Sie es erneut verknüpfen. Sie melden sich weiter mit Ihrem Passwort an. Ihre anderen Sitzungen enden; das Entfernen wird im Audit-Protokoll festgehalten.
account-sso-unlink-ends-session = Diese Sitzung wurde mit { $provider } angemeldet; sie endet daher ebenfalls, und Sie werden gebeten, sich erneut anzumelden.
account-sso-unlinked = Die Verknüpfung mit { $provider } wurde entfernt. Ihre anderen Sitzungen wurden beendet.
account-sso-proof-intro = Geben Sie Ihr Passwort ein, um zu bestätigen, dass Sie es sind. Danach werden Sie zur Anmeldung zu { $provider } weitergeleitet; die Bestätigung gilt für eine Verknüpfung innerhalb von 5 Minuten.
account-sso-proof-password = Ihr Passwort
account-sso-proof-submit = Bestätigen und weiter zu { $provider }
account-sso-password-ends-link = Wenn Sie Ihr Passwort ändern, wird auch die Verknüpfung mit { $provider } entfernt. Sie können sie danach erneut anlegen.
account-sso-ended-by-password = Die Verknüpfung mit { $provider } wurde mit der Passwortänderung entfernt. Verknüpfen Sie es erneut, wenn Sie sich weiter mit { $provider } anmelden möchten.

## Freigabe mit Single Sign-on (erneute Anmeldung beim Anbieter)

approve-sso-heading = Identität bestätigen
approve-sso-help = Melden Sie sich in einem neuen Tab erneut bei { $provider } an. Die Bestätigung gilt für eine Freigabe innerhalb von 5 Minuten. Für diese Sitzung wird kein Passwort verwendet.
approve-sso-confirm = Erneut bei { $provider } anmelden
approve-sso-new-tab = (öffnet in einem neuen Tab)
approve-sso-waiting = Noch nicht bestätigt. Nachdem Sie sich bei { $provider } angemeldet haben, bemerkt dieses Formular es innerhalb weniger Sekunden.
approve-sso-fresh = Bei { $provider } bestätigt. Geben Sie innerhalb von 5 Minuten frei.
approve-sso-check = Erneut prüfen

## Verwaltung: Anmeldeanfragen und Verknüpfungen

users-sso-requests-heading = Single-Sign-on-Anfragen
users-sso-requests-intro = Personen, die sich bei { $provider } ohne verknüpftes Konto angemeldet haben. Legen Sie ein Konto an, um sie einzulassen (es hat keine Rollen, bis Sie welche vergeben), oder verwerfen Sie die Anfrage. Name und Benutzername des Anbieters sind nur Hinweise; die Identität ist Aussteller und Subjekt.
users-sso-requests-none = Keine offenen Anfragen.
col-sso-subject = Identität (Aussteller, Subjekt)
col-sso-hints = Hinweise des Anbieters
col-sso-last = Letzter Versuch
col-sso-attempts = Versuche
users-sso-username = Benutzername für das neue Konto
users-sso-display-name = Anzeigename für das neue Konto
users-sso-create = Konto anlegen
users-sso-dismiss = Anfrage verwerfen
users-sso-created = Konto { $username } angelegt und verknüpft. Vergeben Sie seine Rollen auf den Projektseiten.
users-sso-dismissed = Anfrage verworfen.
users-sso-linked = mit Single Sign-on verknüpft
users-sso-unlink = Single-Sign-on-Verknüpfung entfernen
users-sso-unlinked = Die Single-Sign-on-Verknüpfung von { $username } wurde entfernt; seine Single-Sign-on-Sitzungen wurden beendet.
users-sso-reset = Ein neues Passwort entfernt auch die Single-Sign-on-Verknüpfung des Kontos (im Audit-Protokoll festgehalten). Die Person kann sie mit dem neuen Passwort erneut anlegen.

## Fehlercodes (Single-Sign-on-Routen von lp-server)

error-sso-not-configured = Single Sign-on ist auf diesem Server nicht eingerichtet.
error-sso-unavailable = Der Identitätsanbieter war nicht erreichbar oder hat mit einem Fehler geantwortet. Versuchen Sie es später erneut oder wenden Sie sich an Ihren Administrator.
error-sso-state = Die Anmeldung konnte diesem Browser nicht zugeordnet werden oder hat zu lange gedauert. Beginnen Sie erneut.
error-sso-token = Der Identitätsanbieter hat die Anmeldung nicht abgeschlossen. Beginnen Sie erneut oder wenden Sie sich an Ihren Administrator.
error-sso-id-token = Die Antwort des Identitätsanbieters hat die Prüfungen nicht bestanden und wurde abgelehnt. Ihr Administrator findet den Grund im Audit-Log.
error-sso-reauth-stale = Der Identitätsanbieter hat Sie nicht erneut zur Anmeldung aufgefordert. Möglicherweise muss Ihr Administrator die Einstellungen des Anbieters ändern.
error-sso-denied = Die Anmeldung wurde beim Identitätsanbieter abgebrochen oder abgelehnt.
error-sso-pending = Ihre Anmeldung wurde vermerkt. Ein Administrator muss Ihr Konto anlegen oder freigeben, bevor Sie LogicProof nutzen können.
error-sso-refused = Dieses Konto kann sich nicht anmelden. Wenden Sie sich an Ihren Administrator.
error-sso-link-taken = Diese Identität ist bereits mit einem anderen Konto verknüpft.
error-sso-already-linked = Single Sign-on ist bereits mit diesem Konto verknüpft.
error-sso-reauth-other-user = Sie haben sich beim Identitätsanbieter als eine andere Person angemeldet. Melden Sie sich dort als Sie selbst an.
error-sso-reauth-not-sso = Diese Sitzung wurde mit einem Passwort angemeldet; bestätigen Sie die Freigabe mit Ihrem Passwort.
error-sso-request-not-found = Diese Anmeldeanfrage gibt es nicht mehr.
error-sso-not-linked = Dieses Konto hat keine Single-Sign-on-Verknüpfung.
error-sso-link-proof = Zum Verknüpfen ist zuerst Ihr Passwort nötig; die Bestätigung gilt 5 Minuten. Öffnen Sie „Konto“, wählen Sie erneut „verknüpfen“ und geben Sie Ihr Passwort ein.
error-sso-link-needs-password = Zum Verknüpfen ist das Passwort des Kontos als Nachweis nötig, und dieses Konto hat keines. Wenden Sie sich an Ihren Administrator.
error-sso-unlink-last-credential = Diese Verknüpfung ist die einzige Möglichkeit, sich mit diesem Konto anzumelden; sie bleibt daher bestehen. Bitten Sie Ihren Administrator, zuerst ein Passwort zu setzen.
error-sso-rate-limited = Zu viele Single-Sign-on-Anfragen. Warten Sie eine Minute und versuchen Sie es erneut.
error-reauth-sso-missing = Melden Sie sich vor der Freigabe erneut beim Identitätsanbieter an.
error-reauth-sso-failed = Die Bestätigung beim Identitätsanbieter fehlt, ist älter als 5 Minuten oder wurde schon verwendet. Melden Sie sich dort erneut an.
