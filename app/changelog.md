# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0] - 2026-12-27

### Added

- Editor: **Option+↑ / Option+↓** (Windows: Alt) verschiebt die aktuelle Zeile – oder alle markierten
  Zeilen – um eine Zeile nach oben oder unten.
- Neuer Artikel im Layout „Nach Bereichen“: Der Bereich wird Stufe für Stufe gewählt (höchstens vier
  Stufen). Jede Stufe bietet die Ordner an, die unter der vorigen schon existieren (⏷), oder nimmt einen
  neuen Namen. Dahinter steht der Ordner des Artikels selbst – leer lassen, dann kommt er aus dem Titel.
  Unten im Editor steht der geplante Pfad. Bei „Nach Datum“ lässt sich der Ordnername ebenso festlegen.
- MCP `create_entry`: neues Feld `folder` für den Ordnernamen.
- Den **Bereich nachträglich ändern**: Bei vorhandenen Artikeln steht der jetzige Bereich Stufe für Stufe
  im Editor (jede Stufe als Auswahl der vorhandenen Ordner oder als neuer Name), dahinter der Ordnername.
  „↪ Verschieben“ verschiebt den Artikelordner samt Bildern; die ID folgt dem neuen Pfad, leer gewordene
  Ordner werden entfernt. Beim nächsten Synchronisieren wandert er auch im Blog an die neue Stelle.
- Die **Versionsnummer** steht in der Titelzeile des Fensters und oben neben „Hugo Microblogger“.

### Fixed

- Ein neuer Artikel im Layout „Nach Bereichen“ bekam die erste Bereichsstufe als zweite
  `categories`-Zeile. Jetzt wird sie nur als Kategorie gesetzt, wenn sie eine der fünf Kategorien ist.

## [0.4.0] - 2026-12-18

### Added

- MCP-Werkzeuge zum Veröffentlichen aus KI-Assistenten: `add_image` (Bild per Pfad oder Base64 hochladen,
  Bild-Tag wird angehängt), `delete_entry`, `set_tag_parent` (Tag-Ontologie), `sync_status`, `sync`,
  `git_status`, `git_pull` (danach automatisch synchronisieren) und `publish` (synchronisieren, commit,
  pull, push). `get_entry` nennt jetzt auch die Bilder im Ordner des Eintrags.
- Neuer Schalter „Git und Veröffentlichen erlauben“ im Fenster „MCP-Server …“ (standardmäßig aus).
- Anleitung für Claude Code, Claude Desktop und Kiro: `doc/MCP.md`.
- Kategorien im Editor (unter den Tags): Aws, Development, Connect, Testing, Tools zum Anklicken;
  gespeichert als `categories:` im Frontmatter. Auch über MCP (`create_entry`, `update_entry`).
- Windows-Version (`hmb-<version>-windows-x86_64.zip`, x86_64): dasselbe Programm mit Symbol im Infobereich;
  gebaut auf dem Mac mit `release/make-windows.sh`. Der Rechtsklick-Dienst für Snippets bleibt Mac-only.

### Changed

- Es synchronisiert immer nur einer gleichzeitig (App, `hmb --sync` oder MCP); die anderen warten kurz.
- Die App übernimmt den Sync-Stand und Tag-Änderungen, die ein Assistent geschrieben hat.
- Bilder werden beim Einfügen auf echten Bildinhalt geprüft (höchstens 25 MB).
- Synchronisieren ohne Transaktionsdateien: hmb vergleicht die Dateien beider Ordner direkt. Neues und
  Geändertes wird in beide Richtungen kopiert (auf beiden Seiten geändert: die neuere Fassung gewinnt).
  Gelöscht wird nur, was beim letzten Abgleich auf beiden Seiten lag und seitdem auf einer Seite gelöscht
  wurde. Den Stand merkt sich hmb in seinem Datenordner, nicht im Blog. Es werden keine
  `transaction-….json` mehr geschrieben.
