# Entwurfsentscheidungen

Kurze Aufzeichnungen von Entscheidungen, die das Projekt prägen: was entschieden wurde, warum, und was es kostet.
Neue Einträge kommen ans Ende; eine Entscheidung, die nicht mehr gilt, wird durch einen neuen Eintrag ersetzt.

## 1. Rust für alles

Eine Sprache für die Laufzeit, den Builder, die Befehlszeile und den visuellen Editor. Es entstehen kleine Programme,
die auf dem Zielcomputer nichts brauchen, es baut für alle vier Systeme und schließt ganze Klassen von
Speicherfehlern aus, was für ein Programm wichtig ist, das oft mit Administratorrechten läuft.

## 2. Eine vorgebaute Laufzeit, das Projekt sind Daten

Ein Installer ist die Laufzeit für sein Zielsystem plus ein komprimiertes Paket. Zum Bauen braucht man deshalb weder
einen Compiler noch das Zielsystem: Der Builder kopiert die Laufzeit, hängt das Paket an und passt Symbol und
Versionsangaben an. Das Projekt wird nie zu Code, ein Fehler darin kann also nicht mehr tun als die dokumentierten
Möglichkeiten erlauben.

## 3. Das Fenster wird in Software gezeichnet

Installer laufen dort, wo noch nichts eingerichtet ist: auf frischen Rechnern, in virtuellen Maschinen, in
Fernverbindungen, in Sandboxen. Genau dort fehlt oft die Grafikbeschleunigung. Ein Setup-Fenster ist klein und bewegt
sich kaum, deshalb zeichnet es der Prozessor mühelos (etwa 6 ms für ein vollständiges Bild in unseren Messungen). Das
beseitigt eine ganze Klasse von Startfehlern und hält das Programm klein.

Die Bedienelemente kommen von `egui`, das Tastaturbedienung, Texteingabe und Screenreader-Unterstützung mitbringt.
Web-Ansichten wurden verworfen, weil sie nicht überall vorhanden sind; System-Toolkits, weil der Assistent für jedes
System neu geschrieben werden müsste.

## 4. Ein einziges Kompressionsverfahren

Dateien werden mit LZMA2 in unabhängigen Blöcken gepackt, als gewöhnliche `.xz`-Daten. Bei einer gemischten Auswahl
von Programmen, Bibliotheken und Skripten war das etwa 7 % kleiner als die beste Einstellung der schnelleren
Alternative, die wir gemessen haben. Das langsamere Entpacken wird ausgeglichen, indem alle Prozessorkerne mitarbeiten.
Ein Verfahren bedeutet einen Code-Pfad zum Testen und Absichern und keinen C-Compiler zum Bauen von Installwerk.

## 5. Keine Skriptsprache

Skripte sind der Hauptgrund, warum Installer-Projekte schwer lesbar werden. Die häufigen Gründe für ein Skript
(Bedingungen, benötigte Software, Eingabeseiten, Einstellungsdateien, Befehle) decken deklarative Einträge ab. Was
Besonderes nötig ist, kommt in ein Programm, das der Installer ausführt, mit einem optionalen Gegenstück zum
Deinstallieren.

## 6. Deinstallieren folgt einem Protokoll, keinem Skript

Bei der Installation wird jeder erzeugte Gegenstand aufgezeichnet. Deinstallieren und Zurückrollen gehen dieses
Protokoll rückwärts durch. Die Autorin schreibt keine Deinstallationsschritte, also kann keiner vergessen werden, und
ein Ordner wird nur entfernt, wenn nichts anderes mehr darin ist.

## 7. Lesbare, dauerhafte IDs

Ein Projekt wird durch eine lesbare ID wie `com.example.notes` gekennzeichnet. Sie steht einmal in der Projektdatei
und ändert sich nie. Es gibt keine erzeugten Nummern, die sich zwischen Zweigen unterscheiden oder für eine neue
Version erneuert werden müssten.

## 8. Alle Teile eines Setups haben dieselbe Formatversion

