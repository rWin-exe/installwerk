# Dein erster Installer

Du brauchst das fertige Programm: alles, was auf einem anderen Computer liegen muss, in einem Ordner. Der
Quellcode ist nicht nötig.

| Erstellt mit | Der Ordner |
|---|---|
| .NET | das Ergebnis von `dotnet publish -c Release -r win-x64 --self-contained` |
| Electron | die entpackte Anwendung, zum Beispiel `dist/win-unpacked` |
| Flutter | `build/windows/x64/runner/Release` und seine Gegenstücke |
| Go, Rust, C++ | ein Ordner mit dem Programm und den Dateien, die es braucht |
| Java | das Ergebnis von `jpackage --type app-image` |
| Python | was PyInstaller in `dist` ablegt, als Ordner statt als einzelne Datei |
| Qt | der Ordner nach `windeployqt`, `macdeployqt` oder einem ähnlichen Werkzeug |

## Mit dem Studio

1. **Ordner auswählen.** Starte das Studio und wähle den Ordner mit deinem Programm. Der Ordner deines Projekts
   geht auch, denn Installwerk weiß, wo die üblichen Werkzeuge ihre Ergebnisse ablegen. Name, Version,
   Hauptprogramm, Symbol und Lizenz werden ausgefüllt, soweit sie zu finden sind.
2. **Vorschau ansehen.** Rechts siehst du den echten Installer. Klick dich durch, wechsle die Sprache, zur
   dunklen Darstellung oder zu einem anderen System.
3. **Ergänzen, was fehlt.** Was deine Aufmerksamkeit braucht, steht ganz unten. Ein Klick führt an die richtige
   Stelle, und vieles lässt sich mit einem weiteren Klick beheben.
4. **Ausprobieren.** *Testen* baut den Installer für dein eigenes System und startet ihn.
5. **Bauen.** Die fertigen Dateien liegen im Ordner `out`.

<img src="../images/studio-light-de.png" alt="Das Studio: links die Einstellungen, rechts der fertige Installer als Vorschau">

## Mit einem Texteditor

```sh
installwerk new dist
```

sieht sich den Ordner `dist` an, stellt ein paar Fragen und schreibt `installwerk.toml`:

```toml
[app]
id = "acme.acme-notes"
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist"
```

`installwerk check` sucht nach Fehlern, `installwerk build` erstellt den Installer. Editoren, die TOML kennen,
zeigen Vorschläge und Erklärungen, wenn die erste Zeile der Datei so lautet:

```toml
#:schema https://raw.githubusercontent.com/rWin-exe/installwerk/main/schema/installwerk.schema.json
```

Deine Shell kann die Befehle von `installwerk` vervollständigen, und es gibt eine Handbuchseite zu allen:

```sh
installwerk completions bash > ~/.local/share/bash-completion/completions/installwerk
installwerk man > installwerk.1 && man ./installwerk.1
```

## Für mehrere Systeme

Jedes System braucht eigene Programme, aber ein Projekt genügt. Lege sie in einen Ordner je System:

```text
dist/windows/notes.exe
dist/macos/Notes.app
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
targets = ["windows-x64", "macos", "linux-x64", "freebsd-x64"]
```

Alle Installer lassen sich auf demselben Computer bauen. In `main` fehlt die Endung; jedes System findet seine
eigene. Systeme, für die du kein Programm hast, lässt du weg. Was unter FreeBSD anders ist, steht
[auf einer eigenen Seite](freebsd.md).

## Die nächste Version

Ändere `version` und baue noch einmal. Der neue Installer erkennt die alte Version, aktualisiert sie, entfernt
Dateien, die es nicht mehr gibt, und behält die Einstellungen der Benutzer. Ändere dafür nie die `id`.

## Was andere sehen

- Die Sprache ihres Computers, wenn der Installer sie kennt, und hell oder dunkel, wie sie es mögen.
- Normalerweise keine Frage nach Administratorrechten: Installiert wird für die Person, die den Installer
  startet. Mit `scope` lässt sich das ändern.
- Geht etwas schief oder bricht jemand ab, ist danach alles wieder wie vorher.
- Unter Linux und FreeBSD dürfen heruntergeladene Dateien zunächst nicht ausgeführt werden. Erlaubt wird es in den
  Eigenschaften der `.run`-Datei oder mit `chmod +x`. [Pakete](veroeffentlichen.md#pakete) wie `.deb` und `.rpm`
  brauchen das nicht.

Windows und macOS warnen vor Programmen ohne Signatur. Wie du signierst und alles Weitere rund ums
Veröffentlichen steht unter [Veröffentlichen](veroeffentlichen.md).
