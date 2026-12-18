# LogicProof Änderungs-Auswirkungsbericht — Deutsch (lp-report, ADR-0035). Schlüssel müssen in
# jeder Sprache vorhanden sein (NFR-070). Aufbau: PRD §8.3 Abschnitte A–H. Wortwahl:
# POLICIES_DRAFT §6 (markiert, schlägt vor, Nachweis). Zitierter Regelwerks- und Herstellertext
# wird hier nicht übersetzt: er steht wörtlich mit Quelle im Code (lp-report `regulation.rs`).

report-title = Änderungs-Auswirkungsbericht
report-subtitle = LogicProof-Analyse einer Änderung am SPS-Programm
report-toc = Inhalt
report-notice-heading = Entscheidungsunterstützung
report-notice = LogicProof ist ein Werkzeug zur Entscheidungsunterstützung. Es markiert Änderungen, schlägt vor, welche Sicherheitsfunktionen betroffen sein können und welche Tests zu wiederholen sind, und hält die Nachweise für diese Vorschläge fest. Entscheiden müssen qualifizierte Personen. Dieser Bericht ersetzt nicht den Herstellervergleich, den Sicherheitsausdruck und die Funktionstests.
report-yes = ja
report-no = nein
report-none = Keine.
report-not-recorded = nicht erfasst
report-quoted-en = Zitiert in der englischen Fassung der Quelle; die Quelle steht unter dem Zitat.

## Abschnittsüberschriften (PRD §8.3)

report-sec-a = A. Identifikation
report-sec-b = B. Änderungen
report-sec-c = C. Auswirkungsanalyse
report-sec-d = D. Umfang der Revalidierung
report-sec-e = E. Einstufung
report-sec-f = F. Abdeckung und Grenzen
report-sec-g = G. Entscheidung und Freigaben
report-sec-rules = Regelprüfungen
report-sec-dispositions = Bewertungen der Befunde
report-sec-h = H. Haftungsausschluss
report-sec-reg = Anhang 1: Wo dieser Bericht als Nachweis dienen kann
report-sec-repro = Anhang 2: Reproduzierbarkeit

## A. Identifikation

report-a-intro = Die analysierten Versionen sind durch Hashwerte identifiziert, die LogicProof berechnet. Herstellersignaturen (F-Signaturen, Gesamtsignaturen) sind nicht in den Exportdateien enthalten (Grenze L7): bestätigen Sie sie anhand des Sicherheitsausdrucks.
report-field-analysis-version = Analyseversion
report-field-mode = Analysemodus
report-field-limits = Graph-Größeneinstellungen (nicht die Standardwerte)
report-field-old-sem = Alte Version (Projekt-Hash)
report-field-new-sem = Neue Version (Projekt-Hash)
report-field-register-hash = Register der Sicherheitsfunktionen (Hash)
report-field-impact-hash = Auswirkungsbericht (Analyse-Hash)
report-field-impact-sha256 = Auswirkungsbericht (SHA-256 der kanonischen Datei)
report-field-diff-hash = Änderungsliste (Hash)
report-field-revalidation-hash = Umfang der Revalidierung (Hash)
report-field-vendor-compare-hash = Abgleich (Hash)
report-field-input-sha256 = Eingabedatei des Berichts (SHA-256)
report-field-tool-version = LogicProof-Version der Analyse
report-field-catalogue = Befehlskatalog
report-field-ruleset = Regelsatz
report-ruleset-none = keiner (Regelprüfungen sind nicht Teil dieser Analyse)
report-field-old-snapshot = Alte Version (Momentaufnahme der Eingabedateien)
report-field-new-snapshot = Neue Version (Momentaufnahme der Eingabedateien)
report-field-files = { $count ->
    [one] 1 Datei
   *[other] { $count } Dateien
 }
