# hmb mit KI-Assistenten nutzen (MCP)

hmb hat einen eingebauten **MCP-Server**. Damit kann ein KI-Assistent – Claude Code, Claude Desktop
oder Kiro – Einträge suchen und lesen, neue Einträge schreiben, Bilder hochladen, synchronisieren,
`git pull` ausführen und den Blog veröffentlichen. Alles läuft auf deinem Rechner; hmb selbst
schickt nichts ins Internet. Nur „Veröffentlichen“ und „git pull“ sprechen über Git mit dem
Repository deines Blogs (mit deiner Git-Anmeldung).

## 1. In hmb einschalten

Einstellungen (⚙) › **„MCP-Server …“**. Drei Schalter, alle standardmäßig **aus**:

| Schalter | erlaubt |
|---|---|
| **MCP-Server aktivieren** | lesen und suchen: `list_entries`, `get_entry`, `list_tags`, `list_snippets`, `list_profiles`, `sync_status`, `git_status` |
| **Schreiben erlauben** | `create_entry`, `update_entry`, `add_image`, `delete_entry`, `set_tag_parent`, `add_snippet`, `sync` |
| **Git und Veröffentlichen erlauben** | `git_pull` und – zusammen mit Schreiben – `publish` |

Die Schalter gelten sofort, auch für einen schon verbundenen Assistenten. Schalte nur ein, was du
brauchst. Jede Änderung landet wie in der App beim nächsten Synchronisieren im Blog.

## 2. Verbindungsart wählen

- **Adresse** `http://127.0.0.1:7341/mcp` (Port im Fenster einstellbar): hmb muss laufen –
  das Fenster darf geschlossen sein, das Symbol in der Menüleiste reicht. Nur dieser Rechner kann sich
  verbinden.
- **Programm** `/Applications/hmb.app/Contents/MacOS/hmb --mcp`: der Assistent startet hmb
  selbst im Hintergrund, ohne Fenster. hmb muss nicht laufen.

Im Fenster „MCP-Server …“ stehen die fertigen Befehle zum Kopieren für beide Arten.

## 3a. Claude Code

Einmal im Terminal ausführen (eine der beiden Zeilen):

```
claude mcp add --transport http --scope user hmb http://127.0.0.1:7341/mcp
claude mcp add --scope user hmb -- /Applications/hmb.app/Contents/MacOS/hmb --mcp
```

Danach in Claude Code `/mcp` eingeben: „hmb“ sollte als verbunden erscheinen.

## 3b. Claude Desktop

Claude Desktop › Einstellungen › Entwickler › **Konfiguration bearbeiten** öffnet
`~/Library/Application Support/Claude/claude_desktop_config.json`. Dort eintragen
(vorhandene Einträge unter `mcpServers` behalten) und Claude Desktop neu starten:

```json
{
  "mcpServers": {
    "hmb": {
      "command": "/Applications/hmb.app/Contents/MacOS/hmb",
      "args": ["--mcp"]
    }
  }
}
```

## 3c. Kiro

Im Fenster „MCP-Server …“ auf **„In Kiro eintragen“** klicken – fertig. Oder von Hand in
`~/.kiro/settings/mcp.json` (für alle Projekte) bzw. `.kiro/settings/mcp.json` (nur ein Projekt):

```json
{
  "mcpServers": {
    "hmb": {
      "url": "http://127.0.0.1:7341/mcp",
      "disabled": false,
      "autoApprove": []
    }
  }
}
```

Als Programm statt Adresse: `"command": "/Applications/hmb.app/Contents/MacOS/hmb", "args": ["--mcp"]`
anstelle von `"url"`. In `autoApprove` kannst du Werkzeuge eintragen, die Kiro ohne Rückfrage
benutzen darf – am besten nur lesende (z. B. `"list_entries", "get_entry"`), **nie** `publish`.

## 4. Ausprobieren

Sag dem Assistenten zum Beispiel:

