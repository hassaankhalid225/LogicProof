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
disp-help-product-defect = LogicProof liegt hier falsch, zum Beispiel wurde eine Änderung aus dem Herstellervergleich übersehen. Das Audit-Protokoll hält einen Produktfehler-Eintrag für den Hersteller fest.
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
