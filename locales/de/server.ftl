# lp-server Betriebsbefehle — Deutsch (services/api, ADR-0048). Die Protokollzeilen von `serve`
# bleiben Englisch (journald, Skripte und Betriebsanleitungen suchen nach ihnen), ebenso die
# Ergebniszeilen `verify-store: ok`, `NOTE` und `FAILED`. Jeder Schlüssel ist in jeder Sprache
# vorhanden (NFR-070; Test in lp-i18n).
# ENTWURF: wartet auf die Durchsicht durch eine deutsche Muttersprachlerin oder einen deutschen
# Muttersprachler (ADR-0048).

server-help =
    AUFRUF:
        lp-server [--lang en|de] serve --config <Datei>
        lp-server [--lang en|de] user-add --config <Datei> --username <Name> --display-name <Text> [--admin]
        lp-server [--lang en|de] reseal --config <Datei>
        lp-server [--lang en|de] verify-store --config <Datei>
        lp-server [--lang en|de] store-import --config <Datei> --from <Datenordner>

    serve      Startet den Server (standardmäßig nur auf Loopback; siehe services/api/README.md).
    user-add   Legt ein lokales Konto im Datenordner an; liest das Passwort aus der ersten Zeile
               der Standardeingabe. Nur bei gestopptem Server ausführen. Die Anlage wird im
               Audit-Protokoll festgehalten (Aktion user-create, Akteur lp-server.local-operator).
    reseal     Versiegelt die aktuelle state.json, nachdem Sie sie geprüft haben (Aktualisierung
               von einem Server ohne Zustandssiegel oder Wiederherstellung). Nur bei gestopptem
               Server ausführen. Schreibt einen Audit-Eintrag (Aktion restore, Akteur
               lp-server.local-operator). Der Server startet nicht, wenn der Zustand nicht zu
               seinem Siegel passt, das Audit-Protokoll fehlt oder das Protokoll kürzer ist als
               sein signierter Prüfpunkt (M8-Review F-07).
    verify-store
               Prüft den konfigurierten Speicher nach einer Wiederherstellung (FR-084), während
               alle Server gestoppt sind: die Audit-Kette, ihre signierten Prüfpunkte und das
               Zustandssiegel (wie beim Start), dann jedes Objekt, auf das der Zustand verweist,
               gegen seinen SHA-256. Exit-Code 0 nur, wenn alles besteht.
    store-import
               Kopiert einen Datenordner des Dateispeichers (geprüft wie beim Start) unverändert
               in die leere PostgreSQL-Datenbank der Konfiguration (store.kind = postgres):
               dasselbe Audit-Protokoll und derselbe Zustand, sodass Prüfpunkte und Freigaben
               weiterhin prüfbar sind; danach werden die Audit-Einträge store-import und
               store-migration (einer je Datenbankmigration) angehängt. Nur ausführen, während
               alle Server gestoppt sind; siehe docs/user-guide/postgresql-store.md.

    Die Konfiguration ist eine JSON-Datei: bind, data_dir, input_root, input_root_label,
    signing_key, web_dist, behind_tls, analyzer, audit_checkpoint_copy, store. Der Server baut
    keine ausgehende Netzwerkverbindung auf und sendet keine Telemetrie.

    SPRACHE:
        Die Meldungen dieser Befehle erscheinen auf Englisch oder Deutsch: --lang en|de, sonst
        die Variable LOGICPROOF_LANG, sonst die Locale (LC_ALL, LC_MESSAGES, LANG), sonst
        Englisch. Die Protokollzeilen von serve, das Audit-Protokoll und alle gespeicherten
        oder signierten Dateien hängen nicht von der Sprache ab.
server-see-help = Die Aufrufsyntax zeigt `lp-server --help`.
server-no-command = kein Befehl angegeben
server-needs-value = { $option } braucht einen Wert
server-given-twice = { $option } wurde zweimal angegeben
server-unknown-argument = unbekanntes Argument { $argument }
server-unknown-command = unbekannter Befehl { $command }
server-required = { $option } ist erforderlich
server-lang-invalid = --lang "{ $value }": erwartet wird en oder de
server-lang-env-invalid = { $variable }="{ $value }": erwartet wird en oder de; setzen Sie die Variable auf en oder de oder entfernen Sie sie
server-password-read-failed = das Passwort kann nicht von der Standardeingabe gelesen werden: { $error }
server-user-added = { $username } als { $id } angelegt
server-store-verified = Speicher { $kind }: Audit-Protokoll mit { $entries } Einträgen, letzter Eintrag seq { $seq } entry_hash { $entry_hash }; Kette, Prüfpunkte und Zustandssiegel geprüft
server-state-sha256 = SHA-256 des Zustands { $sha256 }
server-objects =
    vom Zustand referenzierte Objekte: { $objects }, { $problems ->
        [one] 1 Problem
       *[other] { $problems } Probleme
    }
server-object-store = Objektspeicher { $path }: { $objects } gespeicherte Objekte gelesen und gegen ihren SHA-256 geprüft
server-store-imported =
    { $entries } Audit-Einträge und der Zustand (sha256 { $sha256 }) importiert; { $objects ->
        [one] 1 Objekt
       *[other] { $objects } Objekte
    } kopiert; { $added ->
        [one] 1 Audit-Eintrag
       *[other] { $added } Audit-Einträge
    } angehängt (store-import, store-migration). Führen Sie als Nächstes `lp-server verify-store --config <Datei>` aus.
server-sealed = state.json versiegelt (sha256 { $sha256 })

## Seiten, die lp-server selbst zeigt (ADR-0062)

# Ein Browser, der eine Single-Sign-on-Route über ihrem Ratenlimit aufruft (429 sso.rate-limited),
# erhält diese Seite statt des Problem-JSON. API-Clients erhalten weiter das JSON.
# ENTWURF: wartet auf die Durchsicht durch eine deutsche Muttersprachlerin oder einen deutschen
# Muttersprachler (ADR-0048).

server-page-brand = LogicProof
server-page-rate-limited-title = Zu viele Anmeldeversuche
server-page-rate-limited-source = Von Ihrer Netzwerkadresse kamen in kurzer Zeit zu viele Single-Sign-on-Anfragen.
server-page-rate-limited-global = Dieser Server hat in kurzer Zeit zu viele Single-Sign-on-Anfragen erhalten.
server-page-rate-limited-retry =
    { $seconds ->
        [one] Versuchen Sie es in 1 Sekunde erneut.
       *[other] Versuchen Sie es in { $seconds } Sekunden erneut.
    }
server-page-back-to-sign-in = Zurück zur Anmeldung
server-page-rate-limited-help = Wenn das wiederholt vorkommt, wenden Sie sich an Ihren Administrator. Die Anmeldung mit einem lokalen Konto und Passwort ist von dieser Begrenzung nicht betroffen.
server-page-error-code = Fehlercode: { $code }
