# MSI-Pakete für Firmen

Firmen verteilen Programme auf viele Computer gleichzeitig. Ihre Werkzeuge erwarten dafür ein Paket für den Windows
Installer: Gruppenrichtlinien brauchen eines, und bei anderen wie Intune ist es der einfachste Weg. Füge die Form `msi`
hinzu:

```toml
[build]
targets = ["windows-x64", "windows-arm64"]
formats = ["installer", "msi"]
```

Ein solches Paket beschreibt dein Projekt in den Tabellen von Windows, und Windows erledigt die ganze Arbeit: Es
installiert, repariert, aktualisiert und entfernt das Programm und macht alles rückgängig, wenn etwas fehlschlägt. Von
Installwerk steckt nichts darin. Wie alle anderen Formen lässt es sich auf jedem System bauen.

## Was anders ist als beim Installer

| | Installer | MSI-Paket |
|---|---|---|
| Gilt für | eine Person oder alle | immer alle, mit Administratorrechten |
| Assistent | ja | nein, Windows zeigt nur den Fortschritt |
| Komponenten und Optionen | wählt man selbst | deine Vorgaben, außer ein Administrator wählt andere |
| [Eigene Fragen](rezepte.md#eigene-fragen) | beantwortet man | deine Standardantworten |
| Neue Versionen | [Updates](veroeffentlichen.md#aktualisierungen) | die Firma verteilt das nächste Paket |
| Andere Software | wird mitinstalliert | muss eigens verteilt werden |

- **Texte** wie die Namen von Verknüpfungen stehen in der ersten Sprache deines Projekts, denn ein Paket hat nur eine.
- **Dateien mit `fill = true`** werden schon beim Bauen ausgefüllt. Steht in einer davon der Pfad eines Ordners, besteht
  das Paket auf den üblichen Ordnern von Windows und installiert das Programm nirgendwo anders.
- **Befehle** laufen mit den Rechten des Systems, und niemand ist dabei angemeldet. Jedes Ergebnis außer null gilt als
  Fehlschlag, außer der Befehl ist `optional`.
- **Dateien für eine einzelne Person**, zum Beispiel in `{home}` oder `{documents}`, bleiben weg. Werte in der Registry,
  deren Schlüssel mit `HKCU` beginnt, erreichen nur die Person, die das Paket installiert. Verteilt es eine Firma, ist
  das niemand.

`installwerk check` weist auf alles hin, was ein Paket nicht kann.

## Für Administratoren

| Was du tun willst | Befehl |
|---|---|
| Ohne Fragen installieren | `msiexec /i Acme-Notes-Setup-1.4.0-windows-x64.msi /qn /norestart` |
| Einen anderen Ordner verwenden | dazu `INSTALLDIR="D:\Programme\Acme Notes"` |
| Bestandteile auswählen | dazu `ADDLOCAL=Main,manual` |
| Alle Bestandteile installieren | dazu `ADDLOCAL=ALL` |
| Ein Protokoll schreiben | dazu `/l*v protokoll.txt` |
| Reparieren | `msiexec /fa DATEI /qn /norestart` |
| Entfernen | `msiexec /x DATEI /qn /norestart` |

Ist das Programm geöffnet, schließt Windows es, ohne die Person zu fragen, die gerade damit arbeitet. Das Programm
bekommt dieselbe Nachricht wie beim Herunterfahren und kann seine Daten also noch speichern. Bleibt es offen, werden
seine Dateien beim nächsten Start des Computers ersetzt, und der Rückgabewert ist `3010`. Ohne `/norestart` würde Windows
den Computer sofort neu starten.

`Main` ist das Programm selbst. Jede Komponente und jede Option des Projekts ist ein eigener Bestandteil. Er heißt wie
ihre `id`, mit einem Unterstrich anstelle jedes anderen Zeichens. Die Optionen für Verknüpfungen heißen
`shortcut_menu`, `shortcut_desktop` und `shortcut_autostart`. Ordner und Bestandteile bleiben bei der nächsten Version
gleich.

**Einstellungen** (`keep = true`) werden nie ersetzt, und sie bleiben, wenn das Programm entfernt wird.

### Gruppenrichtlinien

1. Lege das Paket in einen Ordner im Netzwerk, den alle Computer lesen können.
2. Öffne *Computerkonfiguration → Richtlinien → Softwareeinstellungen → Softwareinstallation*.
3. Wähle *Neu → Paket*, gib den Pfad im Netzwerk an und wähle *Zugewiesen*.

Das Programm wird installiert, sobald die Computer das nächste Mal starten. Eine neue Version fügst du auf dieselbe
Weise hinzu. Windows erkennt, dass sie die alte ersetzt.

### Intune

Füge das Paket als *branchenspezifische App* hinzu. Intune liest Name, Version und Befehle daraus.

## Versionen

Windows vergleicht drei Zahlen, höchstens 255.255.65535. `installwerk check` sagt, wenn deine nicht passt.

- Jahre werden kürzer: `2026.12.24` ist im Paket `26.12.24`.
- `2.0.0-beta.1` zählt als `2.0.0`. Die fertige Version ersetzt sie also, aber es geht auch umgekehrt.
- Ein Paket mit derselben Version ersetzt das installierte, zum Beispiel wenn du noch einmal gebaut hast.
- Niemand bekommt versehentlich eine ältere Version. Mit `allow_downgrade = true` im Abschnitt `[install]` geht es.

## Wenn der Installer schon benutzt wurde

Hat der Installer das Programm für alle installiert, entfernt das Paket es zuerst. Ordner und Einstellungen bleiben. Was
jemand nur für sich selbst installiert hat, bleibt unverändert, denn es gehört dieser Person.

Umgekehrt solltest du den Installer nicht für alle benutzen, wenn das Paket schon auf dem Computer ist. Windows weiß
nicht, dass beides dasselbe Programm ist, und wer eines davon entfernt, nimmt die Dateien des anderen mit.

## Signatur

Der Befehl für Windows im Abschnitt [`[signing]`](veroeffentlichen.md#signaturen) signiert auch Pakete. `signtool` und
sein freies Gegenstück `osslsigncode` können das.
