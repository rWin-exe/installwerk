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

Wenn du schon ein Skript für Inno Setup oder NSIS hast, macht `installwerk import setup.iss` daraus ein Projekt:
[Umzug](umzug.md) erklärt, was dich erwartet.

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

## Bevor du veröffentlichst

```sh
installwerk test out/Acme-Notes-Setup-1.4.0-linux-x64.run --from Acme-Notes-Setup-1.3.0-linux-x64.run
```

probiert den fertigen Installer aus: Er installiert das Programm, installiert es noch einmal, aktualisiert es von der
älteren Version und entfernt es wieder. Danach sagt der Befehl, was übrig geblieben ist, zum Beispiel weil einem Befehl
das `undo` fehlt, und ob die Einstellungen der Benutzer die Aktualisierung überstanden haben. Ohne `--from` entfällt die
Aktualisierung.

Unter macOS, Linux und FreeBSD wird ein Programm für eine einzelne Person in einem eigenen persönlichen Ordner
ausprobiert. Windows kennt so etwas nicht, und ein Programm für alle oder mit einem Hintergrunddienst gehört dem ganzen
Computer; dort wird also wirklich installiert. Der Versuch beginnt gar nicht erst, wenn das Programm schon installiert ist
oder Dateien von ihm vorhanden sind. Am besten passt er in die [automatischen Abläufe](rezepte.md#bauen), wo jeder
Computer neu ist.

Stellt der Installer Fragen, beantwortest du sie [wie gewohnt](befehlszeile.md) am Ende, hinter zwei Bindestrichen:

```sh
installwerk test out/Acme-Notes-Setup-1.4.0-linux-x64.run -- --answer port=8080
```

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
