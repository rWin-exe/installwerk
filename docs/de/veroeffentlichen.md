# Veröffentlichen

Wie die fertigen Dateien zu den Menschen kommen: welche Formen es gibt, wie man sie signiert, wie
Paketverwaltungen von ihnen erfahren und wie installierte Programme sich selbst aktualisieren. Alles lässt sich
auch im Studio einstellen, im Bereich *Bauen*.

## Was bauen

```toml
[build]
targets = ["windows-x64", "macos", "linux-x64", "freebsd-x64"]
formats = ["installer", "portable", "dmg", "deb", "rpm", "pacman", "pkg"]
```

| Form | Für | Was es ist |
|---|---|---|
| `installer` | alle | Der Installer mit seinem Assistenten: `.exe`, `.zip` mit einer Anwendung für macOS, `.run` |
| `portable` | alle | Ein Archiv, das nur ausgepackt werden muss |
| `dmg` | macOS | Ein Disk-Image. Eine Anwendung wird in den Ordner aller Anwendungen gezogen; wenn mehr einzurichten ist, enthält das Image den Installer |
| `msi` | Windows | Ein Paket, mit dem Firmen Programme auf viele Computer verteilen, siehe [MSI-Pakete](msi.md) |
| `deb`, `rpm`, `pacman`, `xbps`, `eopkg`, `pisi`, `gpkg`, `slackware`, `apk` | Linux | Pakete für die Paketverwaltungen der Distributionen, siehe unten |
| `pkg` | FreeBSD | Ein Paket für die Paketverwaltung von [FreeBSD](freebsd.md) |

Jede Form kann auf jedem System gebaut werden. Formen, die ein System nicht kennt, werden für es weggelassen.

### Pakete

Ein Paket lässt die Paketverwaltung des Systems dein Programm installieren, aktualisieren und entfernen. Dabei kann
niemand etwas gefragt werden, deshalb gelten deine Vorgaben: die ausgewählten Komponenten, die angehakten Optionen
und die Standardantworten. Dasselbe gilt für [MSI-Pakete](msi.md) unter Windows, die eine eigene Seite haben.