Laufzeit und Paket werden immer zusammen gebaut, deshalb darf sich das Paketformat zwischen Versionen ändern. Lesbar
bleiben muss das Installationsprotokoll auf den Computern der Benutzer, weil ein neuerer Installer aktualisieren muss,
was ein älterer installiert hat.

## 9. Das System lädt herunter, die Signatur entscheidet

Benötigte Software wird mit dem geladen, was jedes System ohnehin hat: den HTTP-Funktionen von Windows, `curl` oder
`wget` anderswo. Das erspart jedem Installer eine Verschlüsselungsbibliothek von etwa einem Megabyte, und
Proxy-Einstellungen und Zertifikate des Computers gelten von selbst. Nur verschlüsselte Adressen sind erlaubt.

Eine geladene Datei wird nie ungeprüft gestartet. Projekte nennen ihre Prüfsumme. Für die wenigen bekannten Pakete
bietet der Herausgeber die neueste Version unter einer festen Adresse an, weshalb eine Prüfsumme bald veraltet wäre;
dort akzeptiert der Installer nur eine gültige Signatur dieses Herausgebers.

## 10. Konfigurationsdateien werden ausgefüllt, nicht bearbeitet

Antworten geraten über Platzhalter in eine Datei des Projekts in Konfigurationsdateien. Das funktioniert für jedes
Textformat, und das Ergebnis steht vorher fest. Einzelne Werte in bestehenden Dateien zu ändern wurde bewusst
weggelassen: Solche Dateien gehören jemand anderem, und niemand könnte sagen, was das Deinstallieren mit ihnen tun
sollte.

## 11. Aktualisierungen sind einfache Dateien mit einer Signatur

Hinter Aktualisierungen steht kein Dienst, nur eine kleine Datei neben den Installern auf beliebigem Webspace. Sie
ist mit einem Schlüssel der Autorin signiert, der Webserver muss also nicht vertraut sein. Der Deinstaller erledigt
die Arbeit: Er ist auf jedem Computer ohnehin vorhanden und kann das Programm ersetzen, ohne ihm im Weg zu sein.
Aktualisierungen laden immer den vollständigen Installer. Nur die Unterschiede zu laden würde bei einigen großen
Programmen Zeit sparen, aber jeder Installer müsste wissen, wie er von jeder alten Version zur neuen kommt.

## 12. Signieren gehört zu anderen Programmen

Zertifikate stecken in Dateien, auf USB-Sticks und in der Cloud, und die Regeln dafür ändern sich jedes Jahr.
Installwerk ruft deshalb das Programm auf, das sie kennt, statt es nachzuahmen. Was nur Installwerk tun kann, ist
sicherzustellen, dass die Signaturen erhalten bleiben: Der Deinstaller für Windows wird signiert, bevor er gepackt
wird, und seine Signatur wird beim Installieren wieder an ihren Platz gesetzt.

## 13. FreeBSD ist ein eigenes System, kein weiteres Linux

Desktops, Symbole und Menüs sind auf beiden gleich, und ebenso der Code dafür. Alles andere unterscheidet sich:
Programme für das eine laufen nicht auf dem anderen, andere Software gehört nach `/usr/local`, und Dienste werden
anders beschrieben. Würde man ein Projekt für Linux einfach auch für FreeBSD verwenden, würde man das alles erst auf
den Computern anderer bemerken. Deshalb nennt ein Projekt FreeBSD, und nichts, was für Linux gedacht ist, wird dafür
genommen. Dafür bekommt es alles, was die anderen Systeme haben, einschließlich des Assistenten.

Es gibt keine Computer mit FreeBSD unter denen, die Installwerk testen. Seine Tests laufen dort in einer virtuellen
Maschine, mit dem Image, das das FreeBSD-Projekt selbst für diesen Zweck anbietet.

## 14. Pakete werden ohne die Werkzeuge der Distributionen geschrieben

