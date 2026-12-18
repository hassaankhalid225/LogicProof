# LogicProof Kommandozeile — Meldungen, Deutsch (lp-cli, ADR-0048). Die Hilfetexte stehen in
# cli-help.ftl. Jeder Schlüssel ist in jeder Sprache vorhanden (NFR-070; Test in lp-i18n).
# Wortwahl: POLICIES_DRAFT §6 (markiert, schlägt vor, Nachweis); Anrede „Sie“.
# ENTWURF: Die deutschen Texte warten auf die Durchsicht durch eine deutsche Muttersprachlerin
# oder einen deutschen Muttersprachler (ADR-0048). Maschinenlesbare Ausgaben (--json, Hashes,
# Nachweise, SARIF, Exit-Codes) kommen nie aus dieser Datei.

## Allgemein

cli-see-help = Die Aufrufsyntax zeigt `{ $command } --help`.
cli-unknown-command = unbekannter Befehl: { $command }
cli-lang-needs-value = --lang braucht einen Wert: en oder de
cli-lang-invalid = --lang "{ $value }": erwartet wird en oder de
cli-lang-env-invalid = { $variable }="{ $value }": erwartet wird en oder de; setzen Sie die Variable auf en oder de oder entfernen Sie sie
cli-given-twice = { $option } wurde zweimal angegeben
cli-needs-value = { $option } braucht einen Wert
cli-needs-file = { $option } braucht eine Datei
cli-unknown-option = unbekannte Option: { $option }
cli-unknown-argument = unbekanntes Argument: { $argument }
cli-unexpected-argument = unerwartetes Argument: { $argument }
cli-unknown-subcommand = unbekannter Unterbefehl: { $name } (erwartet: { $expected })
cli-no-subcommand = kein Unterbefehl angegeben (erwartet: { $expected })
cli-unknown-mode = unbekannter Modus: { $mode }
cli-required = { $option } ist erforderlich
cli-needs-option = { $option } braucht { $needed }
cli-go-together = { $first } und { $second } gehören zusammen
cli-exclusive = { $first } und { $second } schließen sich aus
cli-option-not-for = { $option } ist keine Option von { $command }
cli-one-folder = es kann nur ein Ordner angegeben werden
cli-one-or-two-folders = erwartet wird ein Ordner oder ein alter und ein neuer Ordner
cli-no-folder = kein Ordner angegeben
cli-expected-old-new = erwartet werden ein alter und ein neuer Ordner
cli-not-folder = { $path }: kein Ordner
cli-folder-error = { $path }: { $error }
cli-not-utf8 = { $path }: kein UTF-8-Text; speichern Sie die Datei als UTF-8
cli-not-json = { $path }: kein JSON: { $error }
cli-not-sha256 = kein SHA-256-Hexwert: "{ $value }" (erwartet werden 64 Hexadezimalziffern)
cli-invalid-file = { $path } ist ungültig: { $errors }
cli-invalid-nothing-loaded = { $path } ist ungültig; nichts wurde geladen:
cli-cannot-read = { $path } kann nicht gelesen werden: { $reason }
cli-cannot-write-output = die Ausgabe kann nicht geschrieben werden: { $reason }
cli-exists-already = { $path }: existiert bereits; geben Sie einen neuen Pfad an (vorhandene Dateien werden nie überschrieben)
cli-internal-error = interner Fehler: { $error }
cli-graph-too-large = der { $mode }-Graph dieses Projekts hätte mehr als { $limit } Operations- und Aufrufverknüpfungsknoten (mindestens { $counted }; { $frames } analysierte Kopien von Bausteinen; analysis.max_counted_nodes); es wurde nichts analysiert. Verwenden Sie den Standardmodus ci+refine, der die ci-Ergebnisse behält, wenn der is-Graph zu groß ist, oder analysieren Sie einen kleineren Ordner. Wenn dieser Rechner genug Speicher für einen größeren Graphen hat, kann die Grenze mit --max-graph-nodes erhöht werden
cli-graph-too-large-ci = der ci-Graph dieses Projekts hätte mehr als { $limit } Operations- und Aufrufverknüpfungsknoten (mindestens { $counted }; { $frames } analysierte Bausteine; analysis.max_counted_nodes); es wurde nichts analysiert. Analysieren Sie einen kleineren Ordner, zum Beispiel nur die zusammengehörenden PLC-Programme. Wenn dieser Rechner genug Speicher für einen größeren Graphen hat, kann die Grenze mit --max-graph-nodes erhöht werden
cli-limit-invalid = { $option } braucht eine ganze Zahl von { $min } bis { $max } (nur Ziffern), nicht „{ $value }“

