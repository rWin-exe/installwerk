# Umzug von Inno Setup oder NSIS

```sh
installwerk import setup.iss
```

liest das Skript, `.iss` oder `.nsi`, und schreibt `installwerk.toml` daneben. Das Skript bleibt, wie es ist. Danach steht
da, um welche Teile des Skripts du dich kümmern musst, jeweils mit Zeile. Dieselbe Liste steht am Ende der Projektdatei.

Im Studio öffnest du das Skript wie ein Projekt oder ziehst es ins Fenster. Es zeigt die Liste und schreibt die
Projektdatei, sobald du speicherst.

## Was übernommen wird

| Im Skript | Im Projekt |
|---|---|
| Name, Version, Herausgeber, Adressen, Lizenz und Symbol | `[app]` |
| Ordner, und wer das Programm bekommt | `[install]` |
| Dateien mit Mustern und Ausnahmen; solche, die nicht ersetzt werden dürfen | `[[files]]`, mit `keep` |
| Komponenten oder Abschnitte | `[[components]]` |
| Aufgaben (Tasks) | `[[options]]`; nach Verknüpfungen fragt Installwerk selbst, in jeder Sprache |
| Verknüpfungen, auch solche, die mit dem Computer starten | `[shortcuts]` |
| Werte in der Registry für Dateitypen und Links | `[[file_types]]` und `[[links]]` |
| Suchpfad und Variablen | `[environment]` |
| Alle anderen Werte in der Registry | `[[registry]]` |
| Programme, die ausgeführt werden, zusammen mit ihrem Gegenstück beim Entfernen | `[[commands]]` mit `undo` |
| `sc create` | `[[services]]` |
| Installer von .NET, Visual C++ und WebView2 | `requirements.software` |
| Sprachen und Texte in diesen Sprachen | `design.languages` und Texte wie `{ en = "Manual", de = "Handbuch" }` |

Definitionen, eingebundene Dateien, Makros und Bedingungen werden verfolgt. Aus vielen Zeilen wird oft eine: Fünf Werte in
der Registry sind ein einziger Dateityp.

## Was dir bleibt

Code kann alles Mögliche tun, deshalb rät der Umzug nicht, wofür er da ist. Diese Einstellungen leisten meist dasselbe:

| Im Skript | Im Projekt |
|---|---|
| Prüfungen, bevor etwas installiert wird | `[requirements]` und `[[software]]` |
| Seiten mit Fragen | `[[pages]]` |
| Schritte nach dem Kopieren der Dateien | `[[commands]]` |
| Löschen, was das Programm angelegt hat | `undo` in `[[commands]]`; die [Rezepte](rezepte.md#einbindung-ins-system) zeigen, wie |

Manche Bedingungen lassen sich erst beim Installieren prüfen, zum Beispiel, ob es eine Datei gibt. Dateien, Verknüpfungen
und Werte, die davon abhängen, werden ohne die Bedingung übernommen, Befehle weggelassen. Beides steht auf der Liste.

## Werte von außen

Viele Skripte bekommen ihre Version auf der Befehlszeile, zum Beispiel mit `/DVersion=1.2`. Das Projekt liest dann beim
Bauen die Umgebungsvariable mit demselben Namen, was gut zu automatischen Builds passt: `version = "{env:Version}"`. Wenn du
lieber einen festen Wert möchtest, gib ihn beim Umzug an:

```sh
installwerk import setup.iss --define Version=1.2 --force
```

`--force` ersetzt die Projektdatei des letzten Versuchs.

## Wer das Programm schon hat

Für Windows sind der alte und der neue Installer zwei verschiedene Programme. Ohne Weiteres stünden beide in der Liste der
installierten Programme. Deshalb endet die Projektdatei mit einem Befehl, der die alte Version zuerst entfernt. Er ist nur ein
Vorschlag, denn er löscht auch Dateien neben dem Programm, die der alte Installer kennt, zum Beispiel Einstellungen.
Entferne die `#`-Zeichen, wenn das in Ordnung ist, und probiere ihn aus, bevor du veröffentlichst.

## Was danach anders ist

- Installer brauchen Windows 10 oder neuer mit 64 Bit. Programme mit 32 Bit funktionieren weiter, landen aber ebenfalls in
  `C:\Program Files`.
- Die letzte Seite bietet an, das Hauptprogramm zu starten, und sonst nichts.
- Beim Entfernen verschwindet jeder geschriebene Wert aus der Registry, und nichts, was nicht installiert wurde.

Danach sucht `installwerk check` nach Fehlern, `installwerk build` erstellt den Installer, und
[`installwerk test`](anleitung.md#bevor-du-veröffentlichst) findet auf einem Windows-Rechner heraus, ob er etwas zurücklässt.
Sobald es Dateien für andere Systeme gibt, baut dasselbe Projekt auch deren Installer.
