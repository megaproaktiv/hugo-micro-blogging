## hmb 0.5.0 – Hugo Microblogger

Neue Version für **macOS** (Apple Silicon und Intel) und **Windows** (64 Bit).

**Mac:** DMG öffnen und **hmb** auf „Programme“ ziehen (eine vorhandene Version ersetzen).
Beim ersten Start einmal *Rechtsklick › Öffnen* (die App ist nicht über Apple signiert).

**Windows:** ZIP entpacken, den Ordner an einen festen Ort legen und `hmb.exe` starten. SmartScreen
fragt beim ersten Start einmal nach („Weitere Informationen“ › „Trotzdem ausführen“). Hinweise in `LIESMICH.txt`.

### Neu

- **Zeilen verschieben:** Im Editor verschiebt *Option+↑ / Option+↓* (Windows: *Alt*) die aktuelle Zeile –
  oder alle markierten Zeilen – nach oben oder unten.
- **Bereich Stufe für Stufe:** Bei „Nach Bereichen“ wählst du den Bereich eines neuen Artikels aus den
  vorhandenen Ordnern (bis zu vier Stufen) oder legst eine neue Stufe an. Dahinter steht der Ordnername
  des Artikels – leer lassen, dann kommt er aus dem Titel. Unten im Editor steht der geplante Pfad.
- **Bereich nachträglich ändern:** Auch bei vorhandenen Artikeln steht der Bereich im Editor.
  „↪ Verschieben“ verschiebt den Artikel samt Bildern in den neuen Bereich.
- **Versionsnummer** in der Titelzeile und oben neben „Hugo Microblogger“.
- KI-Assistenten (MCP): `create_entry` nimmt einen Ordnernamen (`folder`).

### Behoben

- Neue Artikel im Layout „Nach Bereichen“ bekamen die erste Bereichsstufe als doppelte
  `categories`-Zeile.

Alle Änderungen: `app/changelog.md`
