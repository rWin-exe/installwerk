# Umsetzungsplan

*[English version](ROADMAP.md) – dort stehen auch die einzelnen Aufgaben zum Abhaken.*

Das ist der Arbeitsplan für Installwerk. Er wird von oben nach unten abgearbeitet. Ein Meilenstein
gilt erst als fertig, wenn alles unter „Fertig, wenn“ auf echten Systemen geprüft ist.

## Stand

| # | Meilenstein | Stand |
|---|-------------|-------|
| 0 | Fundament | fertig |
| 1 | Projektdatei | fertig |
| 2 | Paket und Installationskern | fertig |
| 3 | Setup-Assistent | fertig |
| 4 | Überall bauen | fertig |
| 5 | Systemintegration | fertig |
| 6 | Studio, der visuelle Editor | fertig |
| 7 | Voraussetzungen und eigene Seiten | fertig |
| 8 | Weitere Paketformate | fertig |
| 9 | Signaturen und Updates | fertig |
| 10 | Version 1.0 | fertig |
| 11 | FreeBSD und weitere Paketverwaltungen | fertig |
| 12 | Probelauf und Umzug | fertig |

## Ziel

Eine kurze, lesbare Projektdatei. Ein Befehl oder ein Klick. Heraus kommen fertige Installer für
Windows, macOS, Linux und FreeBSD, gebaut auf dem System, das du gerade benutzt.

**Das erste Setup ist in fünf Minuten fertig.** Du zeigst Installwerk den Ordner mit deinem Programm,
beantwortest vier Fragen und drückst auf *Bauen*. Alles andere hat sinnvolle Vorgaben.

### Grundsätze

1. **Einfaches bleibt einfach.** Ein funktionierendes Projekt braucht Name, Version und Ordner. Keine
   Skriptsprache, keine erzeugten Kennungen, keine Liste jeder einzelnen Datei.
2. **Sicher von Grund auf.** Jede Änderung wird erst notiert und dann ausgeführt. Bricht die
   Installation ab, ist der Rechner wieder wie vorher. Die Deinstallation entfernt genau das, was
   installiert wurde, und löscht nie blind einen Ordner.
3. **Eine Beschreibung für alle Betriebsarten.** Dasselbe Projekt steuert den grafischen Assistenten,
   den Textmodus für Server und den stillen Modus für die Automatisierung.
4. **Klein und eigenständig.** Auf dem Zielrechner muss nichts vorhanden sein: keine Laufzeitumgebung,
   kein Grafiktreiber, kein Skript-Host. Ein Größenlimit wird automatisch überwacht.
5. **Von Anfang an barrierefrei.** Tastatur, Screenreader, hohe Auflösung und dunkle Darstellung
   gehören zur ersten Version.
6. **Alles ist kostenlos.** Es gibt keine Bezahlstufen und keine gesperrten Funktionen.

### Bewusst nicht dabei

Lizenzschlüssel und Testversionen, Virtualisierung, eine eigene Skriptsprache, Online-Läden für
Komponenten, 32-Bit-Systeme, Werbung oder mitgelieferte Angebote. Was nur wenige brauchen, gehört in
einen Befehl, den der Installer ausführt.

## Aufbau

```
 installwerk.toml ──► Builder ──► Laufzeit fürs Zielsystem + Paket ──► fertiger Installer
        ▲                                     │
   Studio / Befehlszeile                      ├─ Assistent  (Fenster)
                                              ├─ Textmodus  (Terminal, Server)
                                              ├─ still      (Automatisierung)
                                              └─ Deinstallation / Reparatur
```

| Baustein | Aufgabe |
|----------|---------|
| `core` | Gemeinsames von Builder und Laufzeit: Paketformat, Platzhalter, Sprachen |
| `ui` | Fenster, Zeichenroutinen, Gestaltung, Bedienelemente und der Assistent selbst |
| `runtime` | Das Programm in jedem Installer: Kern, Rückabwicklung, Deinstallation, die drei Betriebsarten |
| `builder` | Liest und prüft das Projekt, komprimiert Dateien, schreibt die Ausgabeformate |
| `cli` | Der Befehl `installwerk` |
| `studio` | Der visuelle Editor; als Vorschau zeigt er den *echten* Assistenten |

Warum die größeren Entscheidungen so gefallen sind, steht in [docs/decisions.md](docs/decisions.md)
(englisch).

## Meilensteine

### 0 · Fundament
Repository, Lizenz, Hinweise für Mitwirkende, automatische Prüfung auf drei Systemen.
**Fertig, wenn** ein leeres Projekt auf Windows, macOS und Linux baut und testet.

### 1 · Projektdatei
Das Format `installwerk.toml` mit Dateimustern, Platzhaltern und Prüfungen. Fehlermeldungen nennen
Zeile, Grund und Lösung. Ein Schema liefert Vervollständigung in Editoren. `installwerk new` untersucht
einen Ordner und stellt vier Fragen.
**Fertig, wenn** ein Projekt mit zehn Zeilen funktioniert und jedes falsche Testprojekt eine Meldung mit
Zeile und Abhilfe erzeugt.