## Ein- und Ausgabefehler (der Grund nach "<Pfad>: ")

cli-io-error = { $path }: { $reason }
cli-io-not-found = Datei oder Ordner nicht gefunden
cli-io-permission-denied = Zugriff verweigert; prüfen Sie die Zugriffsrechte
cli-io-already-exists = existiert bereits
cli-io-is-a-folder = ist ein Ordner, erwartet wird eine Datei
cli-io-not-a-folder = ein Teil des Pfads ist kein Ordner

## Schlüssel

cli-key-permissions = { $path }: andere Benutzer können auf die Datei mit dem privaten Schlüssel zugreifen (Modus { $mode }); führen Sie `chmod 600 { $path }` aus
cli-key-invalid = { $path }: kein verwendbarer privater Schlüssel: { $error }
cli-pubkey-invalid = { $path }: kein verwendbarer öffentlicher Schlüssel: { $error }

## ir

cli-ir-dialect-invalid = --dialect braucht scl oder st, angegeben wurde "{ $value }"
cli-ir-dialect-needs-value = --dialect braucht einen Wert: scl oder st
cli-ir-modes-exclusive = --dump, --hashes und --pres können nicht kombiniert werden
cli-ir-one-file = es kann nur eine Datei angegeben werden
cli-ir-file-options = --dialect, --body und --res gelten nur für einzelne Dateien
cli-ir-no-file = keine Datei angegeben
cli-ir-nearest-only = --nearest gilt nur für SimaticML-Dateien
cli-ir-dialect-only = --dialect und --body gelten nur für ST/SCL-Dateien
cli-ir-res-only = --res gilt nur für .s7dcl-Dateien

## slice und rules

cli-slice-unknown-kind = unbekannte Art: { $kind }
cli-slice-no-criterion = kein Kriterium angegeben (--criterion, --register, --boundary oder --feeders)
cli-slice-criterion-invalid = Kriterium { $criterion }: { $error }
cli-rules-did-not-run = die Regelprüfungen sind nicht gelaufen

## cache

cli-cache-max-mib-invalid = --cache-max-mib: keine Größe in MiB: { $value }
cli-cache-mib = { $whole },{ $tenth } MiB
cli-cache-no-folder = kein Cache-Ordner (geben Sie --cache <Ordner> an)
cli-cache-folder = Cache-Ordner { $folder }
cli-cache-empty =
    Cache-Ordner { $folder }
    hier gibt es noch keinen Cache (nichts gespeichert)
cli-cache-stats =
    Cache-Ordner { $folder }
    Einträge { $entries } ({ $entries_size })
    temporäre Dateien { $tmp_files } ({ $tmp_size })
cli-cache-cleared =
    Cache-Ordner { $folder }
    { $files ->
        [one] 1 Datei entfernt
       *[other] { $files } Dateien entfernt
    }
cli-cache-verify-intact = geprüfte und intakte Einträge { $entries }
cli-cache-verify-damaged = beschädigte Einträge { $entries }
cli-cache-verify-removed =
    { $entries ->
        [one] 1 beschädigter Eintrag entfernt; er wird bei Bedarf neu berechnet
       *[other] { $entries } beschädigte Einträge entfernt; sie werden bei Bedarf neu berechnet
    }
cli-cache-verify-hint = Beschädigte Einträge werden nie verwendet (jeder Lesezugriff wird geprüft). Mit `logicproof cache verify --fix` entfernen Sie sie.

## keygen, record, audit

cli-keygen-failed = der Schlüssel kann nicht erzeugt werden: { $error }
cli-keygen-done =
    Schlüssel-ID          { $key_id }
    privater Schlüssel    { $private } (geheim halten; nie einchecken oder versenden)
    öffentlicher Schlüssel { $public } (geben Sie ihn an die Personen, die Änderungsnachweise prüfen)
