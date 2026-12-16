# LogicProof Web-App — Deutsch: Bewertung von Befunden, Kommentare, Benachrichtigungen,
# Sandbox-Bericht (ADR-0034). Wird nach web.ftl geladen; Schlüssel wie in jeder Sprache (NFR-070).
# Formulierungsregeln: POLICIES_DRAFT §6.

## Befunde und Bewertungen (FR-040, FR-052, FR-054)

findings-heading = Befunde und Bewertungen
findings-intro = Jeder Befund unten braucht eine Bewertung, bevor die Analyse zur Prüfung gesendet oder freigegeben werden kann. LogicProof weist hin und schlägt vor; die Bewertung und ihre Begründung liegen bei Ihnen, und die Freigabe bindet sie.
findings-progress = { $done } von { $total } Befunden bewertet
findings-open = { $n ->
    [one] Ein blockierender Befund braucht noch eine Bewertung.
   *[other] { $n } blockierende Befunde brauchen noch eine Bewertung.
}
findings-all-done = Jeder blockierende Befund ist bewertet.
findings-none = Diese Analyse hat keine Befunde, die eine Bewertung brauchen.
findings-unreadable = Die Befunde dieser Analyse konnten nicht gelesen werden; sie kann daher nicht zur Prüfung gesendet werden. Details stehen im Server-Protokoll.
findings-show = Zu den Befunden
finding-source-reconciliation = Abweichung zum Herstellervergleich
finding-source-verdict = Bewertung einer Sicherheitsfunktion
finding-source-rule = Regelprüfung
finding-blocking = Blockierend
finding-says = LogicProof:
finding-id = Befund-ID
finding-candidates = { $n ->
    [one] { $n } mögliche Erklärung (vorgeschlagen, nie automatisch angewendet)
   *[other] { $n } mögliche Erklärungen (vorgeschlagen, nie automatisch angewendet)
}
finding-candidate-use = In die Begründung übernehmen
finding-candidate-use-label = In die Begründung übernehmen: mögliche Erklärung { $n } für { $subject }
disp-current = Bewertung
disp-none = Noch keine Bewertung.
disp-recorded = { $kind }, erfasst von { $name }
disp-recorded-role = { $kind }, erfasst von { $name } ({ $role })
disp-kind-confirmed = Änderung bestätigt
disp-kind-not-relevant = Nicht relevant
disp-kind-product-defect = Produktfehler
disp-help-confirmed = Der Befund trifft zu und die gezeigte Änderung ist beabsichtigt; Prüfung und Nachtests decken sie ab.
disp-help-not-relevant = Der Befund erfordert nichts. Geben Sie eine Begründung von mindestens einem Satz an.
disp-help-product-defect = LogicProof liegt hier falsch, zum Beispiel wurde eine Änderung aus dem Herstellervergleich übersehen. Das Audit-Protokoll hält einen Produktfehler-Eintrag fest, den eine Administratorin oder ein Administrator für den Hersteller exportieren kann.
disp-kind-rule-confirmed = Akzeptierte Abweichung
disp-help-rule-confirmed = Die Regel weist zu Recht hin und das Muster ist hier beabsichtigt. Geben Sie eine Begründung von mindestens einem Satz an: warum die Abweichung annehmbar ist und was sie abdeckt.
disp-help-rule-not-relevant = Der Hinweis trifft zu, erfordert hier aber nichts. Geben Sie eine Begründung von mindestens einem Satz an.
disp-help-rule-product-defect = Die Regel weist zu Unrecht hin: LogicProof liegt hier falsch. Sagen Sie, was falsch ist. Das Audit-Protokoll hält einen Produktfehler-Eintrag fest, den eine Administratorin oder ein Administrator für den Hersteller exportieren kann.
findings-j3-summary = Wie diese Auswahl zu den Prüfschritten passt
findings-j3-agree = „Zustimmen“ ist „Änderung bestätigt“; bei einem Regelbefund ist es „Akzeptierte Abweichung“, mit einer Begründung von mindestens einem Satz.
findings-j3-not-relevant = „Nicht relevant (Begründung)“ ist „Nicht relevant“, mit einer Begründung von mindestens einem Satz.
findings-j3-needs-analysis = „Weitere Analyse nötig“ ist keine Bewertung: Geben Sie die Analyse im Prüfbereich mit „Zur Nacharbeit zurückgeben“ zurück.
findings-j3-product-defect = „Produktfehler“ heißt, dass LogicProof hier falsch liegt. Nichts wird automatisch gesendet; eine Administratorin oder ein Administrator kann diese Einträge für den Hersteller aus dem Audit-Protokoll exportieren.
disp-legend = Bewertung für { $subject }
disp-justification = Begründung
disp-required = (Pflichtfeld)
disp-optional = (optional)
disp-justification-help = Ein ganzer Satz: mindestens { $min } Zeichen und drei Wörter, höchstens 4000 Zeichen ({ $n } eingegeben).
disp-save = Bewertung erfassen
disp-saved = Bewertung für { $subject } erfasst.
disp-approved-warning = Diese Analyse ist freigegeben. Eine geänderte Bewertung zieht die Freigabe zurück und gibt die Analyse zurück in die Prüfung; das Audit-Protokoll hält fest, was sich geändert hat.
disp-cannot = Sie können hier keine Bewertungen erfassen:
disp-choose = Wählen Sie eine Bewertung.