| Form | Paket für | Wie man es installiert |
|---|---|---|
| `deb` | Debian, Ubuntu, Linux Mint | `sudo apt install ./DATEI` |
| `rpm` | Fedora, Red Hat | `sudo dnf install ./DATEI` |
| | openSUSE | `sudo zypper install --allow-unsigned-rpm ./DATEI` |
| `pacman` | Arch Linux, Manjaro | `sudo pacman -U DATEI` |
| `xbps` | Void Linux | `xbps-rindex -a DATEI`, danach `sudo xbps-install -R . NAME` |
| `eopkg` | Solus | `sudo eopkg install DATEI` |
| `pisi` | PisiLinux | `sudo pisi install DATEI` |
| `gpkg` | Gentoo | [drei Befehle](#gentoo) |
| `slackware` | Slackware | als `root`: `upgradepkg --install-new DATEI` |
| `apk` | Alpine Linux | `sudo apk add --allow-untrusted ./DATEI` |
| `pkg` | FreeBSD | als `root`: `pkg install ./DATEI` |

Void Linux installiert nur aus Sammlungen von Paketen; der erste Befehl macht den Ordner mit der Datei zu einer
solchen.

**Bibliotheken.** Die Pakete, die die Bibliotheken deiner Programme enthalten, werden automatisch gefunden. Für
Debian, Arch Linux, Void Linux, Solus, PisiLinux und Gentoo muss Installwerk den Namen jedes Pakets kennen.
`installwerk check` sagt, wenn eines fehlt. Nenne es dann im Projekt, zusammen mit allem anderen, was dein Programm
braucht:

```toml
[requirements]
deb = ["ffmpeg"]
rpm = ["ffmpeg >= 6"]
pacman = ["ffmpeg"]
```

Fedora und openSUSE bekommen dieselbe Datei, aber manche Pakete heißen dort verschieden. Eine solche Auswahl steht in
Klammern: `rpm = ["(python3-pillow or python3-Pillow)"]`. Für Debian heißt es `deb = ["pkexec | policykit-1"]`.

**Versionen.** `2.0.0-beta.1` ist für jede Paketverwaltung älter als `2.0.0`. Manche erlauben einen solchen Namen
nicht, deshalb wird er in ihren Paketen anders geschrieben, zum Beispiel `2.0.0_beta1`.

**Befehle.** `on = "install"` und `on = "upgrade"` wirken auch in Paketen. Die Paketverwaltungen von Fedora, openSUSE
und FreeBSD verraten nicht, ob dieselbe Version noch einmal installiert wird, deshalb zählt das dort als Aktualisierung.
PisiLinux und Slackware führen Befehle nur aus, wenn die Dateien da sind: `moment = "before"` gibt es dort nicht, und
bei `undo` ist dein eigenes Programm schon weg.

**Alpine Linux** hat eine andere C-Bibliothek als alle anderen Distributionen. Programme, die anderswo gebaut
wurden, starten dort nicht, und ebenso wenig der Installer. Ob dich das betrifft, hängt von deinem Programm ab:

- Eine einzelne Datei ohne Bibliotheken läuft überall. Go erzeugt sie mit `CGO_ENABLED=0`, Rust mit dem Ziel
  `x86_64-unknown-linux-musl`. Füge einfach `apk` zu den Formen hinzu.
- Alles andere muss auch unter Alpine Linux gebaut werden. Diese Programme bekommen einen eigenen Ordner und die
  Pakete einen zweiten Schritt:

  ```toml
  [[files]]
  from = "dist/{env:SYSTEM}"
  ```

  ```sh
  SYSTEM=linux installwerk build --target linux-x64 --format installer --format deb --format rpm
  SYSTEM=alpine installwerk build --target linux-x64 --format apk
  ```

**Solus** und **PisiLinux** gibt es nur für Intel- und AMD-Prozessoren. Pakete für Solus können keine `[[commands]]`
ausführen. Aus demselben Grund starten und enden Dienste dort zusammen mit dem Computer und nicht gleich nach dem
Installieren oder Entfernen des Pakets.

**Slackware** installiert genau das, was man ihm sagt, und nichts weiter. Deshalb sucht das Paket nach allem, was dein
Programm braucht, und nennt, was fehlt.

#### Gentoo

Gentoo installiert Pakete nur aus einem bestimmten Ordner. `NAME` ist der Name am Anfang der Datei:

```sh
sudo install -Dt /var/cache/binpkgs/app-misc/NAME DATEI
sudo emaint binhost --fix
sudo emerge --usepkg app-misc/NAME
```

Auch der Name der Datei ist vorgeschrieben, und für den Prozessor ist darin kein Platz: Er endet für Intel- und
AMD-Prozessoren auf `-1` und für ARM auf `-2`. Beim Aktualisieren des Systems erwähnt Gentoo, dass es für dein Paket
kein Rezept hat. Das ist nur ein Hinweis.

## Signaturen

Windows und macOS warnen vor Programmen, die niemand signiert hat. Installwerk ruft für jede Datei, die es braucht,
das Signierprogramm auf, das du ohnehin benutzt. `{file}` steht für die Datei, `{env:NAME}` für eine Variable, damit
Passwörter nie ins Projekt geraten.

```toml
[signing]
windows = 'signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 "{file}"'
macos = './sign.sh "{file}"'
linux = 'gpg --batch --yes --detach-sign "{file}"'
```

Unter Windows bekommt der Deinstaller eine eigene Signatur. `installwerk build --unsigned` lässt alle Signaturen
weg, zum Beispiel zum Ausprobieren.

Mehrere Schritte gehören in ein eigenes Skript. Für macOS ist das meist das Signieren und die Prüfung durch Apple:

```sh
#!/bin/sh
set -e
codesign --force --options runtime --timestamp --sign "Developer ID Application: Acme" "$1"
case "$1" in
  *.app) ditto -c -k --keepParent "$1" "$1.zip"; upload="$1.zip" ;;
  *) upload="$1" ;;
esac
xcrun notarytool submit "$upload" --keychain-profile acme --wait
xcrun stapler staple "$1"
rm -f "$1.zip"
```

Es gibt freie Programme, die auch auf anderen Systemen für Windows und macOS signieren; sie passen an dieselbe
Stelle.

## Paketverwaltungen

```toml
[publish]
url = "https://acme.example/downloads"
managers = ["winget", "homebrew", "scoop"]
```

`url` ist der Ordner, in den du die fertigen Dateien hochlädst. Für jede Paketverwaltung wird eine Beschreibung in
einen gleichnamigen Ordner daneben geschrieben. Sie enthält die Adressen und Prüfsummen; sie muss nur noch bei der
Sammlung der Paketverwaltung eingereicht werden.

Ein Ordner für jede Version ist ebenfalls möglich: `https://acme.example/downloads/{version}`.

## Aktualisierungen

Installierte Programme können nach neuen Versionen suchen, sie laden und installieren. Alles, was sie brauchen, ist
Webspace für gewöhnliche Dateien.

1. **Einschalten.**

   ```toml
   [publish]
   url = "https://acme.example/downloads"
   updates = "daily"
   news = "news.txt"
   ```

   Mit `daily` läuft die Suche einmal am Tag nach dem Anmelden. Die Leute werden nur belästigt, wenn es etwas Neues
   gibt, und können das beim Installieren abschalten. Mit `manual` starten nur dein Programm oder die Leute selbst
   die Suche.

2. **Einen Schlüssel anlegen.** `installwerk key` macht das einmal für jedes Projekt. Die öffentliche Hälfte kommt
   ins Projekt, die geheime bleibt auf deinem Computer.

3. **Eine Kopie des Schlüssels aufbewahren** an einem sicheren Ort: `installwerk key --export "notes key.txt"`.
   Ohne die geheime Hälfte lassen sich installierte Programme nicht mehr aktualisieren. Auf einem anderen Computer
   übernimmt `installwerk key --import` sie; für automatische Builds schreibe ihren Inhalt in die Variable
   `INSTALLWERK_KEY`.

4. **Bauen und hochladen.** Neben den Installern liegt eine Datei, die auf `.update.json` endet. Lade sie zusammen
   mit ihnen hoch, am besten als letzte.

Die Datei ist signiert und enthält die Prüfsumme jedes Installers. So kann niemand sonst ein Update veröffentlichen,
auch nicht jemand, der den Webserver übernommen hat.

### Downloadseiten von GitHub

Die Adresse einer Veröffentlichung enthält ihre Version, installierte Programme brauchen aber eine Adresse, die
bleibt. Für GitHub kennt Installwerk sie:

```toml
url = "https://github.com/acme/notes/releases/download/v{version}"
```

Hänge die Datei mit der Endung `.update.json` wie alle anderen an die Veröffentlichung. Anderswo nennst du die
Adresse mit `feed`.

### Aus dem eigenen Programm fragen

Der Deinstaller übernimmt die Aktualisierungen, weil er immer da ist. Sein Ort steht als `{updater}` zur Verfügung,
zum Beispiel in einer kleinen Datei neben deinem Programm. In Paketen gibt es kein solches Programm, denn sie werden
vom System oder von der Firma aktualisiert. Dort bleibt `{updater}` unverändert in der Datei stehen:

```toml
[[files]]
from = "updater.txt"    # enthält nur {updater}
fill = true
```

| Aufruf | Was passiert |
|---|---|
| `--offer-update` | Sucht still, höchstens einmal am Tag, und öffnet ein Fenster, wenn es etwas Neues gibt |
| `--update` | Öffnet das Fenster für Aktualisierungen, für einen Menüeintrag wie *Nach Aktualisierungen suchen* |
| `--check-update` | Rückgabewert 11 und eine Zeile wie `{"version":"2.0","news":"…"}`, wenn es etwas Neues gibt, sonst 0 |
| `--update --silent` | Aktualisiert ohne jedes Fenster |

```python
# Python
updater = pathlib.Path(__file__).with_name("updater.txt").read_text().strip()
subprocess.Popen([updater, "--offer-update"])
```

```csharp
// C#
var updater = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "updater.txt")).Trim();
Process.Start(updater, "--offer-update");
```

Pakete für Paketverwaltungen haben keinen Updater, weil die Paketverwaltung ihre Arbeit macht. Archive haben auch
keinen, denn dabei wurde nichts installiert.
