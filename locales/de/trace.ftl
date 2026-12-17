# Rückverfolgungsgraph einer Sicherheitsfunktion (FR-055, F-044; ADR-0039).
# Von der Web-App genutzt; Begriffe wie in web.ftl.

trace-link = Rückverfolgungsgraph
trace-link-label = Rückverfolgungsgraph von { $sf }
trace-title = Rückverfolgungsgraph { $sf }
trace-heading = Rückverfolgungsgraph: { $sf } { $name }
trace-back = Zurück zur Analyse
trace-intro = Links stehen Sensoren und andere Wertquellen, in der Mitte Programmbausteine, rechts Aktoren. Markierte Elemente und Verbindungen liegen auf einem Pfad von einer Änderung zu dieser Sicherheitsfunktion. LogicProof markiert diese Pfade als Nachweis für die Prüfung; die Entscheidung trifft eine fachkundige Person.
trace-loading = Rückverfolgungsgraph wird geladen…
trace-view = Ansicht
trace-view-graph = Graph
trace-view-table = Tabelle
trace-keys = Tasten: Tab springt in den Graphen, Pfeiltasten wechseln zwischen Elementen, Eingabe oder Leertaste zeigt die Details eines Elements, { $key } wechselt zwischen Graph und Tabelle.
trace-graph-label = Rückverfolgungsgraph von { $sf }: { $nodes ->
    [one] 1 Element
   *[other] { $nodes } Elemente
  } und { $edges ->
    [one] 1 Verbindung
   *[other] { $edges } Verbindungen
  }
trace-empty = Für diese Sicherheitsfunktion gibt es keinen Graphen: { $reason }
trace-column-input = Sensoren und Quellen
trace-column-logic = Programmbausteine
trace-column-output = Aktoren

trace-kind-sensor = Sensor oder Eingang
trace-kind-external-write = Externes Schreiben
trace-kind-start-values = Startwerte
trace-kind-clock = Uhr
trace-kind-undefined-values = Undefinierte Werte
trace-kind-f-block = F-Baustein
trace-kind-standard-block = Standardbaustein
trace-kind-opaque-block = Geschützter Baustein
trace-kind-unknown-code = Unbekannter Code
trace-kind-collapsed = Zusammengefasste Kette
trace-kind-actuator = Aktor oder Ausgang

trace-label-external-writes-unknown = Externes Schreiben (Beschreibbarkeit unbekannt)
trace-label-start-values = Startwerte bei Neustart
trace-label-clock = Uhr und Zeit
trace-label-undefined-values = Nie geschriebene Werte
trace-label-unknown-code = Nicht analysierter Code
trace-collapsed-label = { $n ->
    [one] 1 Element
   *[other] { $n } Elemente
  }

trace-impact-affected = Betroffen
trace-impact-unknown = Unbekannt
trace-impact-none = Nicht auf einem Änderungspfad
trace-basis-change-path = Eine Änderung erreicht über dieses Element die Ausgänge der Funktion auf einem nicht erweiterten Pfad.
trace-basis-widened-change-path = Nur ein erweiterter (überapproximierter) Pfad verbindet es mit einer Änderung; die Analyse kann es nicht ausschließen.
trace-basis-content-not-visible = Der Inhalt des Bausteins ist nicht sichtbar (Know-how-Schutz); die Analyse kann es nicht ausschließen.

trace-on-path = auf dem Änderungspfad, Schritt { $step }
trace-on-path-short = Schritt { $step }
trace-changed = geändert
trace-unchanged-affected = unverändert · betroffen
trace-declared = im Register der Sicherheitsfunktionen
trace-widened = erweitert
trace-version-old = alt
trace-version-new = neu
trace-versions = Versionen
trace-call = Aufruf
trace-call-long = ruft den Baustein auf
trace-via-more = und { $n } weitere