## Kommentare (FR-056)

cmt-heading = { $n ->
    [0] Kommentare
    [one] Kommentare ({ $n })
   *[other] Kommentare ({ $n })
}
cmt-none = Noch keine Kommentare.
cmt-label = Kommentar zu { $subject }
cmt-help = Nur Text, höchstens 2000 Zeichen. Erwähnen Sie ein Projektmitglied mit @Benutzername: Es erhält eine Benachrichtigung in LogicProof (es wird keine E-Mail gesendet).
cmt-add = Kommentar hinzufügen
cmt-added = Kommentar hinzugefügt.
cmt-mentions = Erwähnt: { $list }

## Benachrichtigungen (nur in der Anwendung)

ntf-button = Benachrichtigungen
ntf-button-unread = { $n ->
    [one] Benachrichtigungen, { $n } ungelesen
   *[other] Benachrichtigungen, { $n } ungelesen
}
ntf-heading = Benachrichtigungen
ntf-none = Keine Benachrichtigungen.
ntf-mention = { $name } hat Sie in einem Kommentar zu { $analysis } erwähnt
ntf-open = { $analysis } öffnen
ntf-mark-all = Alle als gelesen markieren
ntf-unread-item = Ungelesen
ntf-close = Benachrichtigungen schließen

## Sandbox-Bericht des Analyseprozesses (ADR-0033 Entscheidung 2)

sbx-label = Sandbox des Analyseprozesses
sbx-approval-label = Sandbox des Analyseprozesses bei der Freigabe
sbx-enforced = { $platform }, Modus { $mode }: alle Kernschichten als durchgesetzt gemeldet
sbx-degraded = { $platform }, Modus { $mode }: als eingeschränkt gemeldet ({ $gaps })
sbx-self-attested = Selbstauskunft des Analyseprozesses: Er meldet dies selbst; ein kompromittierter Analyseprozess könnte hier alles melden.
sbx-matches = Gleiche Schichten und Zustände wie die eigene Sandbox-Prüfung des Servers beim Start ({ $at }).
sbx-differs = Weicht von der eigenen Sandbox-Prüfung des Servers beim Start ab ({ $at }): Die Analyse lief mit einer anderen Sandbox, als der Server bot. Bitten Sie die Administration, das Server-Protokoll zu prüfen.
sbx-layers = Gemeldete Schichten
sbx-layer = { $name }: { $state }

## Freigabe: was sie bindet; zurückgezogene Freigaben (FR-054)

approval-statement = Freigabeerklärung
approval-statement-version = logicproof.approval/{ $v }
approval-dispositions = Gebundene Bewertungen
superseded-heading = Zurückgezogene Freigaben
superseded-item = Freigegeben von { $name } am { $at }.
superseded-why = Zurückgezogen am { $when } von { $by }, nachdem sich eine Bewertung geändert hat (Audit-Eintrag { $seq }).
superseded-why-rule-set = Zurückgezogen am { $when }, weil der Server jetzt einen anderen Sicherheitsregelsatz verwendet als diese Analyse (Audit-Eintrag { $seq }). Starten Sie eine neue Analyse, um die Änderung mit den aktuellen Regeln zu prüfen.
history-invalidated = Freigabe zurückgezogen

## API-Fehlercodes (ADR-0034)