### 2 · Paket und Installationskern
Komprimiertes Paket mit Prüfsummen. Installieren, aktualisieren, reparieren, entfernen. Protokoll vor
jedem Schritt, Rückabwicklung bei Fehler, Abbruch oder Stromausfall. Veraltete Dateien verschwinden beim
Update, Einstellungen der Benutzer bleiben erhalten. Stiller Modus mit festen Rückgabewerten, Logdatei
immer an, Probelauf ohne Änderungen.
**Fertig, wenn** ein Test die Installation nach *jedem einzelnen Schritt* unterbricht und der Ordner
danach exakt so aussieht wie vorher.

### 3 · Setup-Assistent
Eigenes Fenster ohne Bedarf an Grafiktreibern. Hell, dunkel, Akzentfarbe, Logo, Banner, scharf in jeder
Skalierung. Zwei Stile: *geführt* (Schritt für Schritt) und *express* (eine Seite, ein Klick). Bedienbar
mit Tastatur und Screenreader. Mehrere Sprachen mit automatischer Erkennung. Textmodus ohne Bildschirm.
**Fertig, wenn** alle Seiten hell und dunkel, bei 100 % und 200 % und in jeder Sprache geprüft sind und
der Assistent ohne Maus vollständig bedienbar ist.

### 4 · Überall bauen
Windows-`.exe` mit Symbol und Versionsangaben, macOS-Programmpaket für Intel und Apple Silicon, eine
ausführbare Datei für Linux, jeweils auf jedem System erzeugbar. Gleiche Eingabe ergibt gleiche Ausgabe.
**Fertig, wenn** Installer, die auf jedem der drei Systeme gebaut wurden, überall sauber installieren und
deinstallieren.

### 5 · Systemintegration
Verknüpfungen, Dateitypen, Link-Schemata, `PATH`, Umgebungsvariablen, Registry, Dienste, Befehle vor und
nach der Installation. Laufende Programme werden am genauen Pfad erkannt. „Nur für mich“ oder „für alle“;
nur der Kern läuft mit Administratorrechten, nie das Fenster.
**Fertig, wenn** jeder Eintrag einen Test hat, der installiert, prüft, entfernt und mit dem
Ausgangszustand vergleicht.

### 6 · Studio
Startseite mit „Neu aus Ordner“, sechs übersichtliche Bereiche, Live-Vorschau mit dem echten
Assistenten, Textansicht derselben Datei, Problemliste mit Ein-Klick-Lösungen, Bauen und Testen,
Rückgängig, Suche über alle Einstellungen. Deutsch und Englisch.
**Fertig, wenn** jemand ohne Erfahrung und ohne Anleitung vom Programmordner zum fertigen Setup kommt.

### 7 · Voraussetzungen und eigene Seiten
Benötigte Software erkennen, laden, prüfen und installieren. Eigene Eingabeseiten mit Prüfung.
Antwortdatei speichern und wiederverwenden. Werte in Konfigurationsdateien schreiben.

### 8 · Weitere Paketformate
Portable Archive, `.deb` und `.rpm` ohne Systemwerkzeuge, `.dmg`, Beschreibungen für gängige
Paketverwaltungen.

### 9 · Signaturen und Updates
Signaturbefehl für jedes Werkzeug, macOS-Signatur und Beglaubigung von jedem System aus, signierte
Updates als einfache Dateien auf jedem Webspace.

### 10 · Version 1.0
Installwerk installiert sich selbst mit Installwerk. Dokumentation mit Anleitung, Referenz und Rezepten,
fertige Aktion für die automatische Erstellung, Prüfung von Sicherheit, Barrierefreiheit und
Übersetzungen, stabile Projektdatei.

### 11 · FreeBSD und weitere Paketverwaltungen
FreeBSD als viertes System: Installer mit Assistent, portables Archiv und `.pkg`, mit eigenen Ordnern,
Diensten und Rechten. Dazu Pakete für Arch Linux, Void Linux, Solus, PisiLinux, Gentoo, Slackware und Alpine
Linux ohne Systemwerkzeuge. Auch Installwerk selbst gibt es in allen diesen Formen.
**Fertig, wenn** jede Paketverwaltung beim Aktualisieren und Entfernen die Einstellungen der Benutzer behält
und ein Installer, der auf einem anderen System gebaut wurde, unter FreeBSD sauber installiert und
deinstalliert.

### 12 · Probelauf und Umzug
`installwerk test` installiert, repariert, aktualisiert und entfernt einen fertigen Installer und sagt, was
übrig bleibt. `installwerk import` macht aus Skripten von Inno Setup und NSIS Projekte und listet auf, was noch zu tun
ist. Ein Befehl entfernt zuerst das Programm des alten Installers.
**Fertig, wenn** der Probelauf auf allen Systemen zurückgelassene Dateien und Einstellungen findet und Skripte bekannter
Programme zu Projekten werden, die man ohne das Skript versteht.

### 13 · Firmen
MSI-Pakete für Windows, beschrieben in den Tabellen von Windows und ohne die Werkzeuge von Microsoft gebaut.
Administratoren wählen Bestandteile und Ordner, und beides bleibt bei der nächsten Version. Die Pakete ersetzen, was der
Installer für alle installiert hat.
**Fertig, wenn** Windows ein solches Paket installiert, repariert, aktualisiert und entfernt und nur die Einstellungen
übrig bleiben, egal auf welchem System es gebaut wurde.