report-field-blocking = Blockierende Probleme beim Einlesen
report-field-hints-sha256 = Hinweisdatei (SHA-256)
report-field-register-sha256 = Registerdatei (SHA-256)
report-a-versions-from-record = Versionen und Momentaufnahmen stammen aus dem signierten Änderungsnachweis.
report-a-versions-no-record = Dieser Bericht enthält keinen Änderungsnachweis; Werkzeug- und Katalogversion des Analyselaufs sind daher hier nicht angegeben. Die Analyseversion oben ist Teil des analysierten Ergebnisses.

## B. Änderungen

report-b-step-source = Siemens Abnahme von Änderungen (§11.10), Schritt 1, sinngemäß (der genaue Wortlaut ist UNVERIFIED):
report-b-step = Die Änderungen am Sicherheitsprogramm ermitteln.
report-b-authority = Maßgeblich dafür, was geändert wurde, ist der Herstellervergleich. Die LogicProof-Änderungsliste unten wird mit ihm abgeglichen, wenn eine abgetippte Liste des Herstellervergleichs vorlag (Abgleich).
report-b-summary = { $changes } Änderungen (davon { $informational } informativ) in { $units } Bausteinen; { $unchanged } Bausteine unverändert.
report-change-heading = Änderung { $n }: { $element }
report-field-change-id = Änderungs-ID
report-field-categories = Kategorien
report-field-source = Quellstelle
report-field-semantic = Boolesche Funktion
report-semantic-yes = geändert
report-semantic-no = unverändert (nur Anordnung oder Text)
report-semantic-unknown = nicht eingestuft
report-field-edits = Bearbeitungen
report-diff-legend = Entfernter Text ist durchgestrichen und mit [- -] markiert; hinzugefügter Text ist unterstrichen und mit {"{"}+ +{"}"} markiert. Zeilen beginnen mit − (alt) oder + (neu).
report-diff-none = Für diese Änderung gibt es keinen Text zum Vergleichen.
report-col-old = Alt
report-col-new = Neu
report-recon-heading = Abgleich mit dem Herstellervergleich
report-recon-none = Es lag keine abgetippte Liste des Herstellervergleichs vor, daher wurde kein Abgleich durchgeführt. Vergleichen Sie die Änderungsliste von Hand mit dem Herstellervergleich.
report-recon-clean = Der Abgleich fand keine Unterschiede zwischen der Liste des Herstellervergleichs und der LogicProof-Änderungsliste.
report-recon-blocking = { $count } blockierende Befunde: klären Sie sie, bevor Sie sich auf diesen Bericht stützen.
report-col-kind = Art
report-col-subject = Gegenstand
report-col-text = Text
report-col-blocking = Blockierend
report-diagrams-heading = Geänderte Netzwerke
report-diagrams-none = Dieser Bericht enthält keine Netzwerkdiagramme. Diagramme brauchen die Projektexporte (logicproof report --old … --new …).
report-diagrams-text-only = Keines der geänderten Netzwerke ist ein KOP- oder FUP-Netzwerk, daher gibt es kein Diagramm. Änderungen in Textnetzwerken (etwa SCL) stehen oben als Zeilenvergleich in der Liste der Änderungen.
report-diagrams-text-also = Änderungen in Textnetzwerken (etwa SCL) werden nicht gezeichnet: sie stehen oben als Zeilenvergleich in der Liste der Änderungen.
report-diagram-table = Textalternative: Elemente des Diagramms
report-col-side = Seite
report-col-element = Element
report-col-detail = Einzelheit
report-col-mark = Markierung

## C. Auswirkungsanalyse

report-c-step-source = Siemens Abnahme von Änderungen (§11.10), Schritt 2:
report-c-summary = { $affected } betroffen, { $unknown } unbekannt, { $notaffected } nicht betroffen.
report-c-lang-note = Begründungen und Nachweispfade erzeugt die Analyse auf Englisch, damit sie in jeder Berichtssprache gleich sind.
report-c-unknown-note = Unbekannt bedeutet, dass die Analyse nicht entscheiden konnte. Es bedeutet nie „nicht betroffen“.
report-col-function = Sicherheitsfunktion
report-col-verdict = Ergebnis
report-col-rule = Regel
report-col-reason = Begründung
report-col-path = Nachweispfad
report-verdict-affected = Betroffen
report-verdict-unknown = Unbekannt
report-verdict-not-affected = Nicht betroffen
report-path = { $side }, { $hops ->
    [one] 1 Schritt
   *[other] { $hops } Schritte
 }
