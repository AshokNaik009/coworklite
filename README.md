# Cowork Lite

**An office suite with an assistant that does the work beside you, on your own computer.**

Open a Word, Excel or PowerPoint file and edit it as usual. When you want help,
slide in the Assistant and say what you need. It works on your real document,
shows its plan before larger changes, and every edit can be undone.

![Selected text in a Word file, made bold and red by the Assistant](docs/demo/edit-a-selection.png)

> **Developer preview.** Use made-up documents only. There is no signed
> installer yet, and the local models can be wrong.

## Watch the demo

[![Play the Cowork Lite walkthrough](docs/demo/walkthrough-poster.png)](docs/demo/cowork-lite-walkthrough.mp4)

[cowork-lite-walkthrough.mp4](docs/demo/cowork-lite-walkthrough.mp4) (1 min 49 s,
no sound) shows first launch, Word, Excel, PowerPoint, translation, the local
models and adding your own key.

## What it does

- **Edit first.** Files open straight in a full editor. The Assistant stays out of the way until you call it.
- **Point and ask.** Select text, cells or a slide title and it appears in the chat. "Make it bold" then changes only that, in about half a second.
- **Plan, run, undo.** For anything beyond formatting a selection, you see the changes first and choose **Run** or **Cancel**.
- **Private by default.** The AI runs on your computer. Nothing is sent to a cloud service unless you add your own key and switch it on for that job.
- **Safe saving.** You work on a copy. **Save** updates your file and keeps a backup beside it.
- **Dictation.** Speak in English or Arabic; the text waits for you to check it before sending. macOS only for now.

### One assistant for all three file types

![The total row of a budget workbook made bold from the chat](docs/demo/spreadsheet.png)

### Skills: instructions you write once

Type `/` in the chat to rewrite a document, check it before sending, or
summarise it for a manager. A check combines fixed rules (placeholders,
unfinished parts, formula errors) with a read by the model.

![The skill menu in the Assistant](docs/demo/skills.png)

### Translation mode: two documents, side by side

Open a Word file and choose **Translation mode**. Your file is on the left; add
its translation on the right. They scroll together, and you can correct the
translation as you read.

To translate a phrase or paragraph, select it and choose **Translate** in the
Assistant. You see the translation before it goes in. The Assistant can also
draft an English to Arabic translation of a whole Word file.

![An English lease beside its Arabic translation](docs/demo/translation-mode.png)

## Get started

You need macOS, [Rust](https://rustup.rs) 1.98 or newer, Node.js 24, CMake and
the Xcode Command Line Tools (`xcode-select --install`). For the local AI, plan
for 16 GB of memory. Windows and Linux builds are untested.

**1. Build the editors (once).** From the repository root, in Bash:

```bash
set -euo pipefail
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
mkdir -p .m0 apps/desktop/src-tauri/craft
while read -r editor revision; do
  src=".m0/$editor-${revision:0:7}"
  mkdir "$src"
  curl -fsSL "https://codeload.github.com/storytold/$editor/tar.gz/$revision" |
    tar -xz --strip-components=1 -C "$src"
  cargo build --locked --manifest-path "$src/Cargo.toml" \
    --target-dir .m0/target -p "$editor-cli" -p "$editor"
  cp ".m0/target/debug/$editor-cli" ".m0/target/debug/$editor" apps/desktop/src-tauri/craft/
  for file in LICENSE-APACHE LICENSE-MIT NOTICE; do
    cp "$src/$file" "apps/desktop/src-tauri/craft/$editor-$file"
  done
done <<'PINS'
wordcraft 74b7edf4d8824a7ea9566491214184f06304f385
gridcraft 75bd528a468fd42a1ad2855fd82a1d691c35bcec
deckcraft d188f9f875820488b7f6bf67b1f32e23b11fd184
PINS
sh tools/build-editors.sh   # the editors inside the window
sh tools/build-whisper.sh   # optional: Whisper dictation
```

**2. Start the app.**

```bash
npm --prefix apps/desktop ci
npm --prefix apps/desktop run desktop
```

**3. Try it.** Choose **Templates → Residential lease → Fill sample data**, create
the draft, open the **Assistant** and pick "Make all headings bold and 14 point".

## Choose the AI

**On your computer.** In **Settings**, download what you need. Each file is
checked before use.

| Model | Used for | Download |
| --- | --- | --- |
| Qwen3.5 9B | Edits, rewrites and checks | 5.68 GB |
| Gemma 4 E4B | Translation | 4.22 GB |
| Whisper medium | Dictation | 1.53 GB |

Without Whisper, dictation uses macOS speech recognition on the device.
File details are in [coworklite-models](https://github.com/AshokNaik009/coworklite-models).

**With your own account.** Settings also supports Anthropic, OpenAI, OpenRouter
and LM Studio, with a link to each key page. Keys are kept in the system
keychain. Cloud use is off for every new job. These connections have been tested
against a mock server only, not with real keys.

## Make it yours

- **Templates:** choose **New template** and write `{{field_name}}` wherever a value changes. [Example](docs/examples/templates/lease-summary.md)
- **Letterhead:** set one Word file whose header, footer and logo every new draft uses.
- **Skills:** a folder with `skill.toml`, `prompt.md` and `output.schema.json`. Copy one of the [examples](docs/examples/skills/), change its `id`, then choose **Skills → Import skill**. Skills can't run code or use the network.

## Good to know

- Checks and translations are drafts. In our own test the local model reported a problem that wasn't there, so a person must review the result. Cowork Lite does not certify, sign or stamp documents.
- Rewriting or translating a paragraph may flatten mixed formatting. Headers and footers are kept but not translated.
- PDF and scan intake are not ready. Word files can be exported as PDF.
- Working copies are stored unencrypted in `~/Library/Application Support/dev.coworklite.desktop/`.

## Development

Build the interface before the Rust checks, because the app embeds it.

```bash
npm --prefix apps/desktop run build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/desktop run test
```

[Specification](SPEC.md) · [Try-it guide](docs/beta-testing.md) · [Early test results](docs/m0-results.md)

The editors are [WordCraft](https://github.com/storytold/wordcraft),
[GridCraft](https://github.com/storytold/gridcraft) and
[DeckCraft](https://github.com/storytold/deckcraft) (MIT or Apache 2.0).
Dictation uses [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT).
Arabic text uses Noto Sans Arabic. Carlito and Liberation Sans stand in for
Calibri and Arial. All three are under the SIL Open Font License.