cli-register-invalid = das Register ist ungültig: { $errors }
cli-hints-invalid = die Modellhinweise sind ungültig: { $errors }
cli-vendor-compare-invalid = die Liste des Herstellervergleichs ist ungültig: { $errors }
cli-record-decision-invalid = --decision "{ $value }": erwartet wird approved, rejected oder needs-analysis
cli-record-decision-fields = die Entscheidung ist unvollständig: { $errors }
cli-record-exists = { $path }: existiert bereits (Änderungsnachweise werden nie überschrieben)
cli-sign-failed = der Änderungsnachweis kann nicht signiert werden: { $error }
cli-record-done =
    Änderungsnachweis       { $out }
    Hash des Nachweises     { $record_hash }
    Schlüssel-ID            { $key_id }
    Analyse                 { $analysis } (Auswirkungs-Hash { $impact_hash })
    Entscheidung            { $decision } durch { $reviewer } am { $at }
cli-record-vendor-compare = Herstellervergleich { $sha256 } (erfasst von { $typed_by }; in den Nachweis eingebunden, Schema { $schema })
cli-record-limits = Graphgrenzen analysis.max_counted_nodes { $max_counted_nodes }, analysis.is_clone_budget { $is_clone_budget } (nicht die Standardwerte; in den Nachweis eingebunden, Schema { $schema })
cli-record-rules =
    Regeln                  { $set } { $version }: { $findings ->
        [one] 1 Befund
       *[other] { $findings } Befunde
    }, davon { $blocking } blockierend, { $not_checked ->
        [one] 1 Regel
       *[other] { $not_checked } Regeln
    } nicht vollständig geprüft (in den Nachweis eingebunden, Schema { $schema }; siehe `logicproof impact --rules`)
cli-record-note-incomplete = Hinweis: Die Analyse meldete blockierende Diagnosen oder Aufrufe unbekannten Codes; siehe `logicproof impact`
cli-record-notice = Dieser Änderungsnachweis ist ein Nachweis für die Prüfung durch eine qualifizierte Person. Eine gültige Signatur zeigt, dass der Nachweis seit der Signatur nicht verändert wurde und mit dem genannten Schlüssel signiert wurde. Sie zeigt nicht, dass die Analyse richtig oder vollständig ist, und sie ersetzt weder den Herstellervergleich noch den Sicherheitsausdruck noch die Funktionstests. LogicProof markiert und schlägt vor; entscheiden müssen Menschen.
cli-verify-one-record = erwartet wird eine Nachweisdatei
cli-audit-one-log = erwartet wird eine Protokolldatei
cli-audit-init-done = Audit-Protokoll { $log } angelegt; der erste Eintrag { $entry_hash } nennt den Schlüssel { $key_id }
cli-audit-details-object = { $path }: erwartet wird ein JSON-Objekt
cli-audit-broken-nothing-appended = Das Audit-Protokoll { $log } ist beschädigt; nichts angehängt.
cli-audit-append-done = Eintrag seq { $seq } ({ $action }) angehängt, entry_hash { $entry_hash }
cli-audit-expect-head-invalid = --expect-head: erwartet wird <seq>:<entry_hash> (Dezimalzahl, 64 Hexadezimalziffern)
cli-audit-pubkey-pairing = --checkpoint und --anchor-from brauchen --pubkey (und --pubkey braucht eine der beiden Optionen)
cli-audit-broken-no-checkpoint = Das Audit-Protokoll { $log } ist beschädigt; kein Prüfpunkt geschrieben.
cli-audit-checkpoint-done = Prüfpunkt { $out } mit Schlüssel { $key_id } signiert; bewahren Sie eine Kopie außerhalb dieses Rechners auf (Anker)

## report und render

cli-report-one-input = erwartet wird eine Ergebnis- oder Auswirkungsberichtsdatei
cli-report-project-mismatch = { $option }: dieser Ordner hat den Projekt-Hash { $sem }, das Ergebnis wurde aus { $stated } erstellt; geben Sie die Ordner an, auf denen die Analyse lief
cli-report-no-project-hash = { $option }: der Eingabe fehlt { $key }; Diagramme brauchen das Ergebnisdokument von `impact --json`
cli-report-format-invalid = --format "{ $value }": erwartet wird html, json, sarif oder pdf
cli-report-pdf-unavailable = PDF-Ausgabe ist in dieser Version nicht verfügbar: Die geprüften PDF-Bibliotheken (Typst) bestehen die Lizenz- und Sicherheitsprüfungen für Abhängigkeiten nicht (ADR-0035, docs/legal/OPEN_QUESTIONS.md L-46). Verwenden Sie --format html und drucken Sie die Seite als PDF, oder verwenden Sie json oder sarif.
cli-report-done = { $out } geschrieben ({ $format }, { $lang }): SHA-256 des Bericht-JSON { $report_sha256 }, Auswirkungs-Hash { $impact_hash }
cli-report-record-verified = , Änderungsnachweis { $record_hash } (Signatur geprüft)
cli-report-record-not-checked = , Änderungsnachweis { $record_hash } (Signatur nicht geprüft)
cli-report-not-drawn =
    { $networks ->
        [one] 1 weiteres geändertes Netzwerk ist nicht gezeichnet
       *[other] { $networks } weitere geänderte Netzwerke sind nicht gezeichnet
    } (Grenze { $limit }); verwenden Sie `logicproof render`