report-path-none = kein Pfad
report-field-qualifiers = Zusätze
report-field-changes = Änderungen
report-unchanged-affected-heading = Unveränderte Bausteine auf einem Nachweispfad
report-col-unit = Baustein
report-col-functions = Sicherheitsfunktionen

## D. Umfang der Revalidierung

report-d-step-source = Siemens Abnahme von Änderungen (§11.10), Schritt 3:
report-d-none = Dieses Ergebnis enthält keinen Umfang der Revalidierung (Analyse mit --revalidation ausführen).
report-d-note = LogicProof schlägt diesen Umfang vor. Den endgültigen Testumfang legen Menschen fest; sie führen die Tests außerhalb von LogicProof durch und dokumentieren die Ergebnisse. Der Verdrahtungstest ist nicht Teil dieses Vorschlags.
report-d-summary = { $suggested } Tests vorgeschlagen, { $notsuggested } nicht vorgeschlagen; { $items } weitere Punkte, { $flags } Markierungen.
report-col-test = Test
report-col-title = Titel
report-col-suggested = Vorgeschlagen
report-d-items = Weitere zu prüfende Punkte
report-d-flags = Markierungen

## E. Einstufung

report-e-text = LogicProof erfasst die Einstufung der Änderung in dieser Version nicht. Halten Sie Änderungsgrund, Auftraggeber und die Antworten auf die festen Fragen (Aktualisierung der Risikobeurteilung, wesentliche Veränderung, Aktualisierung der Betriebsanleitung) in Ihrem Änderungsprozess fest.

## F. Abdeckung und Grenzen

report-f-unresolved = { $count } Aufrufe von unbekanntem Code begrenzen die Ergebnisse.
report-f-calls = Aufrufe von unbekanntem Code
report-f-not-analysed = Nicht analysiert
report-f-unmapped = Änderungen ohne Zuordnung in der Analyse
report-f-reached-no-output = Änderungen, die keinen Ausgang einer Sicherheitsfunktion erreichen
report-f-not-called = Änderungen in Code, der nicht aufgerufen wird
report-f-limitations = Bekannte Grenzen dieser Version (PRD §9.2)
report-lim-L1 = Know-how-geschützte Bausteine sind undurchsichtig; Funktionen dahinter können unbekannt sein.
report-lim-L2 = Zyklusmodell: Eingänge zu Zyklusbeginn gelesen, Ausgänge zu Zyklusende geschrieben; direkter Peripheriezugriff wird erweitert behandelt.
report-lim-L3 = Taskmodell: Unterbrechung zwischen allen Tasks wird als möglich angenommen (Überschätzung).
report-lim-L4 = Keine Zeitanalyse; Änderungen von Zeitvorgaben werden als Zeitänderung markiert.
report-lim-L5 = Indirekte Adressierung gilt als „kann schreiben“ auf einen ganzen Bereich (Erweiterung).
report-lim-L6 = Nicht unterstützte oder unbekannte Befehle werden erweitert behandelt und als Abdeckungslücke aufgeführt.
report-lim-L7 = F-Signaturen stehen nicht in den Exportdateien; die Identität stützt sich auf die Bestätigung durch Menschen anhand des Sicherheitsausdrucks.
report-lim-L8 = Hardwarekonfiguration und F-Peripherieparameter sind nur sichtbar, wenn sie in den Exporten stehen; maßgeblich bleibt der Herstellervergleich.
report-lim-L9 = HMI- und OPC-UA-Projekte werden nicht eingelesen; externe Schreibpfade sind nur bekannt, wo sie exportiert oder aufgelistet sind.
report-lim-L10 = Keine Analyse über CPU-Grenzen; Variablen der Sicherheitskommunikation gelten als E/A-Grenze.
report-lim-L11 = Antriebsintegrierte Sicherheitsfunktionen sind nicht Teil des Umfangs.
report-lim-L12 = Das Verhalten bei Kalt- oder Warmstart wird nicht analysiert; Änderungen von Anfangswerten oder Remanenz werden markiert.
report-lim-L13 = Der semantische Vergleich umfasst nur boolesche Logik; Arithmetik- und Zeitänderungen erscheinen als geändert (nicht eingestuft).
report-lim-L14 = Angaben zu Rockwell sind teilweise unbestätigt; geringere Zuverlässigkeit bei Rockwell-Projekten.
report-lim-L15 = Die Ergebnisse hängen von der Zuordnung der Sicherheitsfunktionen ab, die der Kunde bestätigt.
report-lim-L16 = Kein Ersatz für Herstellervergleich, Sicherheitsausdruck, Funktionstest oder Verdrahtungstest.

