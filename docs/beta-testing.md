# Cowork Lite · product review

[Watch the captioned walkthrough](demo/cowork-lite-walkthrough.mp4) · [Build instructions](../README.md)

The goal of this session is to find out whether an office can produce a
reusable Word draft, verify a change and recover from a mistake. Use only
fictional details. No API key is needed. This is not a translation-quality
assessment, a production deployment or a certification tool.

The recording runs the production React interface in Chrome with a
test-only pipe to the Rust engine, SQLite and the three Craft CLIs. It uses a fresh
test database, substitutes a temporary export destination for the native
save dialog and adds captions. It does not simulate document responses
or contact an AI service. Native dialogs, OS key storage, local inference,
cloud translation, speech capture, native editor windows and installer behaviour are not demonstrated.

## Five-minute test

| Task | What to look for |
| --- | --- |
| [Browse the library](demo/01-library.png) | Can you tell how a job differs from a template? |
| [Make a template](demo/02-create.png) | Choose **New template**. Write `Dear {{name}}, your balance is AED {{amount}}. Thank you, {{name}}.` Save and reopen. You should only need two answers. |
| [Prepare a lease](demo/03-fill.png) | Use **Residential lease → Fill sample data**. Read the preview and create the Word draft. |
| [Inspect the Word file](demo/04-draft.png) | Confirm section 03 shows AED 5,000. Try zoom and Review. |
| [Check an edit](demo/05-plan.png) | Enter `Change the rent to AED 6,000`. Cancel first. Does the rent stay unchanged? Repeat and click Run. |
| [Undo and export](demo/06-edited.png) | Confirm AED 6,000, then Undo. Export to a new Word filename and verify AED 5,000 in Word. Report any repair warning. |
| [Import a skill](demo/07-import.png) | Copy the [three example files](examples/skills/uae-lease-clause/). Change `id` to `office-tenancy` and `title` to `Office tenancy terminology`. Select all three together and review the instructions. |
| [Reuse the skill](demo/08-skills.png) | Install, restart the app, reopen the job and select the new skill under **Skill**. Leave cloud use off. |
| [Settings](demo/09-settings.png) | Switch to Dark and reopen the application. Confirm the theme persists. An empty model folder shows download controls; existing files show Verify. |
| [Manual edit](demo/10-manual.png) | Click Quick text edit. Change the location and the parties paragraph. Save both together and inspect the rendered file. |
| [Reference plan](demo/11-reference.png) | Ask to change the reference prefix from DXB to SSE. Both codes should be listed, with the original suffix. |
| [Check the result](demo/12-dark.png) | Verify both codes and the manually edited location. Undo should restore DXB without undoing the earlier location edit. |
| [Native controls](demo/13-native-controls.png) | In the desktop build, open WordCraft, save a change and quit the editor. Inspect and accept the change. Test dictation separately; it should not send automatically. |
| [Open an existing DOCX](demo/19-import-docx.png) | Choose Open Office file and select a synthetic DOCX. No job name is required. Verify the preview and compare an unedited export with the original. |
| [Guide](demo/14-guide.png) | Open model settings, return to the guide and start a practice lease. |
| [Workbook](demo/15-workbook.png) and [slides](demo/16-slides.png) | Create both files. In the desktop build, try editing them in GridCraft and DeckCraft. |
| [Delete](demo/17-delete.png) and [restore](demo/18-restore.png) | Cancel once, then confirm deletion. Restore from Jobs → Trash and check the revision. |

## Feedback to return

- Device, OS, app revision and whether you tested the running app or watched the video.
- Task where you first got stuck, what you expected and what actually happened.
- One repeated office task that still takes too long. How often does it happen?
- Anything that could cause you to approve the wrong name, amount or document.
- Whether the Arabic layout or instructions were unclear. Include a screenshot with fictional data only.

## Re-recording for developers

Use Node 24, Chrome, Playwright's recording dependency and FFmpeg with
H.264 encoding. Prepare the editors and build the frontend as described in
the README. Run from the repository root:

```bash
cargo build -p cl-core --example walkthrough
apps/desktop/node_modules/.bin/playwright install ffmpeg
apps/desktop/node_modules/.bin/vite preview apps/desktop --host 127.0.0.1 --port 4127 --strictPort
```

In a second terminal, choose a new filename. Recording refreshes the
numbered screenshots in this directory's `demo` folder.

```bash
DEMO_FILE=.m0/second-run.mp4 node apps/desktop/walkthrough.mjs
```
