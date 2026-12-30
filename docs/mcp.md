# AI agents (MCP) / KI-Agenten (MCP)

**English** | [Deutsch](#deutsch)

Blockora has a built-in [MCP](https://modelcontextprotocol.io) server. Claude Code and other agents can build in
the world you have open. You watch every step and can undo it.

## Connect

1. In Blockora: **File > Connect AI agent**, then tick **Agents may edit the open world**.
2. Copy the command from the dialog and run it once in a terminal:

   ```sh
   claude mcp add --scope user blockora -- /path/to/Blockora-x86_64.AppImage --mcp
   ```

   For other programs, the dialog also shows the usual JSON configuration.
3. Start your agent and ask, for example: *"Build an island with a mountain, a village in the valley and a road
   from the start point to the summit."*

Blockora has to be open. The agent starts `blockora --mcp`, which opens no window and only passes the calls on.

## Tools

| Tool | What it does |
|---|---|
| `get_world`, `get_heights`, `measure`, `screenshot` | look at the world without changing it |
| `add_landform`, `sculpt`, `build_road`, `generate_terrain` | shape the terrain |
| `add_elements`, `update_elements`, `delete_elements`, `group_elements` | objects, surfaces and gameplay markers |
| `undo`, `redo` | take back or repeat steps |
| `new_world`, `save_world`, `export_world` | projects and export |

## Safety

- Access is off until you switch it on. **AI** in the top bar shows that it is on; one click there lets you switch it off.
- The connection is a local socket that only your user account can open. Nothing listens on the network.
- An agent cannot discard unsaved changes, and saving does not overwrite other files. An export replaces an earlier
  export with the same name.
- While you are drawing, testing or using a dialog, the agent waits.
- If several windows allow agents, the agent uses the one that was opened to agents last.
- What the agent sees, including pictures of the world, goes to the provider of its AI model.

---

## Deutsch

Blockora hat einen eingebauten [MCP](https://modelcontextprotocol.io)-Server. Claude Code und andere Agenten können
in der Welt bauen, die du gerade offen hast. Du siehst jeden Schritt und kannst ihn rückgängig machen.

### Verbinden

1. In Blockora: **Datei > KI-Agent verbinden**, dann **Agenten dürfen die offene Welt bearbeiten** ankreuzen.
2. Den Befehl aus dem Dialog kopieren und einmal im Terminal ausführen:

   ```sh
   claude mcp add --scope user blockora -- /pfad/zu/Blockora-x86_64.AppImage --mcp
   ```

   Für andere Programme zeigt der Dialog auch die übliche JSON-Konfiguration.
3. Den Agenten starten und zum Beispiel schreiben: *„Baue eine Insel mit einem Berg, einem Dorf im Tal und einem Weg
   vom Startpunkt zum Gipfel.“*

Blockora muss dabei geöffnet sein. Der Agent startet `blockora --mcp`; das öffnet kein Fenster, sondern reicht nur
die Aufrufe weiter.

### Sicherheit

- Der Zugriff ist aus, bis du ihn einschaltest. **KI** in der oberen Leiste zeigt, dass er an ist; ein Klick darauf
  führt zum Ausschalten.
- Die Verbindung ist ein lokaler Socket, den nur dein Benutzerkonto öffnen kann. Im Netzwerk ist nichts erreichbar.
- Ein Agent kann ungespeicherte Änderungen nicht verwerfen, und beim Speichern überschreibt er keine anderen Dateien.
  Ein Export ersetzt einen früheren Export mit demselben Namen.
- Während du zeichnest, testest oder ein Dialog offen ist, wartet der Agent.
- Erlauben mehrere Fenster den Zugriff, gilt das zuletzt freigegebene.
- Was der Agent sieht, auch Bilder der Welt, geht an den Anbieter seines KI-Modells.