## G. Entscheidung und Freigaben

report-g-none = Dieser Bericht enthält keine Entscheidung und keine Freigabe.
report-g-record = Signierter Änderungsnachweis
report-g-sig-verified = Signatur mit dem vertrauenswürdigen Schlüssel { $key } geprüft: gültig.
report-g-sig-not-checked = Signatur nicht geprüft (kein öffentlicher Schlüssel angegeben). Prüfen mit: logicproof verify.
report-g-record-consistent = Der Änderungsnachweis bindet genau den Auswirkungsbericht, der in diesem Bericht gezeigt wird (SHA-256 und Analyse-Hash stimmen überein).
report-g-reviewer-note = Die Kommandozeile authentifiziert die im Änderungsnachweis genannte prüfende Person nicht; eine Freigabeerklärung hält eine vom Server authentifizierte freigebende Person fest.
report-field-reviewer = Prüfende Person
report-field-decision = Entscheidung
report-field-reason = Begründung
report-field-at = Zeitpunkt
report-field-role = Rolle
report-field-policy = Vier-Augen-Regel
report-field-reauth = Erneute Anmeldung
report-field-audit-anchor = Position im Prüfprotokoll
report-field-record-hash = Nachweis-Hash
report-field-file-sha256 = Datei (SHA-256)
report-field-key = Signaturschlüssel
report-decision-approved = freigegeben
report-decision-rejected = abgelehnt
report-decision-needs-analysis = weitere Analyse nötig
report-g-approval = Freigabe { $n }
report-g-workflow = Prüfung auf dem LogicProof-Server
report-field-title = Titel
report-field-status = Status
report-field-author = Ersteller
report-field-created = Erstellt
report-col-at = Zeitpunkt
report-col-actor = Person
report-col-action = Aktion
report-col-role = Rolle
report-col-status = Status

## Optionale Abschnitte (FR-041 Regelprüfungen, Bewertungen je Befund)

report-col-result = Ergebnis
report-col-finding = Befund
report-col-disposition = Bewertung
report-col-by = Von
report-col-findings = Befunde
report-col-not-checked = Nicht geprüft
report-col-source = Quelle
report-col-justification = Begründung
report-rules-intro = Die Regelprüfungen weisen auf Code-Muster auf Sicherheitspfaden hin, die eine Person ansehen muss (FR-041). Jeder Regelbefund braucht vor der Freigabe eine Bewertung. Eine Regel, die nicht oder nur teilweise geprüft wurde, kann dort etwas übersehen haben: dass kein Befund steht, ist kein Nachweis, dass das Muster fehlt.
report-rules-set = Regelsatz
report-rules-not-full = { $count ->
    [one] Eine Regel wurde nicht vollständig geprüft: siehe ihren Status und die Begründung unten.
   *[other] { $count } Regeln wurden nicht vollständig geprüft: siehe ihren Status und die Begründung unten.
 }
