# Referenz der Projektdatei

*Aus dem Quellcode erzeugt; Änderungen gehören in `crates/builder/src/project.rs`.*

Eine Projektdatei heißt `installwerk.toml`. Nötig sind nur `[app]` mit Name und Version und ein
Abschnitt `[[files]]`.

## `[app]`

Dein Programm.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `id` | Dauerhafte ID wie `com.example.notes`. Sie verbindet neue Versionen mit installierten, ändere sie also nach der ersten Veröffentlichung nie mehr. |  |
| `name` | Name des Programms, wie man ihn sieht. | **erforderlich** |
| `version` | Versionsnummer, zum Beispiel `1.4.0`. Mit `{env:NAME}` kommt sie aus einer Umgebungsvariable. | **erforderlich** |
| `publisher` | Person oder Firma, die das Programm herausgibt. |  |
| `description` | Ein Satz, der sagt, was das Programm macht. |  |
| `website` | Adresse der Webseite. |  |
| `support` | Adresse, unter der man Hilfe bekommt. |  |
| `copyright` | Copyright-Vermerk, zum Beispiel `© 2026 Beispiel GmbH`. |  |
| `main` | Das Programm, das über das Menü gestartet wird. Endungen wie `.exe` oder `.app` werden von selbst gefunden. Der Pfad ist relativ zum Installationsordner. |  |
| `icon` | Symbol als PNG- oder ICO-Datei, quadratisch, am besten 1024 × 1024 Pixel. |  |
| `license` | Textdatei mit Lizenzbedingungen, denen man zustimmen muss. Eine Datei oder eine je Sprache: `{ en = "license.en.txt", de = "license.de.txt" }`. |  |

## `[install]`

Wie und wohin das Programm installiert wird.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `scope` | Wer das Programm bekommt.<br>`user`: Nur für den aktuellen Benutzer. Braucht keine Administratorrechte.<br>`machine`: Für alle, die den Computer benutzen. Braucht Administratorrechte.<br>`ask`: Lässt jeden selbst entscheiden. | `"user"` |
| `folder` | Installationsordner. Ohne Angabe gelten die Gepflogenheiten des Systems. |  |
| `ask_folder` | Lässt einen anderen Ordner zu. | `true` |
| `allow_downgrade` | Erlaubt es, eine neuere Version durch eine ältere zu ersetzen. | `false` |

## `[[files]]`

