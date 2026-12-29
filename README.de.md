<p align="center"><img src="assets/logo.svg" width="112" alt=""></p>

<h1 align="center">Installwerk</h1>

<p align="center">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-6A8B16" />
  &nbsp;
  <img alt="macOS" src="https://img.shields.io/badge/macOS-8C64A1" />
  &nbsp;
  <img alt="Linux" src="https://img.shields.io/badge/Linux-F34B2A" />
  &nbsp;
  <img alt="FreeBSD" src="https://img.shields.io/badge/FreeBSD-C4824A" />
  &nbsp;
  <img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-2A5EA7" />
</p>

<h4 align="center">Baue Installer für Windows, macOS, Linux und FreeBSD aus einer einzigen, einfachen Datei, auf jedem der vier Systeme.</h4>

<p align="center">
  <a href="README.md">English</a> · <strong>Deutsch</strong>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/studio-dark-de.png">
    <img src="docs/images/studio-light-de.png" alt="Installwerk Studio: links die Einstellungen, rechts der fertige Installer als Live-Vorschau">
  </picture>
</p>

## Herunterladen

| System | Datei auf der [Download-Seite](https://github.com/rWin-exe/installwerk/releases/latest) |
|---|---|
| Windows ab Version 10 | `Installwerk-Setup-…-windows-x64.exe`, für Geräte mit ARM-Prozessor `arm64` |
| macOS ab Version 11 | `Installwerk-Setup-…-macos.dmg` |
| Linux seit 2018 | `Installwerk-Setup-…-linux-x64.run` (oder `arm64`), oder eines der Pakete weiter unten |
| FreeBSD ab Version 14 | `Installwerk-Setup-…-freebsd-x64.run` (oder `arm64`), oder das Paket weiter unten |

Die Dateien sind noch nicht signiert, deshalb fragen die Systeme vor dem ersten Öffnen nach. Unter Windows
hilft *Weitere Informationen* und *Trotzdem ausführen*, unter macOS *Systemeinstellungen → Datenschutz &
Sicherheit → Dennoch öffnen*. Unter Linux und FreeBSD muss die `.run`-Datei erst ausgeführt werden dürfen, das
geht in ihren Eigenschaften oder mit `chmod +x`.

Auch für die Paketverwaltung deines Systems gibt es ein Paket:

| System | Datei | Installieren im Ordner mit den Downloads |
|---|---|---|
| Debian, Ubuntu, Linux Mint | `.deb` | `sudo apt install ./installwerk_*.deb` |
| Fedora, Red Hat | `.rpm` | `sudo dnf install ./installwerk-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./installwerk-*.rpm` |
| Arch Linux, Manjaro | `.pkg.tar.zst` | `sudo pacman -U installwerk-*.pkg.tar.zst` |
| Void Linux | `.xbps` | `xbps-rindex -a installwerk-*.xbps`, danach `sudo xbps-install -R . installwerk` |
| Solus | `.eopkg` | `sudo eopkg install installwerk-*.eopkg` |
| PisiLinux | `.pisi` | `sudo pisi install installwerk-*.pisi` |
| Gentoo | `.gpkg.tar` | [drei Befehle](docs/de/veroeffentlichen.md#gentoo) |
| Slackware | `.txz` | als `root`: `upgradepkg --install-new installwerk-*.txz` |
| Alpine Linux | `.apk` | `sudo apk add --allow-untrusted ./installwerk-*.apk` |
| FreeBSD | `.pkg` | als `root`: `pkg install ./installwerk-*.pkg` |

## So funktioniert es

Öffne das Studio und wähle den Ordner mit deinem fertigen Programm. Name, Version, Hauptprogramm und
Symbol werden so weit wie möglich ausgefüllt, und die Vorschau rechts ist der echte Installer: Klick
dich durch, ändere Farben, wechsle Sprache oder System. Danach genügt ein Klick auf *Bauen*.

Alles steht in einer einzigen, lesbaren Datei. Wer lieber einen Texteditor benutzt, schreibt sie von
Hand; das Studio lässt Kommentare und Anordnung, wie sie sind. Ein vollständiges Projekt:

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist/{os}"
```

Ein Befehl macht dasselbe wie der Knopf, zum Beispiel in der automatischen Erstellung:

```sh
installwerk build
```

Heraus kommt ein fertiger Installer für jedes System: ein moderner Assistent in Hell und Dunkel, eine
saubere Deinstallation, Aktualisierung über die alte Version, ein stiller Modus für die Automatisierung
und ein Textmodus für Server. Aus demselben Projekt entstehen auch ein portables Archiv, ein Disk-Image
für macOS, ein [MSI-Paket](docs/de/msi.md) für Firmen und Pakete für Debian, Fedora, Arch Linux, Void Linux, Solus,
PisiLinux, Gentoo, Slackware, Alpine Linux und [FreeBSD](docs/de/freebsd.md).

<p align="center">
  <img src="docs/images/wizard-light-de.png" width="49%" alt="Auswahl des Installationsordners, helle Darstellung">
  <img src="docs/images/wizard-dark-de.png" width="49%" alt="Auswahl der Komponenten, dunkle Darstellung">
</p>

## Warum noch ein Installer-Werkzeug

- **Für Einsteiger gemacht.** Programmordner auswählen, fertig. Fehler werden erklärt, und die meisten
  sind mit einem Klick behoben.
- **Leicht umzuziehen.** `installwerk import` übernimmt Skripte von Inno Setup und NSIS und listet auf, worum du dich
  kümmern musst.
- **Ein Projekt, vier Systeme.** Alles auf dem Rechner bauen, den du ohnehin hast.
- **Überall zu Hause.** Assistent und Studio sprechen 44 Sprachen und nehmen von selbst die des Computers,
  Arabisch, Persisch, Hebräisch und Urdu von rechts nach links mit gespiegeltem Fenster.
- **Bis zum fertigen Download.** Signaturen mit jedem Zertifikat, Beschreibungen für Paketverwaltungen und
  Updates, die installierte Programme selbst laden, alles mit gewöhnlichem Webspace.
- **Hinterlässt keine Reste.** Jede Änderung wird notiert, bevor sie passiert. Bricht eine Installation
  ab, wird alles zurückgenommen, und die Deinstallation entfernt genau das, was installiert wurde.
  `installwerk test` beweist es für deinen Installer.
- **Klein.** Ein eigenständiges Programm; auf dem Zielrechner muss nichts vorinstalliert sein.
- **Kostenlos.** MIT-Lizenz, keine Bezahlstufen, keine gesperrten Funktionen.

## Dokumente

- [Dein erster Installer](docs/de/anleitung.md) – Schritt für Schritt
- [Umzug von Inno Setup oder NSIS](docs/de/umzug.md) – aus einem vorhandenen Skript wird ein Projekt
- [Rezepte](docs/de/rezepte.md) – Lösungen für häufige Aufgaben, fertig zum Kopieren
- [FreeBSD](docs/de/freebsd.md) – was dort anders ist
- [Referenz der Projektdatei](docs/de/referenz.md) – jede Einstellung
- [Veröffentlichen](docs/de/veroeffentlichen.md) – Formen, Signaturen, Paketverwaltungen und Updates
- [Befehlszeile fertiger Installer](docs/de/befehlszeile.md) – stille Installation und Rückgabewerte
- [Entwurfsentscheidungen](docs/de/entscheidungen.md) – warum die Dinge so sind, wie sie sind
- [Umsetzungsplan](ROADMAP.de.md) – Ziele, Aufbau und Meilensteine
- [Mitmachen](CONTRIBUTING.md) · [Sicherheit](SECURITY.md) · [Änderungen](CHANGELOG.md) (englisch)

## Lizenz

[MIT](LICENSE). Installer, die du mit Installwerk erstellst, gehören dir: Gib sie unter beliebigen
Bedingungen weiter. Der Hinweis, den die Lizenz verlangt, ist für die Laufzeit in deinen Installern nicht
nötig.