report-rules-findings = { $count ->
    [one] 1 Regelbefund
   *[other] { $count } Regelbefunde
 }, davon { $blocking } blockierend (sie brauchen vor der Freigabe eine Bewertung).
report-rules-no-findings = Die geprüften Regeln haben auf nichts hingewiesen.
report-rule-finding-heading = Regelbefund { $n }: { $rule }, { $title }
report-field-rule-finding-id = Id des Regelbefunds
report-field-finding-id = Befund-Id (für Bewertungen)
report-field-severity = Schweregrad
report-field-function = Sicherheitsfunktion
report-field-location = Stelle
report-field-block = Baustein
report-field-message = Befund
report-field-evidence-path = Nachweispfad
report-field-disposition = Bewertung
report-disp-intro = Die folgenden Bewertungen sind durch die signierte Freigabe-Erklärung gebunden (approval/3). LogicProof weist hin; Bewertung und Begründung sind die Entscheidung der prüfenden Person.
report-disp-confirmed = Änderung bestätigt
report-disp-not-relevant = Nicht relevant
report-disp-product-defect = Produktfehler (LogicProof liegt hier falsch)
report-disp-accepted-deviation = Akzeptierte Abweichung
report-disp-none = In diesem Bericht bindet keine Freigabe eine Bewertung.
report-source-reconciliation = Abgleich
report-source-verdict = Bewertung einer Sicherheitsfunktion
report-source-rule = Regelprüfung

## H. Haftungsausschluss (PRD §8.3 H)

report-h-text = Dieser Bericht unterstützt das Abnahmeverfahren des SPS-Herstellers. Er ersetzt weder den Herstellervergleich noch den Sicherheitsausdruck oder die Funktionstests und ist weder eine Abnahme noch eine Zertifizierung.

## Anhänge

report-reg-intro = LogicProof erfüllt keine Anforderung allein. Die Spalte „Weiterhin nötig“ nennt, was Maschine oder Hersteller noch tun müssen. Die Zitate stammen aus der englischen amtlichen Fassung.
report-col-anchor = Quelle
report-col-quote = Zitat
report-col-role-lp = Beitrag dieses Berichts
report-col-still = Weiterhin nötig
report-reg-mr-5-role = Hält technische Nachweise einer Veränderung des Sicherheitsprogramms fest: Änderungsliste, Hashwerte, Entscheidung.
report-reg-mr-5-still = Die Maschine muss Nachweise für Eingriffe selbst sammeln, geschützt gegen Verfälschung.
report-reg-mr-3-role = Hält Hashwerte fest, die die analysierten Versionen identifizieren.
report-reg-mr-3-still = Identifikation der Software am Produkt selbst.
report-reg-rec-26-role = Schlägt vor, welche Sicherheitsfunktionen betroffen sind und welche nicht, mit Nachweispfaden.
report-reg-rec-26-still = Die verantwortliche Person entscheidet, welche Teile erneut geprüft werden.
report-reg-a4-g-role = Kann zu den Berichten über durchgeführte Prüfungen abgelegt werden.
report-reg-a4-g-still = Berichte über die tatsächlich durchgeführten Tests.
report-reg-sie-role = Abschnitte C und D liefern den Vorschlag für die Schritte 2 und 3.
report-reg-sie-still = Validierung und Abnahme durch die verantwortliche Person, unterschrieben im Herstellerverfahren.
report-repro-text = Dieselbe LogicProof-Version liefert für dieselben Eingaben dieselben Analyse-Hashwerte. Die Berichtssprache ändert keinen Hashwert: das Berichts-JSON ist in jeder Sprache gleich.
report-field-report-sha256 = Berichts-JSON (sprachunabhängig, SHA-256)
report-field-generator = Bericht erzeugt von
report-field-template = Berichtsvorlage
report-field-render = Diagramm-Darstellung
report-field-language = Berichtssprache
report-footer = LogicProof { $version } · Vorlage { $template } · Sprache { $lang } · Berichts-JSON SHA-256 { $hash }
