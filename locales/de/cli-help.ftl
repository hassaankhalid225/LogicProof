# LogicProof-Kommandozeile (`logicproof`): Hilfe- und Aufruftexte — Deutsch (ADR-0048).
# ENTWURF für die ausstehende Prüfung durch Muttersprachler (ADR-0048). Eine Nachricht je
# Befehl, angezeigt von `logicproof <Befehl> --help`. Schlüssel müssen in jeder Sprache in
# derselben Reihenfolge vorhanden sein (NFR-070; Tests in lp-i18n). Goldene Dateien des
# Texts: crates/lp-cli/tests/golden/help/. Befehlsnamen, Optionen, Dateiformate, Schema- und
# Regel-IDs werden nicht übersetzt. Wortwahl: markiert, schlägt vor, Nachweis; nie
# zertifiziert, garantiert, sicher oder konform (Wortwahltests in lp-i18n).
# Fluent-Syntax: die gemeinsame Einrückung einer Nachricht wird entfernt; eine Zeile, die mit
# [ * oder . beginnt, und jede geschweifte Klammer wird als Platzhalter geschrieben ({"["}).
# Ein Platzhalter am Zeilenanfang trägt die Einrückung seiner Zeile, die Fluent sonst entfernt.

cli-help =
    logicproof: markiert, welche Sicherheitsfunktionen eine Änderung am SPS-Code berühren kann,
    und erzeugt Nachweise für die Prüfung durch eine qualifizierte Person.

    AUFRUF:
        logicproof [--lang en|de] [--version | --help]
        logicproof [--lang en|de] <Befehl> [OPTIONEN] ...
        logicproof ir [OPTIONEN] <Datei>   eine ST/SCL-, SimaticML-, SIMATIC-SD- oder L5X-Datei
                                           in IR übersetzen (siehe `logicproof ir --help`)
        logicproof ir [OPTIONEN] <Ordner>  einen Ordner mit Exporten zu einem Projekt verknüpfen
        logicproof inventory [--json] <Ordner>
                                           jede Datei eines Ordners auflisten, hashen und
                                           einordnen
        logicproof safety boundary|suggest|check [OPTIONEN] <Ordner>
                                           Sicherheitsgrenze, Entwürfe für Sicherheitsfunktionen,
                                           Registerprüfung (siehe `logicproof safety --help`)
        logicproof slice [OPTIONEN] <Ordner>
                                           Slices von Kriterien, Zeugenpfade und die Spur von
                                           Standard- zu Sicherheitsdaten (siehe
                                           `logicproof slice --help`)
        logicproof diff [OPTIONEN] <alter-Ordner> <neuer-Ordner>
                                           semantische Änderungen zwischen zwei Versionen (siehe
                                           `logicproof diff --help`)
        logicproof impact [OPTIONEN] --register <Datei> <alter-Ordner> <neuer-Ordner>
                                           markiert, welche bestätigten Sicherheitsfunktionen die
                                           Änderungen berühren können, mit Nachweis (siehe
                                           `logicproof impact --help`)
        logicproof cache stats|verify|clear [--cache <Ordner>]
                                           der lokale Ergebnis-Cache von `diff` und `impact`
                                           (siehe `logicproof cache --help`)
        logicproof rules list|check [OPTIONEN] ...
                                           Sicherheitsregelprüfungen, die Muster zur Prüfung
                                           markieren (siehe `logicproof rules --help`)
        logicproof keygen --out <Präfix>   Ed25519-Schlüsselpaar zum Signieren von Nachweisen
        logicproof record [OPTIONEN] <alter-Ordner> <neuer-Ordner>
                                           führt die Auswirkungsanalyse aus und schreibt einen
                                           signierten Änderungsnachweis mit der Entscheidung
                                           des Prüfers (siehe `logicproof record --help`)
        logicproof verify [OPTIONEN] --pubkey <Datei> <Nachweis>
                                           prüft einen Änderungsnachweis offline (siehe
                                           `logicproof verify --help`)
        logicproof report [OPTIONEN] --out <Datei> <Ergebnis>
                                           Änderungs-Auswirkungsbericht als HTML, JSON oder
                                           SARIF, EN oder DE (siehe `logicproof report --help`)
        logicproof render [OPTIONEN] <Ordner> | <alter-Ordner> <neuer-Ordner>
                                           SVG eines KOP/FUP-Netzwerks oder seiner alten und
                                           neuen Version nebeneinander (siehe
                                           `logicproof render --help`)
        logicproof audit init|append|verify|checkpoint ...
                                           hashverkettetes Audit-Protokoll (siehe
                                           `logicproof audit --help`)
        logicproof pack --release <Spez> --key <Datei> --program <Ordner> --out <Pfad>
                                           Release-Nachweispaket mit signiertem Manifest (siehe
                                           `logicproof pack --help`)
        logicproof verify-pack --pubkey <Datei> <Paketordner | paket.tar>
                                           prüft ein Release-Nachweispaket offline (siehe
                                           `logicproof verify-pack --help`)
        logicproof verify-bundle --pubkey <Datei> <Bundle-Ordner>
                                           prüft ein Offline-Release-Bundle vor der Installation
                                           (siehe `logicproof verify-bundle --help`)
        logicproof sign-bundle [OPTIONEN] <Bundle-Ordner>
                                           Release-Schritt: signiert ein Bundle-Manifest (siehe
                                           `logicproof sign-bundle --help`)

    SPRACHE:
        --lang en|de    Sprache der Hilfe und der Meldungen; darf vor oder nach dem Befehl
                        stehen. Ohne die Option: LOGICPROOF_LANG (en oder de), sonst die Locale
                        (LC_ALL, dann LC_MESSAGES, dann LANG: de_* ist Deutsch), sonst Englisch.
                        Die Textausgabe der Analysen und die Prüflisten von verify, verify-pack,
                        verify-bundle und audit verify bleiben Englisch. JSON, SARIF, Nachweise,
                        Pakete, Hashes und Exit-Codes sind in jeder Sprache gleich. Berichts-
                        und Zeichnungsdateien folgen nur --lang (siehe `logicproof report --help`).