Die Dateien, die installiert werden.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `from` | Ein Ordner (sein Inhalt wird installiert), eine einzelne Datei oder ein Muster wie `docs/**/*.pdf`. `{os}`, `{arch}` und `{target}` stehen für das System, für das gebaut wird. Die Projektdatei und der Ordner mit den fertigen Installern bleiben automatisch außen vor. | **erforderlich** |
| `to` | Ordner auf dem Zielcomputer. | `"{app}"` |
| `exclude` | Dateien, die nicht mitkommen, zum Beispiel `*.pdb` oder `logs/**`. Eine Liste: `["*.pdb", "logs/**"]`. Ein Name allein gilt in jedem Ordner, `./logs` nur ganz oben. |  |
| `rename` | Installiert die Datei unter einem anderen Namen. Nur möglich, wenn `from` eine einzelne Datei ist. |  |
| `keep` | Einstellungen, die dem Benutzer gehören: Sie werden einmal installiert und nie ungefragt überschrieben oder entfernt. | `false` |
| `executable` | Kennzeichnet die Datei unter macOS, Linux und FreeBSD als Programm. Meist wird das von selbst erkannt. |  |
| `fill` | Ersetzt Platzhalter wie `{app}` oder `{answer:port}` innerhalb der Datei, zum Beispiel in einer Konfigurationsdatei. | `false` |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[components]]`

Teile des Programms, die man weglassen kann.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `id` | Kurzname für die Projektdatei, zum Beispiel `docs`. | **erforderlich** |
| `name` | Name, der im Installer steht. | **erforderlich** |
| `description` | Ein Text für alle oder einer je Sprache: `{ en = "Notes", de = "Notizen" }`. |  |
| `required` | Wird immer installiert; man sieht sie, kann sie aber nicht abwählen. | `false` |
| `selected` | Ob am Anfang ein Haken gesetzt ist. | `true` |

## `[[options]]`

Zusätzliche Ja/Nein-Fragen.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `id` | Kurzname für die Projektdatei, zum Beispiel `examples`. | **erforderlich** |
| `label` | Der Text neben dem Kästchen. | **erforderlich** |
| `selected` | Ob am Anfang ein Haken gesetzt ist. | `false` |

## `[shortcuts]`

Von wo aus das Hauptprogramm gestartet werden kann.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `menu` | Eintrag im Startmenü oder in der Programmliste. | `true` |
| `desktop` | Symbol auf dem Desktop. | `"optional"` |
| `autostart` | Startet zusammen mit dem Computer. | `false` |

### `[[shortcuts.extra]]`

Weitere Verknüpfungen, zum Beispiel zu einem Handbuch oder einem zweiten Programm.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `name` | Der Text unter dem Symbol. | **erforderlich** |
| `target` | Die Datei, die geöffnet wird, vom Installationsordner aus gesehen. | **erforderlich** |
| `args` | Argumente, die das Programm bekommt. |  |
| `menu` | Eintrag im Startmenü oder in der Programmliste. | `true` |
| `desktop` | Symbol auf dem Desktop. | `false` |
| `autostart` | Startet zusammen mit dem Computer. | `false` |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[file_types]]`

Dateien, die mit deinem Programm geöffnet werden. Unter macOS werden sie in die Info.plist des Anwendungs-Bundles geschrieben.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `extension` | Endung ohne den Punkt, zum Beispiel `note`. | **erforderlich** |
| `name` | Beschreibung, zum Beispiel `Acme-Notiz`. | **erforderlich** |
| `open_with` | Das Programm, das die Dateien öffnet. Ohne Angabe ist es das Hauptprogramm. |  |
| `mime` | Technischer Name des Typs, zum Beispiel `application/x-acme-note`. Nur nötig, wenn es einen offiziellen gibt. |  |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[links]]`

Links, die dein Programm öffnen, zum Beispiel `acme-notes://…`. Unter macOS werden sie in die Info.plist des Anwendungs-Bundles geschrieben.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `scheme` | Der Teil vor dem Doppelpunkt, zum Beispiel `acme-notes`. | **erforderlich** |
| `open_with` | Das Programm, das die Links öffnet. Ohne Angabe ist es das Hauptprogramm. |  |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[environment]`

Terminal-Befehle und Umgebungsvariablen.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `commands` | Programme, die man im Terminal über ihren Namen starten kann. Zum Beispiel `["notes"]`. |  |
| `variables` | Variablen des Systems, die andere Programme lesen können. Zum Beispiel `{ ACME_HOME = "{app}" }`. |  |

## `[[registry]]`

Werte in der Windows-Registry. Dein Programm braucht das nur für Dinge, die andere dort nachschlagen.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `key` | Der Schlüssel, zum Beispiel `Software\Acme\Notes`. Er gehört dem Benutzer oder dem Computer, je nachdem, für wen das Programm installiert wird. Beginne mit `HKCU\` oder `HKLM\`, um das selbst zu bestimmen. In Anführungszeichen muss jeder Backslash doppelt geschrieben werden. | **erforderlich** |
| `name` | Name des Werts. Ohne Namen ist es der Standardwert des Schlüssels. |  |
| `value` | Ein Text, eine Zahl oder eine Liste von Texten. | **erforderlich** |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[services]]`