> Hol mit git_pull den neuesten Stand. Schreib dann einen Eintrag „Neues in Lambda“ mit den Tags
> aws und lambda, einem Abstract in zwei Sätzen und einem kurzen Artikel. Füge das Bild
> /Users/ich/Desktop/diagramm.png ein. Zeig mir den Text, und wenn ich zustimme, veröffentliche ihn.

Der übliche Ablauf: `git_pull` → `create_entry` → `add_image` → (`get_entry` zum Prüfen) → `publish`.

## Die Werkzeuge

| Werkzeug | was es tut |
|---|---|
| `list_entries` | Einträge, neueste zuerst; Filter nach Tags (inkl. Unter-Tags) und Text |
| `get_entry` | ein Eintrag komplett: Metadaten, Abstract, Markdown, Bilder im Ordner |
| `list_tags` | alle Tags mit Anzahl und Ober-Tag |
| `list_snippets` | gesammelte Snippets |
| `list_profiles` | Profile (Hugo-Seiten); jedes Werkzeug nimmt `profile` an |
| `create_entry` | neuer Eintrag: Titel, Abstract, Markdown, Tags, Kategorien (nur aws, development, connect, testing, tools), Entwurf, Bereich (`section`) und Ordnername (`folder`) |
| `update_entry` | Eintrag ändern – nur die angegebenen Felder (auch Datum, Kategorien, Tags hinzufügen/entfernen) |
| `add_image` | Bild hochladen: Pfad auf dem Rechner **oder** Base64-Daten; landet im Ordner des Eintrags, der Bild-Tag wird angehängt |
| `delete_entry` | Eintrag samt Ordner löschen |
| `set_tag_parent` | Tag-Ontologie: Ober-Tag setzen oder entfernen |
| `add_snippet` | Snippet speichern |
| `sync_status` | was auf das nächste Synchronisieren wartet |
| `sync` | mit dem Sync-Ordner (content-Ordner der Hugo-Seite) abgleichen: Dateien direkt vergleichen, von Hand hinzugefügte Dateien bleiben erhalten; `full` für Vollsynchronisierung (löscht nie) |
| `git_status` | Branch, neue/geänderte/gelöschte Einträge seit dem letzten Commit, Vorschlag für die Commit-Nachricht |
| `git_pull` | `git pull --rebase --autostash`, danach synchronisieren |
| `publish` | synchronisieren → commit (Nachricht vorgeschlagen oder vorgegeben) → pull → push |

## Sicherheit

- Nur Verbindungen von diesem Rechner (127.0.0.1); Anfragen von Webseiten im Browser werden abgewiesen.
- `add_image` nimmt nur echte Bilddateien (png, jpg, gif, webp, svg) bis 25 MB – andere Dateien,
  auch wenn sie so heißen, werden abgelehnt.
- `publish` macht Einträge öffentlich, sobald deine Seite neu gebaut wird. Lass den Assistenten vor
  dem Veröffentlichen fragen und schalte „Git und Veröffentlichen erlauben“ nur ein, wenn du es brauchst.
- Git nutzt die Anmeldung dieses Rechners (SSH-Schlüssel oder Schlüsselbund) und fragt nie nach einem
  Passwort. Fehlt sie, meldet das Werkzeug den Fehler von Git.
- Läuft gerade eine Synchronisierung in der App, wartet der Assistent kurz (es synchronisiert immer
  nur einer gleichzeitig).

## Wenn es nicht klappt

- „Der MCP-Server ist in hmb ausgeschaltet“ / „nicht erlaubt“: den genannten Schalter einschalten.
- Adresse nicht erreichbar: läuft hmb? Steht im Fenster „✔ aktiv … horcht auf …“? Ist der Port belegt,
  einen anderen wählen und den Befehl neu kopieren.
- Programm nicht gefunden: hmb nach „Programme“ installieren und den Befehl im Fenster neu kopieren.
