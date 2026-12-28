# FreeBSD

FreeBSD ist für Installwerk ein eigenes System, genau wie Windows, macOS und Linux: Du kannst damit arbeiten, und du
kannst von jedem anderen System aus dafür bauen. Es läuft ab FreeBSD 14, auf Intel- und AMD-Prozessoren (`x64`) und auf
ARM-Prozessoren (`arm64`).

## Installwerk installieren

Entweder als Paket, als `root`:

```sh
pkg install ./installwerk-1.2.0-freebsd-x64.pkg
```

Oder mit dem Installer, der keine Administratorrechte braucht:

```sh
chmod +x Installwerk-Setup-1.2.0-freebsd-x64.run
./Installwerk-Setup-1.2.0-freebsd-x64.run
```

Danach findest du *Installwerk* im Menü deines Desktops und den Befehl `installwerk` im Terminal.

## Für FreeBSD bauen

Programme für Linux sind keine Programme für FreeBSD, deshalb gibt es einen eigenen Ordner:

```text
dist/linux/notes
dist/freebsd/notes
```

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
main = "notes"

[[files]]
from = "dist/{os}"

[build]
targets = ["linux-x64", "freebsd-x64", "freebsd-arm64"]
formats = ["installer", "portable", "pkg"]
```

Aus `{os}` wird `freebsd`. Überall, wo sich etwas je nach System unterscheidet, hat auch `freebsd` seinen Platz, zum
Beispiel `main = { linux = "bin/notes", freebsd = "notes" }` oder `only = "freebsd"`. Nichts, was für Linux gedacht ist,
landet auf FreeBSD. Bei einem neuen Projekt erkennen das Studio und `installwerk new` die Programme und tragen die
richtigen Systeme ein.

| Form | Was andere bekommen |
|---|---|
| `installer` | `Acme-Notes-Setup-1.4.0-freebsd-x64.run`, eine einzige Datei mit demselben Assistenten wie überall |
| `portable` | Ein Archiv, das nur entpackt werden muss |
| `pkg` | `acme-notes-1.4.0-freebsd-x64.pkg`, ein Paket für die Paketverwaltung. macOS benutzt dieselbe Endung für etwas anderes |

Lässt sich dein Programm von einem anderen System aus für FreeBSD bauen, kann alles auf einem Computer bleiben. Go und
Rust können das, zum Beispiel mit `GOOS=freebsd GOARCH=amd64 go build`.

## Wo was landet

Unter FreeBSD liegt alles, was nicht zum System selbst gehört, in `/usr/local`:

| Platzhalter | Für eine Person | Für alle und in Paketen |
|---|---|---|
| `{programs}` | `~/.local/opt` | `/usr/local/lib` |
| `{config}` | `~/.config` | `/usr/local/etc` |
| `{data}` | `~/.local/share` | `/var/db` |
| `{bin}` | `~/.local/bin` | `/usr/local/bin` |

Einträge im Menü, Symbole, Dateitypen und Links funktionieren wie unter Linux, denn die Desktops sind dieselben.

## Administratorrechte

FreeBSD bringt kein `sudo` mit. Für eine Installation für alle nimmt der Installer, was er findet: im Fenster den Dialog
des Desktops (`pkexec` aus dem Paket `polkit`), im Terminal `sudo` oder `doas`. Gibt es nichts davon, starte den
Installer als `root`.

## Hintergrunddienste

```toml
[install]
scope = "machine"

[[services]]
name = "acme-sync"
label = "Acme-Abgleich"
program = "sync"
```

FreeBSD kennt keine Dienste für einzelne Benutzer, deshalb ist `scope = "machine"` nötig. Der Dienst bekommt ein Skript
in `/usr/local/etc/rc.d` und einen Eintrag in `/etc/rc.conf` und lässt sich steuern wie alle anderen:

```sh
service acme-sync status
service acme-sync restart
```

Dein Programm läuft einfach im Vordergrund. Endet es, wird es nach einer Sekunde neu gestartet, und was es ausgibt,
steht in `/var/log/daemon.log` oder `/var/log/messages`.

## Was Paket und Installer unterscheidet

- **Dienste:** Der Installer startet sie sofort. `pkg` beendet alles, was ein Paket gestartet hat. Ein Paket sorgt
  deshalb nur dafür, dass sie mit dem Computer starten, und sagt, wie man sie gleich startet.
- **Einstellungen** (`keep = true`): `pkg` würde geänderte Dateien zusammen mit dem Programm löschen. Deshalb enthalten
  Pakete sie als `settings.ini.sample`, wie unter FreeBSD üblich, und legen daraus `settings.ini` an. Beim Aktualisieren
  und Entfernen wird diese Datei nur angefasst, wenn niemand sie geändert hat.
- **Bibliotheken:** `pkg install ./datei.pkg` installiert auch die Pakete mit den Bibliotheken, die deine Programme
  brauchen, `pkg add` nicht. Weitere Pakete nennst du im Projekt:

  ```toml
  [requirements]
  pkg = ["ffmpeg"]
  ```

- **Befehle:** `pkg add` verrät einem Paket nicht, dass es eine andere Version ersetzt. Befehle mit `on` halten das
  dann für eine neue Installation. Bei `pkg install` stimmt es.
- **Updates:** Installierte Programme können sich [selbst aktualisieren](veroeffentlichen.md#aktualisierungen), wenn sie
  mit dem Installer installiert wurden. Pakete ersetzt man mit `pkg`.

## Älteste Version

Installwerk erkennt an deinem Programm, welche Version von FreeBSD es braucht. Stimmt das nicht, nenne sie:

```toml
[requirements]
freebsd = "14.2"
```

Installer enthalten ein kleines Programm von Installwerk, das FreeBSD 14 braucht.
