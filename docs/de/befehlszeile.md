# Befehlszeile fertiger Installer

Jeder Installer, den Installwerk baut, versteht diese Optionen. Sie machen es möglich, ein Programm auf vielen
Computern oder aus einem Skript zu installieren, ohne jedes Fenster. Für MSI-Pakete gibt es stattdessen
[Befehle von Windows](msi.md#für-administratoren).

```sh
setup --silent --folder "/opt/notes" --components "+docs,-examples"
```

| Option | Wirkung |
|---|---|
| `--silent` | Installiert ohne Fenster und ohne Fragen. `/S` bedeutet dasselbe. |
| `--text` | Fragt im Terminal, statt ein Fenster zu öffnen |
| `--yes` | Mit `--text`: übernimmt alle Vorschläge |
| `--scope user\|machine` | Installiert nur für den aktuellen Benutzer oder für alle |
| `--folder PFAD` | Installationsordner |
| `--components LISTE` | `a,b` wählt genau diese Komponenten, `+a,-b` ändert den Vorschlag |
| `--options LISTE` | Optionen, gleiche Schreibweise |
| `--language CODE` | Sprache, zum Beispiel `en` oder `de` |
| `--answer ID=WERT` | Antwort auf eine Frage des Programms; kann wiederholt werden |
| `--answers DATEI` | Nimmt alle Antworten aus einer Datei |
| `--save-answers DATEI` | Schreibt alle Antworten außer Passwörtern in eine Datei |
| `--log PFAD` | Schreibt das Protokoll in diese Datei |
| `--dry-run` | Zeigt, was getan würde, ohne etwas zu ändern; auch zusammen mit `--uninstall` |
| `--list` | Listet den Inhalt auf |
| `--verify` | Prüft, ob die Datei vollständig und unbeschädigt ist |
| `--extract PFAD` | Packt die Dateien aus, ohne sie zu installieren |
| `--uninstall` | Entfernt das installierte Programm |
| `--delete-settings` | Mit `--uninstall`: löscht auch die Einstellungen |
| `--licenses` | Zeigt die Lizenzen der Software in diesem Installer |
| `--version`, `--help` | Zeigt Version oder Hilfe |

Zwei verschiedene Aufträge auf einmal, zum Beispiel `--list --uninstall`, sind ein Fehler (Rückgabewert 2).

Ohne `--silent` und `--text` öffnet der Installer ein Fenster. Ist das unter Linux oder FreeBSD nicht möglich, etwa weil
eine Bibliothek fehlt, fragt er stattdessen im Terminal. Vom Desktop aus gestartet, öffnet er selbst eines.

## Aktualisierungen

Wenn das Projekt Aktualisierungen anbietet, versteht der Deinstaller, der auf dem Computer bleibt, außerdem:

| Option | Wirkung |
|---|---|
| `--update` | Installiert die neueste Version; mit `--silent` ohne Fenster |
| `--check-update` | Sagt, ob es eine neuere Version gibt |
| `--offer-update` | Sucht still, höchstens einmal am Tag, und öffnet ein Fenster, wenn es etwas Neues gibt |

[Veröffentlichen](veroeffentlichen.md#aktualisierungen) erklärt, wie ein Programm sie benutzt.

## Rückgabewerte

| Wert | Bedeutung |
|---|---|
| 0 | Erfolg |
| 1 | Fehlgeschlagen; alle Änderungen wurden rückgängig gemacht |
| 2 | Falsche Befehlszeile |
| 3 | Abgebrochen |
| 4 | Administratorrechte werden gebraucht |
| 5 | Auf diesem Computer nicht möglich: zu alt, zu wenig Platz oder eine neuere Version ist installiert |
| 6 | Die Datei ist beschädigt oder unvollständig |
| 7 | Das Programm ist noch geöffnet und schloss sich nicht auf Nachfrage |
| 10 | Erfolg, aber der Computer muss neu gestartet werden |
| 11 | Nur bei `--check-update`: es gibt eine neuere Version |

## Dateien mit Antworten

`--save-answers` schreibt alles auf, was entschieden wurde, im Fenster oder auf der Befehlszeile. Mit `--dry-run`
wird nichts installiert, was der einfachste Weg zu einer Vorlage ist:

```sh
setup --dry-run --save-answers answers.json
setup --silent --answers answers.json --answer password=…
```

```json
{
  "scope": "user",
  "folder": "",
  "components": ["program", "manual"],
  "options": ["shortcut-desktop"],
  "language": "en",
  "answers": { "port": "8080" }
}
```

Alles kann weggelassen werden; dann gilt der Vorschlag. Optionen auf der Befehlszeile haben Vorrang.

## Administratorrechte

Für alle zu installieren braucht Administratorrechte. Das Fenster und der Textmodus fragen danach, wenn sie gebraucht
werden. Mit `--silent` kann niemand gefragt werden, starte den Installer dann gleich mit diesen Rechten, zum Beispiel
mit `sudo`.

## Protokoll

Ein Protokoll wird immer geschrieben. Nach einem Fehler wird sein Pfad angezeigt; standardmäßig liegt es im Ordner
für temporäre Dateien und heißt `<id>-setup.log`. Auf macOS, Linux und FreeBSD kann es dort nur lesen, wer den
Installer gestartet hat.

## Aktualisieren und Deinstallieren

Ein neuerer Installer aktualisiert die installierte Version an Ort und Stelle und übernimmt frühere Entscheidungen,
deshalb genügt `--silent` allein. Der Deinstaller akzeptiert ebenfalls `--silent` und `--delete-settings`, und
`--dry-run` zeigt, was er löschen würde. Den Inhalt des Installers kennt er nicht, deshalb lehnt er `--list`,
`--verify`, `--extract` und `--licenses` ab.