Programme, die im Hintergrund laufen, auch wenn niemand angemeldet ist.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `name` | Technischer Name ohne Leerzeichen, zum Beispiel `acme-sync`. | **erforderlich** |
| `label` | Name, den man zu sehen bekommt. Ohne Angabe ist es der technische Name. |  |
| `description` | Ein Satz, der sagt, was er macht. |  |
| `program` | Das Programm, vom Installationsordner aus gesehen. | **erforderlich** |
| `args` | Argumente, die das Programm bekommt. |  |
| `start` | Wann er startet.<br>`automatic`: Direkt nach der Installation und danach mit dem Computer.<br>`manual`: Nur wenn ihn jemand startet. | `"automatic"` |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[commands]]`

Programme, die während der Installation laufen, für alles, was keinen eigenen Abschnitt hat.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `run` | Eines deiner Programme oder ein Programm des Systems wie `systemctl`. | **erforderlich** |
| `args` | Argumente, die das Programm bekommt. |  |
| `on` | Wann der Befehl läuft.<br>`both`: Bei einer neuen Installation, einer Aktualisierung und einer Reparatur.<br>`install`: Nur bei einer neuen Installation. Eine Komponente oder Option, die erst später gewählt wird, ist ebenfalls neu.<br>`upgrade`: Nur wenn eine andere Version die installierte ersetzt, nicht bei einer Reparatur. | `"both"` |
| `moment` | Bevor oder nachdem die Dateien kopiert werden.<br>`before`: Bevor etwas kopiert wird. Dann gibt es nur Programme des Systems.<br>`after`: Wenn alle Dateien an ihrem Platz sind. | `"after"` |
| `optional` | Macht weiter, auch wenn der Befehl fehlschlägt. Sonst wird die Installation rückgängig gemacht. | `false` |
| `undo` | Nimmt die Wirkung zurück, beim Deinstallieren oder wenn die Komponente später abgewählt wird. Zum Beispiel `{ run = "notes", args = ["--cleanup"] }`. |  |
| `undo.run` | Eines deiner Programme oder ein Programm des Systems. | **erforderlich** |
| `undo.args` | Argumente, die das Programm bekommt. `{delete_settings}` wird zu `true` oder `false`, je nachdem, ob die Leute ihre Einstellungen auch loswerden wollen. |  |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[requirements]`

Was der Computer mitbringen muss.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `windows` | Älteste Windows-Version, die funktioniert. Zum Beispiel `"10"`, `"11 24H2"` oder eine Build-Nummer wie `"19045"`. |  |
| `macos` | Älteste macOS-Version, die funktioniert, zum Beispiel `13`. Wird meist aus deiner Anwendung übernommen. |  |
| `glibc` | Ältestes Linux, das funktioniert, gemessen an seiner C-Bibliothek, zum Beispiel `2.35`. Wird meist aus deinem Programm übernommen. |  |
| `freebsd` | Älteste FreeBSD-Version, die funktioniert, zum Beispiel `14.3`. Wird meist aus deinem Programm übernommen. |  |
| `memory` | Arbeitsspeicher in Gigabyte. Wer weniger hat, wird gewarnt, kann aber weitermachen. |  |
| `software` | Verbreitete Software, die dein Programm unter Windows braucht. Fehlt sie, wird sie von ihrem Hersteller geladen. Zum Beispiel `["vcredist", "dotnet-desktop-10"]`. Bekannt sind `vcredist`, `webview2` und, mit beliebiger Version am Ende, `dotnet-10`, `dotnet-desktop-10` und `aspnetcore-10`. |  |
| `deb` | Pakete, die Debian und Ubuntu mitinstallieren müssen, zum Beispiel `ffmpeg`. Nur für `deb`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `rpm` | Pakete, die Fedora, openSUSE und Red Hat mitinstallieren müssen, zum Beispiel `ffmpeg`. Nur für `rpm`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `pacman` | Pakete, die Arch Linux mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `pacman`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `xbps` | Pakete, die Void Linux mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `xbps`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `eopkg` | Pakete, die Solus mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `eopkg`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `pisi` | Pakete, die PisiLinux mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `pisi`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `gpkg` | Pakete, die Gentoo mitinstallieren muss, zum Beispiel `media-video/ffmpeg`. Nur für `gpkg`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `slackware` | Pakete, die unter Slackware ebenfalls da sein müssen, zum Beispiel `ffmpeg`. Nur für `slackware`, das nichts von selbst mitinstalliert. Das Paket nennt die fehlenden, ebenso Bibliotheken, die deine Programme benutzen. |  |
| `apk` | Pakete, die Alpine Linux mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `apk`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |
| `pkg` | Pakete, die FreeBSD mitinstallieren muss, zum Beispiel `ffmpeg`. Nur für `pkg`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden. |  |