Jede Paketverwaltung hat ein eigenes Format, aber alle bestehen aus bekannten Teilen: einem Archiv, Prüfsummen und
einer Beschreibung. Sie direkt zu schreiben bedeutet, dass jedes Paket auf jedem System gebaut werden kann und dass
dasselbe Projekt immer dieselbe Datei ergibt. Der Preis ist, dass uns niemand warnt, wenn sich ein Format ändert.
Deshalb installieren, prüfen und entfernen die echten Paketverwaltungen ein Paket jeder Art, wann immer sich
Installwerk ändert.

Pakete für Arch Linux werden mit zstd komprimiert, das sonst nichts hier braucht. Es wird allein für diese Form und
nur zum Schreiben benutzt; Entscheidung 4 gilt für Installer weiterhin.

## 15. Alpine Linux bekommt Pakete, aber keinen Installer

Alpine Linux hat eine andere C-Bibliothek als alle anderen Distributionen, deshalb laufen weder deren Programme noch
unser Installer dort. Ein zweiter Installer dafür würde die Arbeit für ein System verdoppeln, das selten mit einem
Desktop benutzt wird. Pakete sind etwas anderes: Alpine Linux ist in Containern und für automatische Builds verbreitet,
und ein Paket passt dort genau. `apk` ist also eine Form wie die anderen, und das Projekt liefert Programme, die dort
laufen. Installwerk weist darauf hin, wenn sie es nicht tun.

## 16. Den Assistenten können alle lesen und bedienen, egal wie das Projekt aussieht

Ein Installer ist oft das Erste, was man von einem Programm sieht, und niemand kann sich einen anderen aussuchen. Er
muss also auch für alle funktionieren, die wenig oder nichts sehen oder keine Maus benutzen. Schrift hat einen Kontrast
von mindestens 4,5:1, die Ränder von Bedienelementen 3:1, und Tests rechnen das für alle Farben nach. Reicht die
Akzentfarbe eines Projekts nicht aus, wird sie etwas dunkler oder heller. Der Preis dafür: Ein Knopf hat nicht immer
genau die Farbe der Firma.

Was andere neben einem Bedienelement sehen, gehört auch zu seiner Beschreibung für Screenreader, und sie sagen von
selbst, was sich ändert. Tests bedienen Assistent und Studio allein über diese Angaben.

## 17. Skripte anderer werden gelesen, aber nicht ausgeführt

Skripte für Inno Setup und NSIS enthalten Code, und Code kann alles Mögliche tun. Ihn auszuführen und zu schauen, was
passiert, hieße beide Programme nachzuahmen, und das Ergebnis würde nur für einen einzigen Computer stimmen. Deshalb liest
der Umzug, was dort steht, folgt den Bedingungen, die auf jedem Computer dieselbe Antwort haben, und übernimmt, was ein
Gegenstück hat. Bei allem anderen sagt er, in welcher Zeile es steht und welche Einstellung meist dasselbe leistet.

Der Preis dafür: Jemand muss sich das Ergebnis ansehen. Aber ein Projekt, das vollständig aussieht und es nicht ist, würde
erst denen auffallen, die es installieren.

## 18. MSI-Pakete beschreiben das Projekt, statt den Installer zu verstecken

Der einfache Weg zu einem MSI-Paket ist, den Installer hineinzulegen und zu starten. Bekannte Programme machen das so.
Aber dann weiß Windows nicht, was zum Programm gehört. Es kann nichts reparieren und keine halbe Installation
rückgängig machen, Administratoren sehen nichts und können nichts auswählen, und das Programm steht zweimal in der Liste.
Deshalb wird das Projekt in die Tabellen von Windows übersetzt, genau wie in die Formate der Linux-Distributionen, und
von Installwerk steckt nichts darin.

Der Preis dafür: Alles, was Installwerk kann, gibt es ein zweites Mal nach Art von Windows, und einiges geht nicht:
Fragen, Dateien, die beim Installieren ausgefüllt werden, und Software anderer. Behälter, Archiv und Datenbank werden
hier selbst geschrieben, denn die Werkzeuge von Microsoft laufen nur unter Windows. Darum lesen und installieren andere
Bibliotheken, Wine und Windows selbst solche Pakete, sobald sich an Installwerk etwas ändert.
