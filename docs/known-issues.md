# Known issues

Seen while filming the walkthrough and testing on 25 December 2026, on an M1 Max
with the local models. Worst first. We fix them one at a time, top to bottom.

| # | Issue | What we saw | Status |
| --- | --- | --- | --- |
| 1 | The window can freeze while an editor is opening | Seen three times: the editor stays on "Opening in…", and once the whole window stopped answering. WebKit loops forever inside the module loader when an editor page goes away or reloads before it has finished starting. An automatic reload made it worse and was removed. | Cause of the freeze found; why the page stalls first is not known |
| 2 | Wrong sums in answers about a workbook | Asked which item costs most, the Assistant said Salaries total 364,000. The sheet says 344,000. Code should read the cell instead of the model adding up. | Open |
| 3 | Answers repeat or ramble, then stop mid-sentence | "What is in this workbook?" repeated one sentence until it hit the length limit. | Open |
| 4 | Whole-document translation puts the wrong company name | "Sample Properties LLC" became the reference code. Review flagged it. Selected text already settles names first; the whole document does not. | Open |
| 5 | "Check before sending" reports a problem that is not there | It says a lease from 1 January to 31 December 2027 has zero length. | Open |
| 6 | Undo closes and reopens the document | About 3 seconds of "Opening in WordCraft…" for every undo. | Open |
| 7 | The first translation is slow to start | About 7 seconds while the Reader loads. Later ones take 1 to 3. | Open |
| 8 | Name warning on a correct translation | "Example Tenant" is warned about because it was translated by meaning, not by sound. | Open |
| 9 | Review flags "5th day" as a missing number | The Arabic writes it as a word. | Open |
| 10 | Text with an open tracked change cannot be translated again | The app says so, but the person must accept the change first. | Open |
| 11 | PowerPoint jumps to the last slide after an edit | Bold titles on slide 1 to 3 leaves slide 3 open. | Open |
| 12 | "Make the font bigger" takes 3 to 7 seconds | It goes to the model instead of the quick path. | Open |
| 13 | The PowerPoint editor stays light in dark mode | Word and Excel follow the app. | Open |
| 14 | Word's font box says "Loading fonts…" | It never finished while we watched, and a "2 fonts not installed" warning shows. | Open |
| 15 | Settings lists models that do nothing yet | The 27B Doer and Vision projector look ready to use. | Open |
| 16 | The Templates banner still says "Legal translation / UAE" | The app is now a general office suite. | Open |
| 17 | Bold cells do not look bold in Excel | The Bold button is on and the change is made, but the text looks the same. Probably the editor has no bold version of the font. | Open |

No cloud provider has been tested with a real key.
