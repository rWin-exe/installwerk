<p align="center"><img src="assets/logo.svg" width="112" alt=""></p>

# Installwerk

**Installer für Windows, macOS und Linux aus einer einzigen, einfachen Datei, gebaut auf jedem der drei
Systeme.**

*[English](README.md)*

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
| Linux seit 2018 | `Installwerk-Setup-…-linux-x64.run` (oder `arm64`), oder das Paket `.deb` oder `.rpm` |

Die Dateien sind noch nicht signiert, deshalb fragen die Systeme vor dem ersten Öffnen nach. Unter Windows
hilft *Weitere Informationen* und *Trotzdem ausführen*, unter macOS *Systemeinstellungen → Datenschutz &
Sicherheit → Dennoch öffnen*. Unter Linux muss die `.run`-Datei erst ausgeführt werden dürfen, das geht in
ihren Eigenschaften oder mit `chmod +x`.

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
für macOS und Pakete im Format `.deb` oder `.rpm`.

<p align="center">
  <img src="docs/images/wizard-light-de.png" width="49%" alt="Auswahl des Installationsordners, helle Darstellung">
  <img src="docs/images/wizard-dark-de.png" width="49%" alt="Auswahl der Komponenten, dunkle Darstellung">
</p>

## Warum noch ein Installer-Werkzeug

- **Für Einsteiger gemacht.** Programmordner auswählen, fertig. Fehler werden erklärt, und die meisten
  sind mit einem Klick behoben.
- **Ein Projekt, drei Systeme.** Alles auf dem Rechner bauen, den du ohnehin hast.
- **Überall zu Hause.** Der Assistent spricht 23 Sprachen und nimmt von selbst die des Computers.
- **Bis zum fertigen Download.** Signaturen mit jedem Zertifikat, Beschreibungen für Paketverwaltungen und
  Updates, die installierte Programme selbst laden, alles mit gewöhnlichem Webspace.
- **Hinterlässt keine Reste.** Jede Änderung wird notiert, bevor sie passiert. Bricht eine Installation
  ab, wird alles zurückgenommen, und die Deinstallation entfernt genau das, was installiert wurde.
- **Klein.** Ein eigenständiges Programm; auf dem Zielrechner muss nichts vorinstalliert sein.
- **Kostenlos.** MIT-Lizenz, keine Bezahlstufen, keine gesperrten Funktionen.

## Dokumente

- [Dein erster Installer](docs/de/anleitung.md) – Schritt für Schritt
- [Rezepte](docs/de/rezepte.md) – Lösungen für häufige Aufgaben, fertig zum Kopieren
- [Referenz der Projektdatei](docs/reference.md) (englisch) – jede Einstellung
- [Veröffentlichen](docs/publishing.md) (englisch) – Formen, Signaturen, Paketverwaltungen und Updates
- [Befehlszeile fertiger Installer](docs/command-line.md) (englisch) – stille Installation und Rückgabewerte
- [Entwurfsentscheidungen](docs/decisions.md) (englisch) – warum die Dinge so sind, wie sie sind
- [Umsetzungsplan](ROADMAP.de.md) – Ziele, Aufbau und Meilensteine
- [Mitmachen](CONTRIBUTING.md) · [Sicherheit](SECURITY.md) · [Änderungen](CHANGELOG.md) (englisch)

## Lizenz

[MIT](LICENSE). Installer, die du mit Installwerk erstellst, gehören dir: Gib sie unter beliebigen
Bedingungen weiter. Der Hinweis, den die Lizenz verlangt, ist für die Laufzeit in deinen Installern nicht
nötig.
