## hmb 0.4.0 – Hugo Microblogger

Neue Version für **macOS** (Apple Silicon und Intel) und erstmals für **Windows** (64 Bit).

**Mac:** DMG öffnen und **hmb** auf „Programme“ ziehen (eine vorhandene Version ersetzen).
Beim ersten Start einmal *Rechtsklick › Öffnen* (die App ist nicht über Apple signiert).

**Windows:** ZIP entpacken, den Ordner an einen festen Ort legen und `hmb.exe` starten. SmartScreen
fragt beim ersten Start einmal nach („Weitere Informationen“ › „Trotzdem ausführen“). Der systemweite
Rechtsklick-Dienst für Snippets ist nur auf dem Mac verfügbar; Hinweise in `LIESMICH.txt`.

### Neu

- **Kategorien** im Editor unter den Tags: *Aws, Development, Connect, Testing, Tools* zum Anklicken,
  gespeichert als `categories:` im Frontmatter.
- **Veröffentlichen aus KI-Assistenten (MCP):** Bilder hochladen, Einträge löschen, Tags einordnen,
  synchronisieren, `git pull` und *Veröffentlichen* (synchronisieren, commit, pull, push). Dafür gibt es
  den neuen Schalter „Git und Veröffentlichen erlauben“ (standardmäßig aus).
- **Anleitung** für Claude Code, Claude Desktop und Kiro: `app/doc/MCP.md`.
- **Windows-Version** mit Symbol im Infobereich der Taskleiste.

### Geändert

- **Synchronisieren ohne Transaktionsdateien:** hmb vergleicht die Dateien beider Ordner direkt.
  Neues und Geändertes wird in beide Richtungen kopiert; wurde eine Datei auf beiden Seiten geändert,
  gewinnt die neuere. Gelöscht wird nur, was beim letzten Abgleich auf beiden Seiten lag und seitdem
  auf einer Seite gelöscht wurde. Es werden keine `transaction-….json` mehr geschrieben.
- Die **Vollsynchronisierung** löscht nie etwas. Ist eine Seite plötzlich leer oder würde mehr als die
  Hälfte gelöscht, bricht der Abgleich ab, ohne etwas zu ändern.
- Es synchronisiert immer nur einer gleichzeitig (App, Kommandozeile oder KI-Assistent).

### Behoben

- Von Hand in den Blog gelegte Dateien (z. B. ein **PDF** neben `index.md`) wurden beim Synchronisieren
  gelöscht. Sie bleiben jetzt erhalten und werden in die App geholt.

Alle Änderungen: `app/changelog.md`