## `[[software]]`

Software von anderen, die dein Programm braucht. Fehlt sie, läuft zuerst ihr eigener Installer.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `name` | Name der Software, wie man sie kennt. | **erforderlich** |
| `found` | Woran man erkennt, dass sie schon installiert ist. Zum Beispiel `{ path = "C:/Acme/driver.dll" }`, `{ command = "acme" }` oder `{ registry = "HKLM\\Software\\Acme\\Version", version = "2.1" }`. | **erforderlich** |
| `found.path` | Eine Datei oder ein Ordner. Ein Stern am Ende steht für alles, zum Beispiel `{programs}/Acme/2.*`. |  |
| `found.command` | Ein Programm, das sich über seinen Namen starten lässt. |  |
| `found.registry` | Ein Wert in der Windows-Registry: der Schlüssel und nach dem letzten Backslash der Name des Werts. |  |
| `found.version` | Älteste Version, die funktioniert. Der Wert in der Registry muss dann eine Version enthalten. |  |
| `from` | Ihr Installer als Datei deines Projekts. Er wird ein Teil deines Installers. |  |
| `url` | Die Adresse ihres Installers, falls er kein Teil von deinem ist. Er wird nur geladen, wenn er gebraucht wird. |  |
| `sha256` | Prüfsumme (SHA-256) der geladenen Datei, damit niemand sie austauschen kann. |  |
| `args` | Argumente, mit denen sie sich ohne Fragen installiert, zum Beispiel `/quiet`. Eine Liste: `["/quiet", "/norestart"]`. |  |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[[pages]]`

Seiten mit eigenen Fragen. Die Antworten lassen sich in Dateien, Argumenten und Werten verwenden.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `title` | Überschrift der Seite. | **erforderlich** |
| `text` | Erklärung unter der Überschrift. |  |
| `fields` | Die Fragen auf dieser Seite. |  |
| `fields.id` | Kurzname, zum Beispiel `port`. Die Antwort verwendest du als `{answer:port}`. | **erforderlich** |
| `fields.label` | Die Frage oder der Name des Feldes. | **erforderlich** |
| `fields.help` | Erklärung unter dem Feld. |  |
| `fields.type` | Was eingegeben werden kann.<br>`text`: Beliebiger Text.<br>`number`: Eine ganze Zahl.<br>`password`: Beim Tippen verdeckt und nirgends gespeichert.<br>`choice`: Eine von mehreren Alternativen.<br>`folder`: Ein Ordner auf dem Computer.<br>`file`: Eine Datei, die es auf dem Computer gibt.<br>`checkbox`: Ja oder nein; die Antwort ist `true` oder `false`. | `"text"` |
| `fields.default` | Die vorgeschlagene Antwort. |  |
| `fields.required` | Ohne Antwort geht es nicht weiter. | `false` |
| `fields.min` | Kleinste Zahl oder bei Texten die kleinste Anzahl von Zeichen. |  |
| `fields.max` | Größte Zahl oder bei Texten die größte Anzahl von Zeichen. |  |
| `fields.choices` | Die Alternativen, wenn der Typ `choice` ist. Zum Beispiel `["small", "large"]` oder `[{ value = "s", label = "Small" }]`. |  |
| `only` | Die Systeme, für die das gedacht ist. Zum Beispiel `"windows"` oder `["macos", "linux-x64"]`. Standard: alle. |  |
| `component` | Nur wenn diese Komponente ausgewählt ist. |  |
| `option` | Nur wenn diese Option angehakt ist. |  |

## `[design]`

Aussehen und Sprachen des Installers.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `theme` | Ob der Installer hell oder dunkel erscheint.<br>`auto`: Richtet sich nach der Einstellung des Computers.<br>`light`: Immer hell.<br>`dark`: Immer dunkel. | `"auto"` |
| `style` | Wie die Installation abläuft.<br>`guided`: Führt durch mehrere Seiten und erklärt jeden Schritt.<br>`express`: Ein einziger Klick genügt. Wer mehr wissen will, kann die Einzelheiten öffnen. | `"guided"` |
| `accent` | Farbe von Schaltflächen und Hervorhebungen, zum Beispiel `#2f6fed`. Sie wird etwas dunkler oder heller, wo Schrift sonst nicht lesbar wäre. |  |
| `banner` | PNG-Bild am Rand der ersten Seite. |  |
| `background` | PNG-Bild hinter den Symbolen eines Disk-Images für macOS, am besten mit 1280 × 800 Pixeln. Nur für `dmg`. Ohne eines zeigt ein Pfeil in deiner Farbe, wohin die Anwendung gezogen werden muss. |  |
| `languages` | Sprachen, die zur Auswahl stehen. Vorgeschlagen wird die des Computers. Zum Beispiel `["en", "de"]`. Standard: alle, die Installwerk kennt. |  |