cli-help-ir =
    AUFRUF:
        logicproof ir [--dialect scl|st] [--body] [--dump | --hashes] [--pres] <Datei>
        logicproof ir [--res <datei.s7res>] [--dump | --hashes] [--pres] <datei.s7dcl>
        logicproof ir [--dump | --hashes] <datei.s7res>
        logicproof ir [--nearest] [--dump | --hashes] [--pres] <datei.xml>
        logicproof ir [--nearest] [--dump | --hashes] [--pres] <Ordner>

    Übersetzt eine ST/SCL-Quelldatei, einen SimaticML-Export (TIA Portal Openness XML) oder eine
    SIMATIC-SD-Datei (.s7dcl) in LogicProof-IR und gibt kanonisches JSON mit dem semantischen
    Hash (unit.sem) jeder Einheit aus. SimaticML wird an der Endung .xml oder am Wurzelelement
    (Document oder SW.*) erkannt. SD-KOP/FUP-Netzwerke im dokumentierten Umfang (Kontakte,
    Spulen, A/O/NOT, Verzweigungen, TON) werden wie SimaticML gefaltet; jedes andere
    SD-KOP/FUP-Netzwerk ist vorläufig: sein Graph wird erfasst, seine Wirkungen werden als eine
    undurchsichtige Operation markiert. Für eine .s7res-Datei werden ihre Texte ausgegeben.

    Bei einem Ordner wird jede Datei aufgelistet (symbolische Links werden nie verfolgt),
    gehasht und am Inhalt erkannt; alle SimaticML-, SD-, SCL- und ST-Dateien werden zu einem
    Projekt verknüpft (zusammengeführte globale Symbole, Aufrufgraph, Instanzbaum, Tasks,
    F-Ablaufgruppen), und das JSON enthält die Snapshot-ID über alle gelesenen Dateien,
    `project.sem` und jedes `unit.sem`. Jede .s7res-Datei liefert die Texte der
    gleichnamigen .s7dcl-Datei. ZIP-Archive und L5X-Dateien werden aufgelistet, nicht gelesen.

    OPTIONEN:
        --dialect scl|st   Quelldialekt (Standard: nach der Endung; .st = IEC ST, sonst SCL)
        --body             Die Datei ist eine reine Anweisungsliste (übersetzt als Rumpf der
                           Einheit BODY)
        --res <Datei>      Nur SD: Titel und Kommentare aus dieser .s7res-Datei übernehmen (nie
                           stillschweigend gelesen)
        --nearest          Nur SimaticML: eine nicht unterstützte Namensraumversion mit der
                           nächsten unterstützten lesen (vorläufig, erweitert), statt Einheiten
                           undurchsichtig zu machen
        --dump             Lesbare Auflistung statt JSON
        --hashes           Nur Zeilen `<unit.sem>  <SIK der Einheit>` (Ordner: zuerst Snapshot
                           und project.sem)
        --pres             Die Darstellungsform jeder Einheit in das JSON aufnehmen

    EXIT-CODES:
        0  ohne blockierende Diagnosen übersetzt
        1  übersetzt, aber Text wurde undurchsichtig gemacht oder nicht geparst, oder (Ordner)
           eine Datei wurde übersprungen oder ein Symbol ist doppelt definiert (blockierende
           Diagnosen)
        2  Aufruf- oder E/A-Fehler

cli-help-inventory =
    AUFRUF:
        logicproof inventory [--json] <Ordner>

    Listet jeden Eintrag eines Ordners auf, ohne symbolischen Links zu folgen: jede Datei mit
    ihrem Status (read, not-supported, unrecognised, skipped), dem erkannten Format und SHA-256
    sowie einem Grund für jede Datei, die nicht gelesen wird. Am Ende stehen die Anzahlen und die
    Snapshot-ID über alle gelesenen Dateien.

    OPTIONEN:
        --json   Kanonisches JSON statt Text

    EXIT-CODES:
        0  jeder Eintrag wurde aufgelistet, und keine Datei wurde aus einem blockierenden Grund
           übersprungen
        1  ein Eintrag ist blockierend (symbolischer Link, unzulässiger oder kollidierender Name,
           Grenze, Lesefehler)
        2  Aufruf- oder E/A-Fehler

cli-help-safety =
    AUFRUF:
        logicproof safety boundary [--hints <Datei>] [--json] <Ordner>
        logicproof safety suggest [--hints <Datei>] [--register <Datei>] <Ordner>
        logicproof safety check [--hints <Datei>] [--json] --register <Datei> <Ordner>

    boundary  Listet die Sicherheitsgrenze eines zu einem Projekt verknüpften Exportordners auf:
              F-Bausteine, F-DBs, F-Peripherie (bestätigt oder Kandidat), F-Ablaufgruppen
              (bestätigt oder abgeleitet), die vom Sicherheitsprogramm gelesenen Standarddaten
              (zum Vergleich mit der Übersichtsliste der Standardvariablen) und die vom
              Sicherheitscode geschriebenen Standarddaten, jeweils mit den Operationen, die den
              Nachweis liefern. Mit Variablenklassen Sicherheit/Standard (Rockwell
              GuardLogix-artige `Class`) listet es auch Alias-Variablen mit ihrer Basis auf und
              markiert Zugriffe über die Klassengrenze (Regeln CL-01..CL-09: z. B. Standardcode,
              der eine Sicherheitsvariable oder die :SI/:SO-Variable eines Sicherheitsmoduls
              schreibt; CL-03 ist eine Zusammenfassung je Projekt mit den Einheiten, die jede
              Stelle schreiben können, alle davon in --json). Dies sind Markierungen zur Prüfung;
              das Herstellerverhalten, auf das sie sich beziehen, ist UNVERIFIED, und sie ändern
              nie Slices oder Ergebnisse.
    suggest   Gibt ein Register (JSON) mit Entwürfen für Sicherheitsfunktionen aus, die feste
              Regeln vorschlagen, jeweils mit Regel-ID, Zuversicht und Begründung. Entwürfe
              werden nie analysiert, bis eine Person den Status auf confirmed setzt. Mit
              --register bleiben die vorhandenen Funktionen erhalten, und nur
              Sicherheitsausgänge, die keine Funktion nennt, erhalten Vorschläge.
    check     Prüft ein Register gegen das Projekt: unbekannte Verweise, Verweise auf eine
              Alias-Variable (CL-10: als Basis des Alias analysiert; blockierend, wenn der Alias
              nicht auflösbar ist), Sicherheitsausgänge in keiner bestätigten Funktion,
              Funktionen ohne Ausgänge oder Tests, nicht bestätigte F-Ablaufgruppen und die
              Markierungen zur Klassentrennung von boundary (CL-01..CL-09, mit Einheit, Strompfad
              oder Zeile, Klassen und Alias-Kette). Gibt den Register-Hash und die
              Slicing-Kriterien der bestätigten Funktionen aus.

    OPTIONEN:
        --hints <Datei>     Modellhinweise (OB-Arten, F-Ablaufgruppen, F-Peripheriekanäle); siehe
                            crates/lp-safety/REGISTER_FORMAT.md
        --register <Datei>  Register der Sicherheitsfunktionen (JSON)
        --json              Kanonisches JSON statt Text

    EXIT-CODES:
        0  fertig; nichts ist zu prüfen (check: keine Warnung und kein blockierender Befund)
        1  fertig, mit Befunden zur Prüfung (check: eine Warnung oder ein blockierender Befund;
           alle: blockierende Projektdiagnosen)
        2  Aufruf- oder E/A-Fehler oder eine ungültige Hinweis- oder Registerdatei

