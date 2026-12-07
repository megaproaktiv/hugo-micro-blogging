## hmb 0.3.0 – Hugo Microblogger

Neue Version für macOS (Apple Silicon).

**Installieren:** DMG öffnen und **hmb** auf „Programme“ ziehen (eine vorhandene Version ersetzen).
Beim ersten Start einmal *Rechtsklick › Öffnen* (die App ist nicht über den Apple-Store signiert).

### Neu

- **MCP-Server für KI-Assistenten:** Claude Code, Kiro oder Amazon Q können Einträge auflisten,
  nach Tags und Text suchen, lesen, Tags und Snippets abfragen und – wenn du es erlaubst – Einträge
  anlegen, ändern und Snippets speichern. Jede Änderung wird als Transaktion vermerkt und beim
  nächsten Synchronisieren übertragen.
- **Lokale Adresse:** Solange hmb läuft (auch nur in der Menüleiste), horcht der Server auf
  `http://127.0.0.1:7341/mcp` (Port einstellbar, nur von diesem Rechner erreichbar). Alternativ startet
  der Assistent hmb selbst (`hmb --mcp`).
- **Fenster „MCP-Server …“** in den Einstellungen: „MCP-Server aktivieren“ und „Schreiben erlauben“
  (beides standardmäßig aus), Befehl für Claude Code zum Kopieren, Eintrag für Kiro zum Kopieren
  oder per Knopf „In Kiro eintragen“.
- Die App lädt Einträge neu, sobald sie von außen (z. B. über MCP) geändert wurden.

### Behoben

- „Doppelte Ordner reparieren“ tat nichts, wenn eine frühere Version das Frontmatter der Kopie
  umformatiert hatte. Inhaltlich gleiche Kopien werden jetzt entfernt, leer zurückgebliebene Ordner
  ebenso. Weichen Kopien wirklich ab, wählst du pro Kopie „Original behalten“ oder „Kopie übernehmen“.

Alle Änderungen: `app/changelog.md`