## `[build]`

Was gebaut wird.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `output` | Ordner für die fertigen Installer. | `"out"` |
| `name` | Dateiname ohne Endung. Pakete erhalten stattdessen den Namen, den ihre Paketverwaltung erwartet. | `"{name}-Setup-{version}-{target}"` |
| `formats` | Was für jedes System gebaut wird. Zum Beispiel `["installer", "portable", "deb"]`. Standard: `["installer"]`.<br>`installer`: Der Installer mit seinem Assistenten.<br>`portable`: Ein Archiv, das man nur entpacken muss. Es wird nichts installiert.<br>`dmg`: Ein Disk-Image für macOS. Eine Anwendung wird in den Ordner aller Programme gezogen; wenn mehr einzurichten ist, enthält das Image den Installer.<br>`msi`: Ein MSI-Paket, mit dem Firmen Programme auf viele Computer verteilen. Es wird für alle installiert und fragt nichts.<br>`deb`: Ein Paket für Debian, Ubuntu und Verwandte.<br>`rpm`: Ein Paket für Fedora, openSUSE, Red Hat und Verwandte.<br>`pacman`: Ein Paket für Arch Linux, Manjaro und Verwandte.<br>`xbps`: Ein Paket für Void Linux.<br>`eopkg`: Ein Paket für Solus, das es nur für Prozessoren von Intel und AMD gibt.<br>`pisi`: Ein Paket für PisiLinux, das es nur für Prozessoren von Intel und AMD gibt.<br>`gpkg`: Ein Paket für Gentoo, das sich dort installieren lässt, ohne etwas zu übersetzen.<br>`slackware`: Ein Paket für Slackware und Verwandte.<br>`apk`: Ein Paket für Alpine Linux. Dessen C-Bibliothek ist eine andere als sonst üblich, deshalb braucht es Programme, die dafür gebaut wurden.<br>`pkg`: Ein Paket für FreeBSD. |  |
| `targets` | Systeme, für die gebaut wird. Ohne Auswahl ist es das System, das du gerade benutzt. Zum Beispiel `["windows-x64", "macos", "linux-x64"]`. |  |
| `compression` | Wie gründlich die Dateien komprimiert werden.<br>`small`: Kleine Dateien zum Veröffentlichen. Dauert etwas länger.<br>`fast`: Größere Dateien, aber schneller fertig. Gut zum Ausprobieren. | `"small"` |

## `[publish]`