cli-help-slice =
    AUFRUF:
        logicproof slice [OPTIONEN] <Ordner>

    Baut den Zyklus-Abhängigkeitsgraphen eines zu einem Projekt verknüpften Exportordners und
    gibt für jedes Kriterium die Operationen und Wertquellen aus, von denen es abhängen kann
    (Ausgänge: Rückwärts-Slice; Eingänge: Vorwärts-Slice), wie genau jeder Teil ist, und kürzeste
    Zeugenpfade. Zuerst steht, ob dem Projekt Informationen fehlen (nicht aufgelöste Aufrufe,
    Schreibzugriffe mit variablem Index, undurchsichtiger Code); jeder Slice nennt dann den Teil
    davon, der den Slice erreicht. Slices werden ausgegeben, sobald sie berechnet sind. Das
    Ergebnis ist ein Nachweis für die Prüfung durch eine qualifizierte Person; es ist keine
    Freigabe.

    KRITERIEN (mindestens eine Quelle oder --feeders):
        --criterion <Ref>   Eine Stelle, z. B. '"Tag"' oder '"DB".member[3]' (mehrfach möglich)
        --kind <Art>        Art der Stellen von --criterion: safety-output (Standard),
                            safety-input, standard-tag-read-by-safety, safety-domain-output
        --register <Datei>  Kriterien der bestätigten Sicherheitsfunktionen eines Registers (JSON)
        --boundary          Kriterien der Sicherheitsgrenze ($boundary: K2 und K4)

    OPTIONEN:
        --mode <Modus>      ci, is oder ci+refine (Standard ci+refine)
        --hints <Datei>     Modellhinweise (OB-Arten, F-Ablaufgruppen, F-Peripheriekanäle)
        --feeders           Zusätzlich die Spur von Standard- zu Sicherheitsdaten ausgeben
        --witness           Zeugenpfade ausgeben
        --no-kills          Analyseoption analysis.kills = off (A-08)
        --max-graph-nodes <n>
                            Grenze der Graphgröße analysis.max_counted_nodes: Operations- und
                            Aufrufverknüpfungsknoten (Standard 5000000, von 1000 bis 100000000;
                            ADR-0060). Ein anderer Wert als der Standard wird in der Ausgabe
                            genannt
        --is-clone-budget <n>
                            Budget analysierter Bausteinkopien im is-Modus,
                            analysis.is_clone_budget (Standard 5000000, von 1000 bis 100000000)
        --json              Kanonisches JSON statt Text

    EXIT-CODES:
        0  fertig
        1  fertig, mit Befunden zur Prüfung: eine Kriteriumsstelle ohne Knoten, eine
           Verfeinerung, die auf ci zurückfiel, eine unvollständige Grenze (AN-02) oder
           blockierende Projektdiagnosen
        2  Aufruf- oder E/A-Fehler, ungültige Hinweise oder ungültiges Register, ein Graph über
           analysis.max_counted_nodes oder ein interner Graphfehler (vor dem Fehler geschriebene
           Ausgabe ist unvollständig)

cli-help-diff =
    AUFRUF:
        logicproof diff [OPTIONEN] <alter-Ordner> <neuer-Ordner>

    Verknüpft jeden Exportordner zu einem Projekt und listet die semantischen Änderungen
    dazwischen auf: Einheiten, Netzwerke und Operationen werden nach Identität, dann Signatur,
    dann Ähnlichkeit zugeordnet; Kommentare, Anordnung, neu nummerierte UIds und die Reihenfolge
    von Verbindungen sind keine Änderungen. Jede Änderung nennt ihre Kategorien (logic,
    parameter, timer-preset, wiring, io-address, interface, call-target, control-flow, order,
    attribute, hmi-access, added, removed, renamed, moved), die Markierungen restart-only und
    timing sowie die alten und neuen Quellverweise. Das Ergebnis ist ein Nachweis für die
    Prüfung durch eine qualifizierte Person.

    OPTIONEN:
        --hints <Datei>     Modellhinweise (OB-Arten, F-Ablaufgruppen, F-Peripheriekanäle), für
                            beide Versionen
        --json              Kanonisches JSON statt Text
        --cache <Ordner>    Ordner des Ergebnis-Cache (Standard: der Cache-Ordner des Benutzers;
                            siehe `logicproof cache --help`)
        --no-cache          Den Ergebnis-Cache weder lesen noch schreiben
        --cache-max-mib <n> Größengrenze des Ergebnis-Cache (Standard 1024)

    EXIT-CODES:
        0  fertig (mit oder ohne Änderungen)
        1  fertig, mit Befunden zur Prüfung: blockierende Projektdiagnosen in einer der
           Versionen
        2  Aufruf- oder E/A-Fehler, ungültige Hinweise oder ein interner Fehler

