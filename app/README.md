# hmb – Hugo Microblogger

**hmb** steht für **Hugo Microblogger**: eine kleine Desktop-App, um kurze Markdown-Artikel für einen
Hugo-Blog zu schreiben, mit Tags zu ordnen und zwischen Ordnern abzugleichen.

**Einführung mit Screenshots:** [README.md im Hauptordner](../README.md)

## Was hmb kann

- **Liste mit 10 Einträgen pro Seite** – Überschrift, Datum, Tags und ein Abstract von höchstens 3 Zeilen.
- **Haupttags links**, aufklappbar nach Ober- und Unterbegriffen („Tags ordnen“); oben Suche nach Tags.
- **Editor mit Vorschau** – Titel, Datum, Tags, Kategorien, Entwurf, Abstract und Artikel in Markdown.
  Option+↑/↓ (Windows: Alt) verschiebt Zeilen. Bei neuen Artikeln wählst du den Bereich Stufe für Stufe
  aus den vorhandenen Ordnern (bis zu vier Stufen) und kannst den Ordnernamen des Artikels festlegen;
  bei vorhandenen Artikeln verschiebt „↪ Verschieben“ den Artikel in einen anderen Bereich.
- **Bilder** über „🖼 Bild“ oder per Drag-and-drop: Sie werden in den Ordner des Artikels kopiert, und
  der passende Hugo-Tag (`{{< figure … >}}`) oder Markdown-Bild-Tag wird eingefügt.
- **Snippets** – kleine Textbausteine, auch systemweit per Rechtsklick → Dienste → „Als hmb-Snippet speichern“.
- **Menüleisten-Symbol**, um hmb jederzeit aufzurufen.

## Profile (mehrere Hugo-Seiten)

Oben links wählst du das **Profil** – eine Hugo-Seite mit Titel (bis 32 Zeichen), eigenem Datenordner,
eigenem Sync-Ordner, eigenem Sync-Stand und eigenem Git-Repository. Beim Wechsel liest hmb die Artikel
aus dem Datenordner dieses Profils und gleicht mit dessen Sync-Ordner ab. „+ Neues Profil …“ legt ein
Profil mit eigenem Datenordner an; entfernen lässt es sich in den Einstellungen (die Ordner bleiben).

## Git: Pull, Commit, Push

Der Knopf **Git** oben rechts öffnet das Git-Fenster für das Repository des Blogs (das Repository, in
dem der Sync-Ordner liegt, oder das in den Einstellungen eingetragene):

1. **Pull** holt Neues vom Server (`git pull --rebase --autostash`); danach „Jetzt synchronisieren“.
2. **Commit**: hmb listet, was seit dem letzten Commit neu, geändert und gelöscht ist, und schlägt
   die Nachricht vor – erste Zeile ist der zuletzt geänderte Eintrag, darunter die drei Listen.
   Standardmäßig nur Blog-Inhalte (content, Snippets, Tags).
3. **Push** schickt die Commits zum Server; die Meldung von Git steht unten im Fenster.

Git nutzt die Anmeldung dieses Rechners (SSH-Schlüssel oder Schlüsselbund) und fragt nie nach
einem Passwort – fehlt die Anmeldung, steht die Fehlermeldung in der Ausgabe.

## KI-Assistenten (MCP)

hmb hat einen MCP-Server für Claude Code, Claude Desktop und Kiro (Einstellungen › „MCP-Server …“,
standardmäßig aus). Ein Assistent kann damit Einträge suchen, lesen, anlegen, ändern und löschen,
Bilder hochladen, Tags ordnen, synchronisieren, `git pull` ausführen und veröffentlichen
(sync → commit → pull → push). Schreiben sowie Git/Veröffentlichen schaltest du einzeln frei.
Einrichtung und alle Werkzeuge: [doc/MCP.md](doc/MCP.md).

## Ordnerstruktur (einstellbar)

- **Nach Datum:** `JJJJ/MM/TT/<name>/index.md`, Abstract im Frontmatter (`abstract:`).
- **Nach Bereichen (Hugo):** `<bereich>/<unterbereich>/<name>/index.md`, Abstract vor `<!--more-->`.
  Weitere Frontmatter-Felder (categories, author, toc …) bleiben erhalten.