Wie die fertigen Dateien zu den Menschen kommen.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `url` | Adresse des Ordners im Netz, in den du die fertigen Dateien hochlädst. Zum Beispiel `https://acme.example/downloads`. `{version}` wird ersetzt; das passt zu Downloadseiten mit einem Ordner je Version. |  |
| `managers` | Paketverwaltungen, die eine Beschreibung deines Programms bekommen. Sie muss dort nur noch eingereicht werden. Zum Beispiel `["winget", "homebrew"]`. Die Dateien liegen in gleichnamigen Ordnern neben den Installern.<br>`winget`: Gehört zu Windows. Braucht den Installer.<br>`homebrew`: Die übliche auf macOS. Braucht ein Disk-Image, ein portables Archiv oder den Installer.<br>`scoop`: Für Windows, ohne Administratorrechte. Braucht das portable Archiv. |  |
| `updates` | Ob sich installierte Programme selbst aktualisieren können. `"off"`, `"manual"` oder `"daily"`. Eine Datei mit der Endung `.update.json` wird neben die Installer geschrieben; lade sie zusammen mit ihnen hoch.<br>`off`: Neue Versionen müssen von Hand installiert werden.<br>`manual`: Dein Programm oder die Menschen selbst starten die Suche.<br>`daily`: Einmal am Tag nach dem Anmelden. Man wird nur gestört, wenn es etwas Neues gibt, und kann es abschalten. | `"off"` |
| `news` | Textdatei, die sagt, was neu ist. Man sieht sie, bevor man aktualisiert. Eine Datei oder eine je Sprache: `{ en = "news.en.txt", de = "news.de.txt" }`. |  |
| `feed` | Adresse der Datei, die von Updates berichtet. Meist liegt sie im Ordner mit den Downloads. Nur nötig, wenn die Adresse für Downloads `{version}` enthält. Bei Downloadseiten von GitHub wird sie automatisch gefunden. |  |
| `key` | Öffentliche Hälfte des Schlüssels, der Updates schützt. Die andere Hälfte bleibt auf deinem Computer. Der Befehl `installwerk key` legt ihn an. |  |

## `[signing]`

Programme, die die fertigen Dateien signieren. Ohne Signatur warnen die Systeme vor unbekannter Software.

| Einstellung | Bedeutung | Standard |
|---|---|---|
| `windows` | Befehl, der Programme für Windows signiert. Installer und Deinstallation bekommen eine Signatur. Zum Beispiel `signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 "{file}"`. |  |
| `macos` | Befehl, der Anwendungen und Disk-Images für macOS signiert. Zum Beispiel `codesign --force --options runtime --timestamp --sign "Developer ID" "{file}"`. |  |
| `linux` | Befehl, der die Dateien für Linux signiert. Zum Beispiel `gpg --batch --detach-sign "{file}"`. |  |
| `freebsd` | Befehl, der die Dateien für FreeBSD signiert. Zum Beispiel `gpg --batch --detach-sign "{file}"`. |  |

## `[texts]`

Ersetzt Texte des Installers. Je Sprache: `[texts.en]`. Der Befehl `installwerk texts` listet alle auf.

## Ordner

Pfade auf dem Zielcomputer beginnen mit einem dieser Platzhalter:

| Platzhalter | Steht für |
|---|---|
| `{app}` | Installationsordner |
| `{programs}` | Ordner, in dem alle Programme liegen |
| `{home}` | persönlicher Ordner des Benutzers |
| `{desktop}` | Desktop |
| `{documents}` | Dokumente des Benutzers |
| `{config}` | Einstellungen von Programmen |
| `{data}` | Daten von Programmen |
| `{bin}` | Ordner für Befehle |
| `{temp}` | temporäre Dateien |

`{name}`, `{version}`, `{publisher}`, `{id}`, `{os}`, `{arch}`, `{target}` und `{env:NAME}` werden
beim Bauen eingesetzt. Schreibe `{{` und `}}` für einfache geschweifte Klammern.