cli-help-impact =
    AUFRUF:
        logicproof impact [OPTIONEN] --register <Datei> <alter-Ordner> <neuer-Ordner>

    Vergleicht die beiden Ordner (siehe `logicproof diff --help`) und markiert für jede
    bestätigte Sicherheitsfunktion des Registers, ob die Änderungen sie berühren können:
    affected (betroffen), not affected (nicht betroffen) oder unknown (unbekannt). Unbekannt
    wird nie als nicht betroffen gemeldet. Jedes Ergebnis nennt die entscheidende Regel, die
    Änderungen auf dem Pfad und einen kürzesten Erklärungspfad; Zusätze sagen, wenn die Wirkung
    nur beim Neustart, nur zeitlich, kontextzusammengeführt oder grob ist. Der Bericht nennt
    auch unveränderte Einheiten auf einem Pfad von einer Änderung zu einer Funktion, F-Einheiten,
    die eine Änderung erreicht, aber kein zugeordneter Ausgang, Eingänge, die eine Funktion neu
    oder nicht mehr erreichen, und einmal die Aufrufe von unbekanntem Code, die Ergebnisse auf
    unbekannt begrenzen. Das Ergebnis schlägt vor, wo hinzusehen ist; eine qualifizierte Person
    entscheidet.

    Mit --revalidation schlägt LogicProof außerdem vor, welche Validierungstests des Registers zu
    wiederholen sind, mit Regel und Grund für jeden Test (auch für Tests, die es nicht
    vorschlägt), dazu Verdrahtungs-, Reaktionszeit- und Neustartprüfungen, und markiert
    Funktionen, die eine Revalidierung brauchen, aber keinen Test haben. Den endgültigen Umfang
    legt eine qualifizierte Person fest.

    Mit --vendor-compare gleicht LogicProof seine Änderungen mit einer Liste geänderter Bausteine
    ab, die eine Person aus dem Herstellervergleich abgetippt hat (Format
    logicproof.vendor-compare/1; eine LogicProof-Datei, kein Herstellerformat). Jeder Unterschied
    ist ein blockierender Befund, der eine Bewertung braucht. Ein know-how-geschützter Baustein im
    Vergleichsumfang, den die Liste nicht nennt, gilt für Regel V4 als unverändert, und der
    Bericht nennt diese Quelle. Diese Ausgabe ist nicht als Nachweis gebunden: um die Liste (ihr
    SHA-256, ihren Inhalts-Hash und wer sie abgetippt hat) in einen signierten Nachweis zu
    binden, verwenden Sie `logicproof record --vendor-compare <Datei> --vendor-compare-typed-by <ID>`.

    Mit --rules führt LogicProof außerdem die Sicherheitsregelprüfungen des Regelsatzes
    logicproof.safety-rules auf der neuen Version aus (siehe `logicproof rules list`): RC-01
    von HMI oder Kommunikation beschreibbare Stelle auf einem Sicherheitspfad (Beschreibbarkeit
    aus dem Export oder aus external_access in der Hinweisdatei), RC-02 Überbrückungs-,
    Muting- oder Override-Signal, das im Standardcode auf einem Sicherheitspfad geschrieben wird,
    RC-03 Sicherheitsdaten, die Standardcode schreibt, RC-04 geänderte Zeitvorgabe eines Timers
    auf einem Sicherheitspfad. Regeln markieren Muster zur Prüfung; sie ändern nie ein Ergebnis.
    Fehlt einer Regel eine Tatsache, die sie braucht, meldet sie "not checked" und den Grund.

    OPTIONEN:
        --register <Datei>        Register der Sicherheitsfunktionen (JSON); nur bestätigte
                                  Funktionen werden verwendet
        --hints <Datei>           Modellhinweise (OB-Arten, F-Ablaufgruppen,
                                  F-Peripheriekanäle), für beide Versionen
        --mode <Modus>            ci, is oder ci+refine (Standard ci+refine)
        --no-kills                Analyseoption analysis.kills = off (A-08)
        --max-graph-nodes <n>     Grenze der Graphgröße analysis.max_counted_nodes: Operations-
                                  und Aufrufverknüpfungsknoten (Standard 5000000, von 1000 bis
                                  100000000; ADR-0060). Ein anderer Wert als der Standard wird
                                  in der Ausgabe genannt
        --is-clone-budget <n>     Budget analysierter Bausteinkopien im is-Modus,
                                  analysis.is_clone_budget (Standard 5000000, von 1000 bis
                                  100000000)
        --revalidation            Zusätzlich den Revalidierungsumfang vorschlagen (Tests des
                                  Registers)
        --vendor-compare <Datei>  Zusätzlich mit einer abgetippten Liste aus dem
                                  Herstellervergleich abgleichen (JSON)
        --rules                   Zusätzlich die Sicherheitsregelprüfungen ausführen (Regelsatz
                                  logicproof.safety-rules)
        --json                    Kanonisches JSON statt Text
        --cache <Ordner>          Ordner des Ergebnis-Cache (Standard: der Cache-Ordner des
                                  Benutzers; siehe `logicproof cache --help`). Ein Ergebnis aus
                                  dem Cache ist dieselbe Ausgabe für dieselben Eingabedateien,
                                  Optionen und denselben LogicProof-Build
        --no-cache                Den Ergebnis-Cache weder lesen noch schreiben
        --cache-max-mib <n>       Größengrenze des Ergebnis-Cache (Standard 1024)

    EXIT-CODES:
        0  fertig: keine bestätigte Funktion ist betroffen (und, mit den Optionen oben, nichts
           ist vorgeschlagen oder markiert, der Abgleich hat keinen Befund, und jede Regel wurde
           ohne Befund geprüft)
        1  fertig, mit Befunden zur Prüfung: eine Funktion ist betroffen oder unbekannt, das
           Projekt ist unvollständig (Aufrufe von unbekanntem Code), eine Version hat
           blockierende Diagnosen, ein Test oder eine Prüfung wird vorgeschlagen oder eine
           Funktion markiert, der Abgleich hat einen Befund, oder eine Regel hat einen Befund
           oder wurde nicht vollständig geprüft
        2  Aufruf- oder E/A-Fehler, ungültige Hinweise, ungültiges Register oder ungültige Liste
           aus dem Herstellervergleich, ein Graph über analysis.max_counted_nodes oder ein
           interner Graphfehler

