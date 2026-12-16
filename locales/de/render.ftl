# LogicProof gerenderte Netzwerke und Vergleiche — Deutsch (lp-render, ADR-0035). Gemeinsam
# für Berichte (lp-i18n) und Web-App (Vergleichsseite). Jeder Schlüssel muss in jeder Sprache
# vorhanden sein (NFR-070). Wortwahl: POLICIES_DRAFT §6 (markiert, schlägt vor, Nachweis).

## Elementarten und Markierungen

render-kind-contact-no = Kontakt (Schließer)
render-kind-contact-nc = Kontakt (Öffner)
render-kind-coil = Spule
render-kind-box = Box-Anweisung
render-kind-call = Bausteinaufruf
render-kind-label = Sprungmarke
render-kind-line = Zeile
render-mark-changed = geändert
render-mark-added = hinzugefügt
render-mark-removed = entfernt
render-mark-unchanged = unverändert
render-detail-instance = Instanz { $name }
render-detail-rail = Stromschiene
render-detail-negated = negiert

## Ansichten

render-network-title = { $unit }, Netzwerk { $net } ({ $language })
render-network-desc = Elemente in der Darstellung: { $elements }.
render-diff-title = { $unit }, Netzwerk { $net }: alte und neue Version nebeneinander
render-diff-desc = Markierte Elemente: { $changed } geändert, { $added } hinzugefügt, { $removed } entfernt. Jede Markierung ist eine Form mit Textbezeichnung (geändert: gestrichelter Rahmen und Raute; hinzugefügt: durchgezogener Rahmen und Pluszeichen; entfernt: gepunkteter Rahmen und Kreuz).
render-diff-noview = Dieses Netzwerk wird nicht als Grafik dargestellt (Inhalt: { $kind }).
render-diff-absent = In dieser Version nicht vorhanden.
render-diff-no-visual = Die gezeichneten Elemente zeigen keinen Unterschied. Die Analyse listet trotzdem eine Änderung in diesem Netzwerk (zum Beispiel ein Attribut oder eine Auswertungsreihenfolge); siehe Liste der Änderungen.
render-side-old = Alte Version
render-side-new = Neue Version
render-text-title = Zeilenvergleich: { $name }
render-text-desc = Zeilen entfernt: { $removed }; hinzugefügt: { $added }; unverändert: { $same }. Entfernter Text ist durchgestrichen und mit einem Minuszeichen markiert, hinzugefügter Text ist unterstrichen und mit einem Pluszeichen markiert.
render-text-desc-single = Textzeilen: { $lines }.
render-text-coarse = Die Texte unterscheiden sich an zu vielen Stellen für einen zeilenweisen Vergleich; der abweichende Teil wird als ein entfernter und ein hinzugefügter Block gezeigt.
render-presentation-note = Die Markierungen vergleichen die gezeichneten Elemente beider Versionen. Maßgeblich ist die Liste der semantischen Änderungen der Analyse.

## Web: Seite mit gerenderten Änderungen

diff-page-heading = Gerenderte Änderungen
diff-page-intro = Jedes geänderte Netzwerk oder Element dieser Analyse, alte und neue Version nebeneinander. Geänderte Teile sind durch Form und Text markiert, nicht nur durch Farbe. Eine Tabelle unter jeder Darstellung enthält denselben Inhalt.
diff-page-select = Änderungen
diff-page-open = Gerenderte Änderungen anzeigen
diff-page-back = Zurück zur Analyse
diff-page-none = Diese Analyse listet kein geändertes Element, das dargestellt werden kann.
diff-page-table = Tabellenansicht
diff-page-col-side = Version
diff-page-col-element = Element oder Zeile
diff-page-col-kind = Art
diff-page-col-detail = Inhalt
diff-page-col-mark = Markierung
diff-page-side-both = beide
diff-page-server-note = Der Server zeigt die geänderten Elemente als Text. KOP/FUP-Grafiken benötigen die Eingangsdateien, die der Server nicht einliest (Prozessgrenze des Analyseprozesses, ADR-0029); erstellen Sie sie mit logicproof report und den Ordnern --old und --new.
diff-page-report = Bericht herunterladen
diff-page-report-html-en = HTML (Englisch)
diff-page-report-html-de = HTML (Deutsch)
diff-page-report-json = JSON
diff-page-report-sarif = SARIF
error-report-format = Unbekanntes Berichtsformat. Verwenden Sie html, json, sarif oder views.
error-report-lang = Unbekannte Berichtssprache. Verwenden Sie en oder de.
error-report-pdf-unavailable = PDF-Berichte sind in dieser Version nicht verfügbar (ADR-0035). Verwenden Sie den HTML-Bericht und drucken Sie ihn, oder den JSON-Bericht.
error-report-query = Unbekannter Abfrageparameter. Verwenden Sie format und lang.
error-report-failed = Der Bericht konnte nicht erstellt werden; die Details stehen im Server-Protokoll.