cli-render-folders = erwartet wird ein Ordner oder ein alter und ein neuer Ordner
cli-render-unit-ambiguous = --unit "{ $unit }" bezeichnet { $count } Bausteine; geben Sie den Identitätsschlüssel an: { $keys }
cli-render-network-invalid = --network "{ $value }": erwartet wird eine Zahl ab 1
cli-render-one-folder = ein einzelner Ordner braucht --unit und --network
cli-render-no-block = { $folder }: kein Baustein "{ $unit }"
cli-render-no-network = { $folder }: "{ $unit }" hat kein Netzwerk { $network }
cli-render-no-network-either = kein Netzwerk { $network } von "{ $unit }" in einer der beiden Versionen
cli-render-list-heading = Von der Änderungsliste genannte Netzwerke (Baustein, Netzwerk):
cli-render-list-none = keine
cli-render-done = { $out } geschrieben: { $title }

## pack und Bundles

cli-pack-required = der Ordner oder das Archiv des Pakets ist erforderlich
cli-pack-one = genau ein Paketordner oder -archiv
cli-pack-spec-string = { $context }: { $field } muss eine Zeichenkette sein
cli-pack-spec-string-or-null = { $context }: { $field } muss eine Zeichenkette oder null sein
cli-pack-spec-object = { $context }: muss ein Objekt sein
cli-pack-spec-unknown-field = { $context }: unbekanntes Feld "{ $field }"
cli-pack-spec-schema = { $path }: schema muss "{ $schema }" sein
cli-pack-spec-invalid = { $context }: { $field }: { $error }
cli-pack-spec-list = { $context }: { $field } muss eine Liste sein
cli-pack-spec-record-keys = { $context }: record_keys muss Dateinamen auflisten
cli-pack-not-final = { $folder }: dieser Ordner ist nicht der endgültige Stand des Release (seine Dateien weichen vom neuen Stand der Änderung { $change } ab)
cli-pack-changed-while-building = { $path }: wurde geändert, während das Paket erstellt wurde; führen Sie den Befehl erneut aus
cli-pack-render-failed = { $unit }: Netzwerk { $network }: { $error }
cli-pack-release-key-required = --release und --key sind erforderlich
cli-pack-previous-invalid = previous_pack { $path }: { $error }
cli-pack-check-ok = Release { $release }: Alle Release-Voraussetzungen sind erfüllt.
cli-pack-program-out-required = --program und --out sind erforderlich (oder verwenden Sie --check)
cli-pack-refused = Release { $release }: Das Release-Nachweispaket wurde NICHT erzeugt. Es fehlen ({ $count }):
cli-pack-done =
    Paket     { $pack }
    Release   { $release }
    Dateien   { $files } (+ { $manifest }, { $statement })
    SHA-256 des Manifests { $manifest_sha256 }
    Schlüssel-ID { $key_id }
    geschrieben { $out }

    Prüfen mit: logicproof verify-pack --pubkey <öffentlicher Schlüssel> { $out }
cli-bundle-required = der Bundle-Ordner ist erforderlich
cli-bundle-one = genau ein Bundle-Ordner
cli-bundle-sign-required = --key, --target und --source-date-epoch sind erforderlich
cli-bundle-epoch-invalid = --source-date-epoch: Sekunden seit 1970
cli-bundle-exists = { $file } existiert bereits im Bundle-Ordner; beginnen Sie mit einem neuen Bundle-Ordner
cli-bundle-signed =
    { $files ->
        [one] 1 Datei signiert
       *[other] { $files } Dateien signiert
    } ({ $manifest }, { $sums })
    Schlüssel-ID { $key_id }