cli-help-cache =
    AUFRUF:
        logicproof cache stats  [--cache <Ordner>]
        logicproof cache verify [--cache <Ordner>] [--fix]
        logicproof cache clear  [--cache <Ordner>]

    `logicproof diff` und `logicproof impact` können ihre Ergebnisse in einem lokalen Cache
    halten, sodass ein Lauf auf denselben Eingabedateien mit denselben Optionen und demselben
    LogicProof-Build sofort antwortet. Der Cache ist aus, außer Sie geben `--cache <Ordner>` an
    oder setzen LOGICPROOF_CACHE (`on` für den Cache-Ordner des Benutzers oder einen absoluten
    Ordnerpfad).
    Eine Antwort aus dem Cache ist Byte für Byte die Antwort, die die Analyse berechnet; jede
    Änderung an einer Eingabedatei, am Register, an den Hinweisen, an einer Option oder am
    LogicProof-Build ist eine neue Analyse. Jeder Eintrag wird beim Lesen geprüft (SHA-256); ein
    beschädigter Eintrag wird ignoriert und neu berechnet. `record` und `verify` verwenden den
    Cache nie.

    Der Cache enthält Analyseergebnisse, die aus Ihren Projektdateien abgeleitet sind. Er bleibt
    auf diesem Rechner.

    stats   Anzahl und Größe der Ergebnisse im Cache
    verify  liest und prüft jeden Eintrag; --fix entfernt beschädigte Einträge
    clear   entfernt jedes Ergebnis aus dem Cache

    OPTIONEN (auch bei `diff` und `impact`):
        --cache <Ordner>      Cache-Ordner (`diff`/`impact`: schaltet den Cache ein; `cache ...`:
                              Standard ist der Ordner aus LOGICPROOF_CACHE, sonst der
                              Cache-Ordner des Benutzers, z. B. $XDG_CACHE_HOME/logicproof oder
                              ~/.cache/logicproof unter Linux, %LOCALAPPDATA%\LogicProof\cache
                              unter Windows)
        --no-cache            `diff`/`impact`: den Cache weder lesen noch schreiben
        --cache-max-mib <n>   `diff`/`impact`: Größengrenze nach einem Schreiben (Standard
                              1024 MiB)

    EXIT-CODES:
        0  fertig
        1  `verify` hat beschädigte Einträge gefunden
        2  Aufruffehler, oder der Cache-Ordner kann nicht gelesen werden

cli-help-rules =
    AUFRUF:
        logicproof rules list [--json]
        logicproof rules check [--hints <Datei>] [--json] --register <Datei> <Ordner>
        logicproof rules check [--hints <Datei>] [--json] --register <Datei> <alter-Ordner> <neuer-Ordner>

    list   Gibt den Regelsatz aus (ID, Version, Inhalts-Hash) und jede Regel mit Version,
           Schweregrad, ob ein Befund eine Bewertung braucht (blockierend) und was sie braucht.
           Die Spezifikation jeder Regel steht in crates/lp-rules/RULES.md.
    check  Führt die Regeln auf einem zu einem Projekt verknüpften Exportordner aus (der neuen
           Version). Mit zwei Ordnern werden sie auch verglichen, sodass RC-04 (geänderte
           Zeitvorgabe eines Timers auf einem Sicherheitspfad) geprüft werden kann; dies ist der
           Regelabschnitt von `logicproof impact --rules`. Jeder Befund nennt die Regel, ihre
           Version und ihren Schweregrad, die Sicherheitsfunktion, die Stelle, die Operation und
           den Quellverweis sowie einen Erklärungspfad. Fehlt einer Regel eine Tatsache, die sie
           braucht, meldet sie "not checked" und den Grund; sie rät nie. Die Beschreibbarkeit für
           RC-01 kommt aus dem Export oder aus external_access in der Hinweisdatei
           (crates/lp-safety/REGISTER_FORMAT.md).

    Regeln markieren Muster zur Prüfung durch eine qualifizierte Person; sie ändern nie ein
    Ergebnis.

    OPTIONEN:
        --register <Datei>  Register der Sicherheitsfunktionen (JSON); nur bestätigte Funktionen
                            werden verwendet
        --hints <Datei>     Modellhinweise, optional mit external_access (Beschreibbarkeit von
                            der HMI)
        --json              Kanonisches JSON statt Text
        --max-graph-nodes <n>
                            Grenze der Graphgröße analysis.max_counted_nodes: Operations- und
                            Aufrufverknüpfungsknoten (Standard 5000000, von 1000 bis 100000000;
                            ADR-0060). Ein anderer Wert als der Standard wird in der Ausgabe
                            genannt
        --is-clone-budget <n>
                            Budget analysierter Bausteinkopien im is-Modus,
                            analysis.is_clone_budget (Standard 5000000, von 1000 bis 100000000)

    EXIT-CODES:
        0  fertig (list); check: jede Regel wurde geprüft, und nichts wurde markiert
        1  check: eine Regel hat etwas markiert, eine Regel wurde nicht vollständig geprüft,
           oder eine Version hat blockierende Projektdiagnosen
        2  Aufruf- oder E/A-Fehler, eine ungültige Hinweis- oder Registerdatei, ein Graph über
           analysis.max_counted_nodes oder ein interner Fehler

cli-help-keygen =
    AUFRUF:
        logicproof keygen --out <Präfix>

    Erzeugt ein Ed25519-Schlüsselpaar zum Signieren von Nachweisen: <Präfix>.key (privater
    Schlüssel, PKCS#8 PEM, Dateimodus 0600 unter Unix) und <Präfix>.pub (öffentlicher Schlüssel,
    PEM). Vorhandene Dateien werden nie überschrieben. Gibt die Schlüssel-ID aus (SHA-256 des
    öffentlichen Schlüssels). Halten Sie den privaten Schlüssel geheim: committen, mailen oder
    kopieren Sie ihn nirgendwohin. Geben Sie den öffentlichen Schlüssel allen, die Nachweise
    prüfen.

    EXIT-CODES:
        0  Schlüsselpaar geschrieben
        2  Aufruf- oder E/A-Fehler (zum Beispiel existiert eine Datei bereits)

