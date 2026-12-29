# Rezepte

Kurze Antworten auf häufige Fragen, fertig zum Kopieren in `installwerk.toml`. Alles lässt sich auch im Studio
einstellen. Sämtliche Einstellungen beschreibt die [Referenz](referenz.md).

## Dateien

**Etwas weglassen**

```toml
[[files]]
from = "dist"
exclude = ["*.pdb", "logs/**"]
```

**Einstellungen installieren, die dem Benutzer gehören.** Sie werden nie überschrieben, und vor dem Löschen
wird gefragt.

```toml
[[files]]
from = "defaults/settings.ini"
to = "{config}/Acme Notes"
keep = true
```

**Dateien nur für ein System**

```toml
[[files]]
from = "extras/shell-extension.dll"
only = "windows"
```

**Teile des Programms zur Wahl stellen**

```toml
[[components]]
id = "manual"
name = { en = "Manual", de = "Handbuch" }
description = { en = "Can be read without an internet connection", de = "Ohne Internetverbindung lesbar" }

[[files]]
from = "manual"
to = "{app}/manual"
component = "manual"
```

## Einbindung ins System

**Ein Symbol auf dem Desktop anbieten**

```toml
[shortcuts]
desktop = "optional"    # "suggested" setzt das Häkchen schon vorher
```

**Dateien mit dem Programm öffnen**

```toml
[[file_types]]
extension = "note"
name = { en = "Acme note", de = "Acme-Notiz" }
```

**Im Terminal starten**

```toml
[environment]
commands = ["notes"]
```

**Im Hintergrund laufen, auch wenn niemand angemeldet ist**

```toml
[install]
scope = "machine"

[[services]]
name = "acme-sync"
label = "Acme-Abgleich"
program = "sync"
args = ["--quiet"]
```

Jedes System hat eigene Dienste, und daraus wird einer davon.
[Mehr über die von FreeBSD](freebsd.md#hintergrunddienste).

**Nach dem Kopieren einen Befehl ausführen**

```toml
[[commands]]
run = "{app}/notes"
args = ["--create-database"]
undo = { run = "{app}/notes", args = ["--delete-database"] }
```

**Die Daten des Programms nur auf Wunsch löschen.** Die Deinstallation fragt ohnehin nach den Einstellungen und
gibt die Antwort weiter: Aus `{delete_settings}` wird `true` oder `false`.

```toml
[[commands]]
run = "{app}/notes"
args = ["--set-up"]
undo = { run = "{app}/notes", args = ["--clean-up", "--delete-data={delete_settings}"] }
```

**Einen Befehl nur bei einer neuen Installation oder nur bei einer Aktualisierung ausführen.** Ohne `on` läuft
er jedes Mal, auch bei einer Reparatur.

```toml
[[commands]]
run = "{app}/notes"
args = ["--first-run"]
on = "install"
```

**Dateitypen und Links auch unter macOS öffnen.** Im Projekt ist nichts weiter nötig: Installwerk trägt
`file_types` und `links` in die `Info.plist` des Anwendungs-Bundles ein. Ein bereits signiertes Bundle behält
seine Signatur und wird nicht verändert; trage die Einträge dann vor dem Signieren ein. Die Anwendung ist für alle
gleich, deshalb wirken `component` und `option` dort nur, wenn die ganze Anwendung davon abhängt.

**Sagen, warum ein Befehl fehlgeschlagen ist.** Der Installer zeigt an, was der Befehl als UTF-8 in seine
Fehlerausgabe schreibt, und nimmt alles zurück.

**Um einen Neustart des Computers bitten.** Unter Windows endet der Befehl mit dem Ergebnis 3010. Unter Debian,
Ubuntu und ihren Verwandten legt er die Datei `/run/reboot-required` an.

## Voraussetzungen

**.NET oder die Visual-C++-Laufzeit installieren, falls sie fehlt**

```toml
[requirements]
windows = "10 22H2"
software = ["vcredist", "dotnet-desktop-10"]
```

**Einen Treiber oder ein anderes Programm mitbringen**

```toml
[[software]]
name = "Acme-Treiber"
from = "drivers/setup.exe"
args = ["/quiet"]
found = { registry = 'HKLM\Software\Acme\Driver\Version', version = "2.1" }
```

**Pakete nennen, die eine Paketverwaltung mitinstallieren soll.** Die Bibliotheken deiner Programme werden von selbst
gefunden.

```toml
[requirements]
deb = ["ffmpeg"]
pacman = ["ffmpeg"]
pkg = ["ffmpeg"]    # FreeBSD
```

## Eigene Fragen

```toml
[[pages]]
title = { en = "Your server", de = "Dein Server" }

[[pages.fields]]
id = "address"
label = { en = "Address", de = "Adresse" }
default = "localhost"
required = true

[[pages.fields]]
id = "port"
label = "Port"
type = "number"
default = 8080
min = 1
max = 65535

[[files]]
from = "templates/server.json"
to = "{app}"
fill = true
```

Die Vorlage `server.json` enthält die Namen der Antworten. Anführungszeichen und umgekehrte Schrägstriche werden
so geschrieben, wie es das Format der Datei verlangt.

```json
{ "address": "{answer:address}", "port": {answer:port} }
```

## Aussehen

```toml
[design]
theme = "auto"
accent = "#0d9488"
banner = "assets/banner.png"
style = "express"            # eine einzige Seite statt mehrerer
languages = ["en", "de", "fr"]
```

**Etwas anders formulieren**

```toml
[texts.de]
welcome_text = "Schön, dass du da bist. {name} {version} ist in einer Minute installiert."
```

`installwerk texts de` zeigt alle Texte.

## Bauen

**Die Version aus dem Bauvorgang übernehmen**

```toml
[app]
name = "Acme Notes"
version = "{env:VERSION}"
```

**Auch Pakete für Paketverwaltungen bauen**

```toml
[build]
targets = ["linux-x64", "freebsd-x64"]
formats = ["installer", "deb", "rpm", "pacman", "xbps", "eopkg", "pisi", "gpkg", "slackware", "pkg"]
```

[Welches Paket für wen ist](veroeffentlichen.md#pakete) und wie man es installiert.

**Bei jedem Hochladen auf GitHub bauen**

```yaml
- uses: rWin-exe/installwerk@v1
  env:
    VERSION: 1.4.0
  with:
    project: .
```

**Den fertigen Installer dort auch ausprobieren.** Der Schritt schlägt fehl, wenn nach dem Entfernen etwas übrig bleibt.
Installer für andere Systeme werden übersprungen.

```yaml
- run: installwerk test out/*.run
```

**Auf vielen Computern ohne Fragen installieren**

```sh
Acme-Notes-Setup-1.4.0-windows-x64.exe --silent --scope machine --components "+manual"
```

[Mehr dazu](befehlszeile.md), auch über Dateien mit vorbereiteten Antworten. Firmen mit Windows bevorzugen oft
[MSI-Pakete](msi.md), die Gruppenrichtlinien und ähnliche Werkzeuge verteilen.
