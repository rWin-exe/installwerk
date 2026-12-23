<p align="center"><img src="assets/logo.svg" width="112" alt=""></p>

# Installwerk

**Installer für Windows, macOS und Linux aus einer einzigen, einfachen Datei, gebaut auf jedem der drei
Systeme.**

*[English](README.md)*

<p align="center">
  <img src="docs/images/wizard-light-de.png" width="49%" alt="Auswahl des Installationsordners, helle Darstellung">
  <img src="docs/images/wizard-dark-de.png" width="49%" alt="Auswahl der Komponenten, dunkle Darstellung">
</p>

> **Stand: frühe Entwicklung.** Installer für Windows und Linux funktionieren bereits. Der visuelle
> Editor und viele Funktionen fehlen noch, und es gibt noch keine Version zum Herunterladen. Der
> [Umsetzungsplan](ROADMAP.de.md) zeigt, was fertig ist und was als Nächstes kommt.

## So funktioniert es

Ein vollständiges Projekt:

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist/{os}"
```

Ein Befehl oder ein Klick im visuellen Editor:

```sh
installwerk build
```

Heraus kommt ein fertiger Installer für jedes System: ein moderner Assistent in Hell und Dunkel, eine
saubere Deinstallation, Aktualisierung über die alte Version, ein stiller Modus für die Automatisierung
und ein Textmodus für Server.

## Warum noch ein Installer-Werkzeug

- **Für Einsteiger gemacht.** Programmordner auswählen, vier Fragen beantworten.
- **Ein Projekt, drei Systeme.** Alles auf dem Rechner bauen, den du ohnehin hast.
- **Hinterlässt keine Reste.** Jede Änderung wird notiert, bevor sie passiert. Bricht eine Installation
  ab, wird alles zurückgenommen, und die Deinstallation entfernt genau das, was installiert wurde.
- **Klein.** Ein eigenständiges Programm; auf dem Zielrechner muss nichts vorinstalliert sein.
- **Kostenlos.** MIT-Lizenz, keine Bezahlstufen, keine gesperrten Funktionen.

## Dokumente

- [Umsetzungsplan](ROADMAP.de.md) – Ziele, Aufbau und Meilensteine
- [Referenz der Projektdatei](docs/reference.md) (englisch) – jede Einstellung
- [Befehlszeile fertiger Installer](docs/command-line.md) (englisch) – stille Installation und Rückgabewerte
- [Entwurfsentscheidungen](docs/decisions.md) (englisch) – warum die Dinge so sind, wie sie sind
- [Mitmachen](CONTRIBUTING.md) · [Sicherheit](SECURITY.md) · [Änderungen](CHANGELOG.md) (englisch)

## Lizenz

[MIT](LICENSE). Installer, die du mit Installwerk erstellst, gehören dir: Gib sie unter beliebigen
Bedingungen weiter. Der Hinweis, den die Lizenz verlangt, ist für die Laufzeit in deinen Installern nicht
nötig.