cli-help-record =
    AUFRUF:
        logicproof record [OPTIONEN] --register <Datei> --reviewer <ID> --decision <Entscheidung>
                          --reason <Text> --at <Zeit> --key <Datei> --out <Datei>
                          <alter-Ordner> <neuer-Ordner>

    Führt die Auswirkungsanalyse der beiden Ordner aus (wie `logicproof impact`) und schreibt
    einen signierten Änderungsnachweis: einen DSSE-Umschlag über eine in-toto-Aussage, die per
    SHA-256 jede Eingabedatei beider Versionen, die Register- und Hinweisdateien, die Werkzeug-
    und Analyseversionen, die Optionen, die Änderungsliste und den Auswirkungsbericht bindet,
    zusammen mit der Entscheidung des Prüfers. Der Nachweis dient der Prüfung; die Entscheidung
    gibt der Aufrufer an, und dieses Werkzeug authentifiziert sie nicht. Dieselben Eingaben,
    dieselbe Entscheidung und derselbe Schlüssel ergeben einen byte-identischen Nachweis.

    OPTIONEN:
        --register <Datei>   Register der Sicherheitsfunktionen (JSON); nur bestätigte
                             Funktionen werden verwendet
        --hints <Datei>      Modellhinweise, für beide Versionen
        --mode <Modus>       ci, is oder ci+refine (Standard ci+refine)
        --no-kills           Analyseoption analysis.kills = off
        --max-graph-nodes <n>
                             Grenze der Graphgröße analysis.max_counted_nodes: Operations- und
                             Aufrufverknüpfungsknoten (Standard 5000000, von 1000 bis 100000000;
                             ADR-0060). Ein anderer Wert als der Standard wird in der Ausgabe
                             genannt
        --is-clone-budget <n>
                             Budget analysierter Bausteinkopien im is-Modus,
                             analysis.is_clone_budget (Standard 5000000, von 1000 bis 100000000)
        --reviewer <ID>      Wer geprüft hat (eine pseudonyme Personen-ID wird empfohlen)
        --decision <E>       approved, rejected oder needs-analysis
        --reason <Text>      Warum (Pflicht, nicht leer)
        --at <Zeit>          Wann entschieden wurde, RFC 3339 (z. B. 2026-12-16T09:30:00Z)
        --key <Datei>        Privater Schlüssel aus `logicproof keygen`
        --out <Datei>        Zu schreibende Nachweisdatei (darf nicht existieren)
        --report-out <Datei> Zusätzlich den Auswirkungsbericht (kanonisches JSON) schreiben, den
                             der Nachweis bindet
        --vendor-compare <Datei>
                             Zusätzlich mit einer abgetippten Liste aus dem Herstellervergleich
                             abgleichen (wie `logicproof impact --vendor-compare`) und die Liste
                             in den Nachweis binden: ihr SHA-256, ihren Inhalts-Hash und wer sie
                             abgetippt hat (Bindungsschema 2)
        --vendor-compare-typed-by <ID>
                             Wer die Liste aus dem Herstellervergleich abgetippt hat (Pflicht mit
                             --vendor-compare; eine pseudonyme Personen-ID wird empfohlen;
                             angegeben, nicht authentifiziert)
        --rules              Zusätzlich die Sicherheitsregelprüfungen ausführen (wie
                             `logicproof impact --rules`) und den Regelsatz und die IDs seiner
                             Befunde in den Nachweis binden (Bindungsschema 3); Regelbefunde
                             markieren zur Prüfung und ändern kein Ergebnis

    Mit --max-graph-nodes oder --is-clone-budget abweichend vom Standard werden die Werte in den
    Nachweis (Bindungsschema 4) und in den Auswirkungsbericht gebunden; die Standardwerte ergeben
    denselben Nachweis wie ohne die Optionen.

    EXIT-CODES:
        0  Nachweis geschrieben
        2  Aufruf- oder E/A-Fehler, ungültige Eingaben oder ungültiger Schlüssel, ein Graph über
           analysis.max_counted_nodes oder ein interner Fehler

cli-help-verify =
    AUFRUF:
        logicproof verify [OPTIONEN] --pubkey <Datei> <Nachweis>

    Prüft einen Änderungsnachweis offline und listet jede Prüfung als ok, FAILED (mit dem Grund)
    oder skipped (mit dem Grund, warum sie nicht laufen konnte): die Form des Umschlags, die
    Ed25519-Signatur gegen den vertrauenswürdigen öffentlichen Schlüssel, den Nachweis-Hash und
    jeden Hash, der sich aus den angegebenen Dateien neu berechnen lässt. Mit --old, --new und
    --register (und --hints, wenn der Nachweis Hinweise verwendet hat) wiederholt es die Analyse
    mit den aufgezeichneten Optionen (und den Graph-Größeneinstellungen eines Nachweises mit
    Bindungsschema 4, ADR-0060) und vergleicht project.sem, den Hash der Änderungsliste und
    den Hash des Auswirkungsberichts (auch mit --vendor-compare, wenn der Nachweis eine Liste aus
    dem Herstellervergleich verwendet hat; mit den Sicherheitsregelprüfungen, wenn der Nachweis
    sie ausgeführt hat, was denselben Regelsatz braucht).
    Mit --approval prüft es außerdem eine Freigabeerklärung (approval/v3, /v2 oder /v1, von
    lp-server) gegen den Nachweis: Signatur, die genannte Nachweisdatei, den Nachweis-Hash und
    die Entscheidung; bei approval/v3 mit wiederholter Analyse auch, dass jeder Befund der
    wiederholten Analyse die Bewertung hat, die die Freigabe bindet (ADR-0034).
    Eine gültige Signatur zeigt, dass der Nachweis seit dem Signieren unverändert ist und wer
    ihn signiert hat; sie zeigt nicht, dass die Analyse richtig ist.

    OPTIONEN:
        --pubkey <Datei>     Vertrauenswürdiger öffentlicher Schlüssel (PEM)
        --old <Ordner>       Alte Version: jede Datei mit dem Nachweis vergleichen
        --new <Ordner>       Neue Version: jede Datei mit dem Nachweis vergleichen
        --register <Datei>   Zu vergleichende Registerdatei
        --hints <Datei>      Zu vergleichende Hinweisdatei
        --report <Datei>     Zu vergleichende Datei des Auswirkungsberichts (aus
                             `record --report-out`)
        --vendor-compare <Datei>
                             Zu vergleichende Liste aus dem Herstellervergleich (bei Nachweisen,
                             die eine gebunden haben)
        --approval <Datei>   Gegen den Nachweis zu prüfende Freigabeerklärung (mit demselben
                             Schlüssel signiert)

    EXIT-CODES:
        0  jede Prüfung, die laufen konnte, wurde bestanden
        1  eine Prüfung ist FAILED: verlassen Sie sich nicht auf den Nachweis
        2  Aufruf- oder E/A-Fehler

