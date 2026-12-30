# Water, lava, swamp and ice / Wasser, Lava, Sumpf und Eis

**English** | [Deutsch](#deutsch)

![River from a mountain through a lake into the sea](water.png)

Choose a surface on the left, then its form on the right. Every form works with all four surfaces, so lava rivers
and frozen lakes are possible too.

| Form | How | Result |
|---|---|---|
| **River** | Click points, finish with a double-click or `Enter` | Digs bed and banks. It always flows to the lower end, grows wider on the way and joins lakes and seas it reaches |
| **Lake**, **Pond** | Click, or drag to set the size | Digs a basin with an irregular shore |
| **Sea** | Click on the coast and drag towards the open sea | Coast with bays, beach and seabed, up to the edge of the world |
| **Basin** | Click into a hollow | Fills it up to where it would overflow. The terrain stays as it is |
| **Area** | Click or drag | Flat ellipse or rectangle. The terrain stays as it is |

- Shape the terrain first, then lakes and seas, then rivers.
- One undo step takes back water and digging together.
- Moving or deleting a river or lake does not change the terrain. To change its course, undo and draw it again.

**In test mode:** rivers push you along, swamp holds you, ice is slippery, and lava sends you back to the start.

**In the engine:** each surface is a mesh with its tag in the node metadata, rivers also with `"shape": "river"`.
The V coordinate of a river's UVs runs downstream in metres, so a scrolling water material flows the right way.
Only ice has collision, and that only comes with the Godot export. Current, sliding and damage are up to your game.

---

## Deutsch

Links die Fläche wählen, dann rechts ihre Form. Jede Form geht mit allen vier Flächen, also auch Lavaflüsse und
zugefrorene Seen.

| Form | So geht's | Ergebnis |
|---|---|---|
| **Fluss** | Punkte anklicken, mit Doppelklick oder `Enter` abschließen | Gräbt Bett und Ufer. Er fließt immer zum tieferen Ende, wird unterwegs breiter und mündet in Seen und Meere, die er erreicht |
| **See**, **Teich** | Klicken, oder ziehen für die Größe | Gräbt ein Becken mit unregelmäßigem Ufer |
| **Meer** | Auf die Küste klicken und zum offenen Meer ziehen | Küste mit Buchten, Strand und Meeresgrund bis zum Rand der Welt |
| **Senke** | In eine Mulde klicken | Füllt sie, bis sie überlaufen würde. Das Gelände bleibt |
| **Fläche** | Klicken oder ziehen | Ebene Ellipse oder Rechteck. Das Gelände bleibt |

- Erst das Gelände formen, dann Seen und Meere, dann Flüsse.
- Ein Schritt Rückgängig nimmt Wasser und Graben zusammen zurück.
- Verschieben oder Löschen eines Flusses oder Sees ändert das Gelände nicht. Für einen anderen Verlauf rückgängig
  machen und neu zeichnen.

**Im Testmodus:** Flüsse treiben dich mit, Sumpf hält dich fest, Eis ist rutschig, und Lava bringt dich zurück zum
Start.

**In der Engine:** Jede Fläche ist ein Netz mit ihrem Tag in den Metadaten des Knotens, Flüsse zusätzlich mit
`"shape": "river"`. Die V-Koordinate der UVs läuft bei Flüssen in Metern flussabwärts, ein bewegtes Wassermaterial
fließt also richtig herum. Nur Eis hat Kollision, und die gibt es nur beim Godot-Export. Strömung, Rutschen und
Schaden baust du in deinem Spiel.