error-disposition-missing = Einige blockierende Befunde sind noch nicht bewertet. Erfassen Sie für jeden eine Bewertung, bevor die Analyse zur Prüfung gesendet oder freigegeben wird.
error-disposition-kind = Diese Bewertung ist für diesen Befund nicht möglich. Eine Änderung, die der Herstellervergleich zeigt, LogicProof aber nicht erkennt, kann nicht bestätigt werden: Wählen Sie „Nicht relevant“ oder „Produktfehler“.
error-justification-missing = Geben Sie eine Begründung für diese Bewertung an.
error-justification-sentence = Die Begründung muss mindestens ein ganzer Satz sein (Mindestlänge laut Richtlinie, mindestens drei Wörter).
error-justification-invalid = Die Begründung ist zu lang (mehr als 4000 Zeichen) oder enthält Steuerzeichen.
error-comment-empty = Geben Sie einen Kommentar ein.
error-comment-invalid = Der Kommentar ist zu lang (mehr als 2000 Zeichen) oder enthält Steuerzeichen.
error-comment-limit = Diese Analyse hat die höchste Anzahl an Kommentaren erreicht.
error-finding-not-found = Der Befund existiert in dieser Analyse nicht. Laden Sie die Seite neu.
error-dispositions-changed = Die Bewertungen haben sich geändert, nachdem Sie die Seite geladen haben. Laden Sie die Seite neu und prüfen Sie sie, bevor Sie freigeben.
error-four-eyes-disposition = Vier-Augen-Prinzip: Sie haben in dieser Analyse die Bewertung eines blockierenden Befunds erfasst oder zuletzt geändert, daher muss eine andere Person freigeben.
error-rule-set-changed = Diese Analyse lief mit einem anderen Sicherheitsregelsatz als dem, den der Server jetzt verwendet, oder ohne. Sie kann nicht freigegeben werden: Starten Sie eine neue Analyse.
error-audit-action-unknown = Der Filter des Audit-Exports nennt eine Aktion, die das Audit-Protokoll nicht kennt.
error-audit-query-invalid = Die Anfrage für den Audit-Export ist ungültig. Verwenden Sie keinen Filter oder action=<Code>.
error-audit-broken = Das Audit-Protokoll lässt sich nicht prüfen und wird daher nicht exportiert. Führen Sie lp-server audit verify aus und lesen Sie das Betriebshandbuch.

## Sicherheitsregel-Prüfungen in der Prüfung (ADR-0038)

rules-heading = Sicherheitsregel-Prüfungen
rules-intro = Die Regelprüfungen weisen auf Code-Muster auf Sicherheitspfaden hin, die eine Person ansehen muss. Jeder Regelbefund steht unten bei den anderen Befunden und braucht eine Bewertung. Eine Regel, die nicht oder nur teilweise geprüft wurde, kann dort etwas übersehen haben: dass kein Befund steht, ist kein Nachweis, dass das Muster fehlt.
rules-not-run = Für diese Analyse liefen die Sicherheitsregel-Prüfungen nicht (sie entstand, bevor sie Teil jeder Analyse wurden). Sie kann auf diesem Server nicht freigegeben werden: Starten Sie eine neue Analyse.
rules-set-changed = Der Server verwendet jetzt einen anderen Sicherheitsregelsatz als diese Analyse. Die Analyse kann nicht freigegeben werden: Starten Sie eine neue Analyse, um die Änderung mit den aktuellen Regeln zu prüfen.
rules-not-full = { $n ->
    [one] Eine Regel wurde nicht vollständig geprüft: siehe ihren Status und die Begründung in der Tabelle.
   *[other] { $n } Regeln wurden nicht vollständig geprüft: siehe ihren Status und die Begründung in der Tabelle.
 }
rules-caption = Prüfstatus je Regel (Regelsatz { $id }, Version { $version })
rules-col-rule = Regel
rules-col-status = Status
rules-col-findings = Befunde
rules-col-reason = Begründung und was nicht geprüft wurde
rules-not-checked-list = Nicht geprüft:
rules-set-hash = Inhalts-Hash des Regelsatzes:
rule-finding-missing = Der Regelbericht dieser Analyse enthält diesen Befund nicht. Laden Sie die Seite neu; bleibt es so, lässt sich das Analyseergebnis nicht lesen.
rule-severity = Schweregrad
rule-function = Sicherheitsfunktion
rule-location = Stelle
rule-block = Baustein
rule-op = Netzwerk { $network }, Operation { $op }
rule-source = Quelle
rule-finding-id = Id des Regelbefunds
rule-path-label = Nachweispfad von { $location } zur Sicherheitsfunktion
review-policy-approver-dispositions = Nach dieser Richtlinie darf die freigebende Person die Bewertung keines blockierenden Befunds erfasst oder zuletzt geändert haben.
review-policy-approver-dispositions-allowed = Dieser Standort erlaubt die Freigabe auch durch eine Person, die Bewertungen blockierender Befunde erfasst oder geändert hat (Einstellung der Administration, in der signierten Freigabe angegeben).

## Audit-Export für den Hersteller (Q-34-4)

audit-export-heading = Export des Audit-Protokolls
audit-export-intro = Laden Sie das Audit-Protokoll als JSON Lines herunter (ein geprüfter Eintrag je Zeile). Produktfehler-Einträge sind die Stellen, an denen eine prüfende Person gesagt hat, dass LogicProof falsch liegt. Nichts wird automatisch gesendet: Prüfen Sie die Datei, bevor Sie sie an den Hersteller senden, denn sie enthält Bausteinnamen, Personen-Ids und Begründungen.
audit-export-product-defects = Produktfehler-Einträge herunterladen
audit-export-all = Ganzes Audit-Protokoll herunterladen
audit-export-note = Jeder Download wird selbst im Audit-Protokoll festgehalten.