cli-help-report =
    AUFRUF:
        logicproof report [OPTIONEN] --out <Datei> <Ergebnis-oder-Auswirkungsbericht>

    Schreibt den Änderungs-Auswirkungsbericht einer Analyse: Identifikation, Änderungen,
    Auswirkungsergebnisse mit Nachweispfaden, vorgeschlagener Umfang der Revalidierung,
    Abdeckung und Grenzen, Entscheidung und Freigaben, die Zuordnung zur Verordnung (nur
    wörtliche Zitate) und die Hashes, die zur Reproduktion nötig sind. Eingabe ist das
    Ergebnisdokument von `logicproof impact --json` (mit --revalidation für Abschnitt D) oder
    der Auswirkungsbericht, den ein Änderungsnachweis bindet (`record --report-out`). LogicProof
    markiert und schlägt vor; der Bericht ist ein Nachweis für eine Entscheidung durch eine
    qualifizierte Person, keine Abnahme.

    OPTIONEN:
        --format <f>        html (Standard; eine eigenständige, druckbare Datei), json
                            (kanonisch, sprachunabhängig, Schema logicproof.report/1), sarif
                            (SARIF 2.1.0) oder pdf (in dieser Version nicht verfügbar, ADR-0035)
        --lang <l>          en (Standard) oder de: Sprache des HTML-Berichts und der Meldungen;
                            ändert nur die Darstellung, nie einen Hash. Nur diese Option legt
                            die Berichtssprache fest (LOGICPROOF_LANG und die Locale nicht)
        --out <Datei>       Zu schreibende Datei (darf nicht existieren)
        --record <Datei>    Signierter Änderungsnachweis (`logicproof record`); er muss genau
                            diesen Auswirkungsbericht binden
        --approval <Datei>  Freigabeerklärung zu diesem Nachweis (Server); mehrfach möglich
        --pubkey <Datei>    Vertrauenswürdiger öffentlicher Schlüssel: prüft die Signaturen von
                            Nachweis und Freigabe und bricht bei einem Fehler ab (ohne ihn
                            werden sie gelesen und als "nicht geprüft" markiert)
        --old <Ordner>      Alte Version, für Diagramme der geänderten KOP/FUP-Netzwerke
        --new <Ordner>      Neue Version (mit --old); beide müssen die analysierten Versionen
                            sein
        --hints <Datei>     Für die Analyse verwendete Modellhinweise (mit --old/--new)

    EXIT-CODES:
        0  Bericht geschrieben   2  Aufruf-, Eingabe- oder Konsistenzfehler (nichts geschrieben)

cli-help-render =
    AUFRUF:
        logicproof render [OPTIONEN] --unit <Name> --network <n> <Ordner>
        logicproof render [OPTIONEN] --unit <Name> --network <n> <alter-Ordner> <neuer-Ordner>
        logicproof render [OPTIONEN] <alter-Ordner> <neuer-Ordner>

    Zeichnet ein KOP/FUP-Netzwerk eines Exportordners als SVG (SCL/ST-Netzwerke als Text) oder
    die alte und neue Version eines Netzwerks nebeneinander, wobei geänderte, hinzugefügte und
    entfernte Elemente durch Form und Textbeschriftung markiert sind. Ohne --unit und --network
    werden die Netzwerke aufgelistet, die die Änderungsliste nennt. Die Zeichnung ist eine
    Darstellung der Exporte zur Prüfung; sie ist nicht die Ansicht des Hersteller-Editors.

    OPTIONEN:
        --unit <Name>       Bausteinname (oder sein Identitätsschlüssel, wie ihn
                            `logicproof diff --json` zeigt)
        --network <n>       Netzwerknummer (ab 1)
        --lang <l>          en (Standard) oder de: Sprache der Zeichnung und der Meldungen. Nur
                            diese Option legt die Sprache der Zeichnung fest
        --hints <Datei>     Modellhinweise (beide Versionen)
        --table             Die Textalternative (eine Zeile je Element) statt SVG schreiben
        --out <Datei>       Zu schreibende Datei (darf nicht existieren); Standard:
                            Standardausgabe

    EXIT-CODES:
        0  gezeichnet (oder, ohne --unit und --network, die Netzwerke aufgelistet)
        2  Aufruf- oder E/A-Fehler, oder Baustein oder Netzwerk nicht vorhanden

cli-help-audit =
    AUFRUF:
        logicproof audit init <Protokoll> --pubkey <Datei> --actor <ID> --at <Zeit>
        logicproof audit append <Protokoll> --actor <ID> --action <Code> --object-type <Typ>
                         --object-id <ID> --object-hash <sha256-hex> --at <Zeit>
    {"                     ["}--details <JSON-Datei>]
        logicproof audit verify <Protokoll> [--checkpoint <Datei>] [--anchor-from <Freigabe>]
    {"                     ["}--pubkey <Datei>] [--expect-head <seq>:<entry_hash>]
        logicproof audit checkpoint <Protokoll> --key <Datei> --at <Zeit> --out <Datei>

    Eine hashverkettete Audit-Protokolldatei, an die nur angehängt wird: ein kanonischer
    JSON-Eintrag je Zeile, jeder mit dem Hash des vorigen Eintrags. `init` schreibt den
    Anfangseintrag mit dem Signaturschlüssel; `append` prüft zuerst die ganze Kette und verweigert
    das Erweitern eines beschädigten Protokolls; `verify` nennt den ersten beschädigten Eintrag
    und erkennt mit einem signierten Checkpoint (lp-server schreibt `audit.checkpoint` neben das
    Protokoll) oder einer Freigabeerklärung, die das Protokollende enthält (`--anchor-from`,
    Freigaben von lp-server), auch am Ende abgeschnittene Einträge oder ein neu geschriebenes
    Protokoll; beides braucht --pubkey; `checkpoint` signiert das aktuelle Ende.
    `--expect-head` prüft, ob das Protokoll den Eintrag mit dieser Folgenummer und diesem
    Eintrags-Hash noch enthält: entnehmen Sie ihn einer Stelle, die das Konto des Servers nicht
    umschreiben kann, etwa den Zeilen `audit checkpoint: head seq ...` von lp-server im
    Systemjournal, um einen ganzen Datenordner zu erkennen, der auf eine ältere, in sich
    stimmige Kopie zurückgesetzt wurde (M8-Nachprüfung N-05). Akteure sollten pseudonyme IDs
    sein, keine Namen. Zeiten sind RFC 3339 und werden vom Aufrufer angegeben.

    Aktionen: genesis (nur init), import, mapping, disposition, record, decision, approval,
    release, export, reconciliation, role-change, checkpoint, restore, project-create,
    user-create, user-update, product-defect, comment, invalidation, test-record,
    serial-assign, retention, sso.login, sso.link, sso.unlink, sso.reauth, sso.refused,
    sso.request, sso.request-dismiss, store-import, store-migration.

    EXIT-CODES:
        0  fertig; bei verify: jede Prüfung, die laufen konnte, wurde bestanden
        1  verify: eine Prüfung ist FAILED; append/checkpoint: das vorhandene Protokoll ist
           beschädigt
        2  Aufruf- oder E/A-Fehler