- Vollsynchronisierung löscht nie etwas. Ist eine Seite plötzlich leer oder würde mehr als die Hälfte
  gelöscht, bricht der Abgleich ab, ohne etwas zu ändern.

### Fixed

- Von Hand in den Blog gelegte Dateien (z. B. ein PDF neben `index.md`) wurden beim Synchronisieren gelöscht,
  weil der Artikelordner komplett durch die Fassung der App ersetzt wurde. Sie bleiben jetzt erhalten und
  werden in die App geholt.


## [0.3.0] - 2026-12-07

### Added

- MCP-Server für KI-Assistenten (`hmb --mcp`): Claude Code, Kiro oder Amazon Q können Einträge auflisten,
  nach Tags und Text suchen, lesen, Tags und Snippets abfragen und – wenn erlaubt – Einträge anlegen,
  ändern und Snippets speichern. Jede Änderung wird als Transaktion vermerkt.
- Fenster „MCP-Server …“ (in den Einstellungen): „MCP-Server aktivieren“ und „Schreiben erlauben“
  (beides standardmäßig aus), Befehl für Claude Code zum Kopieren, Eintrag für Kiro zum Kopieren
  oder per Knopf „In Kiro eintragen“ (`~/.kiro/settings/mcp.json`).
- Der MCP-Server horcht, solange hmb läuft, auch auf einer lokalen Adresse
  (`http://127.0.0.1:7341/mcp`, Port einstellbar, nur von diesem Rechner erreichbar). Im Fenster
  „MCP-Server …“ wählbar: Verbinden über Adresse oder als Programm; Befehle und Kiro-Eintrag passen sich an.
- Die App lädt Einträge neu, sobald sie von außen (z. B. über MCP) geändert wurden.

### Fixed

- „Doppelte Ordner reparieren“ tat nichts, wenn eine frühere Version das Frontmatter der Kopie
  umformatiert hatte (Anführungszeichen, Tag-Schreibweise, `id:`). Inhaltlich gleiche Kopien werden jetzt
  entfernt; leer zurückgebliebene Ordner (auch im Sync-Ordner) ebenso. Weichen Kopien wirklich ab,
  wählt man pro Kopie „Original behalten“ oder „Kopie übernehmen“.

## [0.2.0] - 2026-11-27

### Added

- Profile: mehrere Hugo-Seiten mit eigenem Titel (bis 32 Zeichen), eigenem Datenordner, Sync-Ordner,
  Sync-Stand und Git-Repository. Wechsel über das Auswahlfeld oben links; neue Profile über
  „+ Neues Profil …“, Entfernen in den Einstellungen (Ordner bleiben erhalten).
  Bestehende Einstellungen werden automatisch zum ersten Profil.
- Git-Fenster (Knopf „Git“ oben rechts): Pull, Commit und Push für das Repository des Blogs.
  Zeigt Branch, was seit dem letzten Commit neu, geändert oder gelöscht ist, und die Ausgabe von Git.
  Die Commit-Nachricht wird vorgeschlagen: erste Zeile ist der zuletzt geänderte Eintrag, darunter
  die Listen „Neu“, „Geändert“, „Gelöscht“. Standardmäßig werden nur Blog-Inhalte committet
  (content, transactions, Snippets, Tags).
- Einstellung „Git-Repository“ (leer = Repository des Sync-Ordners).

### Fixed

- Liegt der Sync-Ordner in einem Unterordner von `content` (z. B. `content/post`), landeten
  Transaktionen, `snippets.json` und `tags.json` in `content/`. Sie liegen jetzt immer neben `content`
  im Ordner der Hugo-Seite; vorhandene Dateien werden beim Start automatisch dorthin verschoben.
- Bestehende Einstellungen bekommen als Profil-Titel den Namen der Hugo-Seite.


## [0.1.1] - 2026-11-23

### Fixed

- Crash when you drag and drop an image directly into the app. 

## [0.1.0] - 2026-11-23

### Added

- Microblogging basic functionality 