Jeder Artikel ist ein Hugo Page Bundle: `index.md` und seine Bilder liegen im selben Ordner.
Die ID besteht aus Jahr, Monat, Tag und dem Ordnerpfad, z. B. `2026-10-11-aws-mock-overcast`.

## Synchronisieren (nur lokale Ordner)

hmb gleicht den Datenordner mit einem zweiten lokalen **Sync-Ordner** ab (z. B. dem content-Ordner des
Hugo-Blogs). Um den Sync-Ordner selbst kümmert sich Git oder ein anderes Werkzeug – hmb macht keine
Netzwerkzugriffe.

- **Synchronisieren:** vergleicht die Dateien beider Ordner direkt – es gibt keine Transaktionsdateien
  mehr. Neues wird in die andere Richtung kopiert, Geändertes übernommen; wurde eine Datei auf beiden
  Seiten geändert, gewinnt die neuere. Gelöscht wird nur, was beim letzten Abgleich auf beiden Seiten
  lag und seitdem auf einer Seite gelöscht wurde. **Von Hand hinzugefügte Dateien** (z. B. ein PDF neben
  einem Artikel im Blog) werden also nie gelöscht, sondern in die App geholt. Den Stand des letzten
  Abgleichs merkt sich hmb in seinem eigenen Datenordner (`.hmb-sync-state.json`), nicht im Blog.
  Ist eine Seite plötzlich leer oder würde mehr als die Hälfte gelöscht, bricht hmb ab, ohne etwas zu ändern.
- **Vollsynchronisierung** (in den Einstellungen): vergleicht alle Dateien ohne den gemerkten Stand,
  holt und schreibt Fehlendes, bei Unterschieden gewinnt die neuere Fassung – und löscht nie.

Aufbau neben dem Content-Ordner (gilt für die App und für den Sync-Ordner):

```
blog/
├── content/                 nur Artikel (Page Bundles)
├── snippets.json
└── tags.json
```

Ältere Versionen haben diese Dateien in `content/` abgelegt (teils in Jahr/Monat-Ordnern); hmb räumt
sie beim Start und vor jedem Abgleich automatisch dorthin um. Ein vorhandener Ordner `transactions/`
von früheren Versionen bleibt liegen und wird nicht mehr gebraucht.

## Kategorien

Unter den Tags lassen sich die Kategorien des Artikels anklicken: **Aws, Development, Connect, Testing,
Tools** – andere gibt es nicht. Sie stehen klein geschrieben im Frontmatter (`categories: [aws, tools]`).
Ältere Artikel mit anderen Kategorien zeigen diese grau an; dort kann man sie nur entfernen.

## Kommandozeile

```
hmb                         Fenster öffnen
hmb --sync                  einmal synchronisieren (HMB_PROFILE=<Titel> wählt ein Profil)
hmb --full-sync             Vollsynchronisierung
hmb --snippet [Text]        Snippet speichern (ohne Text: von der Standardeingabe)
hmb --mcp                   MCP-Server auf stdin/stdout (für KI-Assistenten, siehe doc/MCP.md)
hmb --screenshot bild.png   Bild des Fensters speichern und beenden
```

Einstellungen liegen unter `~/Library/Application Support/hmb/config.json` (Windows: `%APPDATA%\hmb\config.json`).

## Installieren

- **Mac:** DMG aus dem GitHub-Release laden, öffnen und **hmb** auf „Programme“ ziehen.
- **Windows (64 Bit):** ZIP aus dem GitHub-Release laden, den Ordner an einen festen Ort kopieren und
  `hmb.exe` starten (SmartScreen: „Weitere Informationen“ › „Trotzdem ausführen“). Der Rechtsklick-Dienst
  für Snippets ist nur auf dem Mac verfügbar. Mehr in `release/windows/LIESMICH.txt`.

Selbst bauen: `./release/make-dmg.sh` (Mac) und `./release/make-windows.sh` (Windows, auf dem Mac
gebaut) – Details in [release/README.md](release/README.md).

## Bauen

```
cargo build --release
```