cli-help-pack =
    AUFRUF:
        logicproof pack --release <spez.json> --key <privater-Schlüssel> --program <End-Ordner>
                        --out <Ordner | datei.tar> [--hints <Datei>]
        logicproof pack --check --release <spez.json> --key <privater-Schlüssel>

    Erstellt das Release-Nachweispaket (PRD J5): die Elemente EP-01 bis EP-15 und EP-17, jede
    Datei mit ihrem SHA-256 in manifest.json aufgeführt, und manifest.dsse.json, eine mit --key
    signierte Aussage über das Manifest und jede Datei. Die Release-Spezifikation (Schema
    logicproof.release-spec/1, siehe docs/user-guide/release-pack.md) nennt die Release-Daten,
    das Register, die Seriennummernzuordnungen und je Änderung seit dem vorigen Release den
    signierten Änderungsnachweis, die Freigabe (falls vorhanden), das Analyseergebnis und die
    erfassten Tests. Pfade darin sind relativ zur Spezifikationsdatei.

    Bevor etwas geschrieben wird, werden die Release-Voraussetzungen geprüft: jede Änderung hat
    einen freigegebenen, prüfbaren Nachweis, dessen Ergebnis zu ihr gehört, jeder
    vorgeschlagene Test hat ein erfasstes Ergebnis (keines fehlgeschlagen), die Änderungen
    bilden eine Kette vom vorigen Release bis zur Endversion, die Herstellersignaturen wurden
    bestätigt, und die Identifikationsliste ist nicht leer. Ist eine davon nicht erfüllt, wird
    nichts geschrieben, und jeder fehlende Punkt wird aufgelistet. --check führt nur diese
    Prüfungen aus.

    --program ist der Exportordner der Endversion. Seine Dateien müssen genau die neue Version
    des letzten Änderungsnachweises sein. Das Archiv der Programmlogik (EP-17) erhält ihre
    SCL/ST-Textdateien, eine Zeichnung jedes KOP/FUP-Netzwerks und die übrigen Exportdateien
    unverändert.

    --out schreibt einen neuen Ordner (das Paket) oder, wenn der Name auf .tar endet, ein
    deterministisches tar-Archiv. Dieselben Eingaben und derselbe Schlüssel ergeben eine
    byte-identische Ausgabe. PDF wird nicht erzeugt (ADR-0035): jede Seite ist HTML und kann
    gedruckt werden.

    EXIT-CODES:
        0  Paket geschrieben (oder --check: jede Voraussetzung erfüllt)
        1  eine Release-Voraussetzung ist nicht erfüllt: die fehlenden Punkte werden
           aufgelistet, nichts wird geschrieben
        2  Aufruf- oder E/A-Fehler

cli-help-verify-pack =
    AUFRUF:
        logicproof verify-pack --pubkey <Datei> <Paketordner | paket.tar>

    Prüft ein Release-Nachweispaket offline: die Signatur von manifest.dsse.json gegen den
    vertrauenswürdigen öffentlichen Schlüssel, die signierten Subjekte gegen manifest.json, jede
    Datei gegen das Manifest (SHA-256 und Größe), nicht aufgeführte Dateien und die signierten
    Änderungsnachweise und Freigabeerklärungen im Paket. Jede Prüfung nennt das Element (EP-xx)
    und die Datei, die sie abdeckt. Verwenden Sie einen öffentlichen Schlüssel, den Sie getrennt
    vom Hersteller erhalten haben; vergleichen Sie seine Schlüssel-ID mit der ausgegebenen.

    EXIT-CODES:
        0  jede Prüfung wurde bestanden
        1  eine Prüfung ist FAILED: das Paket ist nicht wie erzeugt
        2  Aufruf- oder E/A-Fehler

cli-help-verify-bundle =
    AUFRUF:
        logicproof verify-bundle --pubkey <Datei> <Bundle-Ordner>

    Prüft ein Offline-Release-Bundle vor der Installation: die Ed25519-Signatur des Manifests
    gegen den vertrauenswürdigen öffentlichen Schlüssel und jede Datei des Ordners gegen das
    Manifest (nichts fehlt, nichts ist zusätzlich, SHA-256, Größe und Ausführungsbit).
    Verwenden Sie ein logicproof-Programm, dem Sie bereits vertrauen (nicht das im geprüften
    Bundle), und einen getrennt erhaltenen öffentlichen Schlüssel; vergleichen Sie seine
    Schlüssel-ID mit der hier ausgegebenen.

    EXIT-CODES:
        0  jede Prüfung wurde bestanden
        1  eine Prüfung ist FAILED: installieren Sie dieses Bundle nicht
        2  Aufruf- oder E/A-Fehler

cli-help-sign-bundle =
    AUFRUF:
        logicproof sign-bundle --key <Datei> --target <Triple> --source-date-epoch <Sekunden>
    {"                           ["}--source-commit <ID>] <Bundle-Ordner>

    Release-Schritt: hasht jede Datei des Bundle-Ordners, schreibt SHA256SUMS und das signierte
    Manifest MANIFEST.dsse.json (ein DSSE-Umschlag über eine in-toto-Aussage, die jede Datei mit
    SHA-256, Größe und Ausführungsbit sowie Produktversion, Ziel, Quell-Commit und
    SOURCE_DATE_EPOCH aufführt). Dieselben Dateien und derselbe Schlüssel ergeben eine
    byte-identische Ausgabe. Der Ordner darf nur normale Dateien und Ordner enthalten.
    Verwenden Sie den für diesen Build übergebenen Release-Schlüssel, nie einen im Repository
    gespeicherten Schlüssel.

    EXIT-CODES:
        0  Manifest geschrieben
        2  Aufruf- oder E/A-Fehler (zum Beispiel existiert bereits ein Manifest, oder ein Link
           ist im Ordner)