trace-path-heading = Änderungspfad
trace-path-intro = Der Nachweispfad der Analyse, Element für Element (Version { $version }):
trace-path-none = Die Analyse meldet für diese Funktion keinen Änderungspfad.
trace-path-step-lines = { $n ->
    [one] 1 Nachweiszeile
   *[other] { $n } Nachweiszeilen
  }
trace-path-step-added = ergänzt: vom letzten Element geschrieben
trace-unchanged-heading = Unveränderte Bausteine auf einem Änderungspfad
trace-unchanged-intro = Diese Bausteine wurden nicht bearbeitet, liegen aber auf einem Änderungspfad; auch sie können einen erneuten Test brauchen.

trace-legend = Legende
trace-legend-sensor = Abgerundet: Sensor oder anderer Eingang
trace-legend-block = Rechteck: Standardbaustein; doppelter Rahmen mit F: F-Baustein
trace-legend-opaque = Schraffiert mit Schloss: geschützter Baustein oder unbekannter Code
trace-legend-source = Gestrichelt: externes Schreiben, Startwerte, Uhr oder undefinierte Werte
trace-legend-collapsed = Gestapelt: mehrere nicht betroffene Bausteine in Folge, zusammengefasst
trace-legend-actuator = Spitz: Aktor oder Ausgang
trace-legend-affected = Dicke durchgezogene Linie und ▲: betroffen
trace-legend-unknown = Gestrichelte Linie und ?: unbekannt
trace-legend-none = Dünne Linie: nicht auf einem Änderungspfad
trace-legend-step = Zahl im Kreis: Schritt des Änderungspfads
trace-legend-changed = Gepunkteter Rahmen und ~: geändertes Element

trace-details = Details zum Element
trace-details-none = Wählen Sie ein Element, um seine Details zu sehen.
trace-details-kind = Art
trace-details-column = Spalte
trace-details-impact = Auswirkung
trace-details-changes = Änderungen
trace-details-members = Enthält
trace-details-detail = Angabe der Analyse
trace-details-in = Eingehende Verbindungen
trace-details-out = Ausgehende Verbindungen

trace-table-nodes = Elemente von { $sf }
trace-table-edges = Verbindungen von { $sf }
trace-col-step = Schritt
trace-col-element = Element
trace-col-kind = Art
trace-col-column = Spalte
trace-col-impact = Auswirkung
trace-col-notes = Hinweise
trace-col-from = Von
trace-col-to = Nach
trace-col-how = Wie
trace-col-via = Über

trace-truncated = Dieser Graph ist groß: Angezeigt werden { $shown } von { $total } Elementen und { $eshown } von { $etotal } Verbindungen.
trace-truncated-hidden = Nicht angezeigte Elemente: { $affected } betroffen, { $unknown } unbekannt, { $none } nicht auf einem Änderungspfad.
trace-truncated-hidden-edges = Nicht angezeigte Verbindungen: { $affected } betroffen, { $unknown } unbekannt, { $none } nicht auf einem Änderungspfad.
trace-truncated-kept = Immer angezeigt: jedes Element auf dem Änderungspfad oder auf einem Pfad durch einen unveränderten Baustein, jedes geänderte oder betroffene Element und jedes Signal aus dem Register, mit den Verbindungen des Änderungspfads. Unbekannte Elemente werden vor Elementen angezeigt, die nicht auf einem Änderungspfad liegen. Das Analyseergebnis enthält den ganzen Graphen („Analyseergebnis herunterladen (JSON)“ auf der Analyseseite).

trace-hash-graph = Graph-Hash
trace-hash-impact = gebunden an den Auswirkungsbericht
trace-notes = Hinweise der Analyse

error-trace-not-available = Diese Analyse hat keine Rückverfolgungsgraphen. Führen Sie die Analyse erneut aus, um sie zu berechnen.
error-trace-function-not-found = Diese Analyse hat keinen Rückverfolgungsgraphen für diese Sicherheitsfunktion.
