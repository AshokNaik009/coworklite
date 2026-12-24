# Cowork Lite

An offline-first desktop assistant for English–Arabic legal translation offices
in the UAE. The goal is to prepare drafts, edit Office files through chat and
check them before a sworn translator reviews them. **Cowork Lite does not
certify, sign or stamp documents.**

**Developer preview · use synthetic documents only.** Create reusable
templates, import translation instructions, generate a real Word draft,
preview a proposed edit, run it and undo it. No cloud key or local weights
are needed for this workflow.

[Watch the updated walkthrough](docs/demo/cowork-lite-walkthrough.mp4) ·
[Beta test guide](docs/beta-testing.md) · [M0 test results](docs/m0-results.md) ·
[Full product specification](SPEC.md)

![Cowork Lite showing a Word document and a proposed rent change](docs/demo/05-plan.png)

### What this build does not do

The local assistant recognises a small set of edit commands, not arbitrary
instructions. Doer-driven planning, the sandbox, a resumable translation
queue, translation memory, complete role-based approvals, spreadsheet and
slide chat commands, PDF intake and OCR are not ready. The Word editor
can export a PDF; this is not PDF ingestion. Arabic UI coverage is partial.
There is no signed installer. The spec describes goals, not shipped features.

## Prerequisites

| Component | What you need |
| --- | --- |
| Rust tools | `rustup`, Rust 1.98 or newer, Cargo, rustfmt and Clippy |
| Desktop interface | Node.js 24 LTS and npm. Tested dependency installation with Node 24.21.0. Node 22.1 is too old for the pinned Vite version. |
| macOS | Xcode Command Line Tools (`xcode-select --install`). WebKit is supplied by macOS. |
| Windows | Microsoft C++ Build Tools with the Desktop development with C++ workload, Windows SDK and WebView2 |
| Linux development | WebKitGTK 4.1 and native build dependencies. Follow the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your distribution. |
| Document editors | Separate, pinned WordCraft, GridCraft and DeckCraft desktop and command-line binaries. macOS dictation also requires the Swift compiler at build time. |
| Optional local AI | CMake and Clang for the engine. Plan for 16 GB RAM and 10.89 GB of weights for the default pair including vision. The Reader alone needs a 4.22 GB download. |

The file probe needs neither a model nor a cloud key. Network access is
needed for initial tool and dependency downloads. Keep real files, keys,
model weights and unsanitised logs out of this public repository.

## Build the editors once

From the repository root, build each upstream CLI from its pinned commit
(Bash, Git, curl and tar):

```bash
set -euo pipefail
rustc --version
rustup component add rustfmt clippy
mkdir -p .m0 apps/desktop/src-tauri/craft
while read -r editor revision; do
  src=".m0/$editor-$revision"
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
```

These commands target macOS. The app verifies the editor hashes captured
at build time. Build only from trusted sources. The binaries and licence
copies are local build resources, not committed to this repository.

## Start the desktop app

From the repository root after preparing the editors:

```bash
node --version  # use Node 24, e.g. nvm use 24
npm --prefix apps/desktop ci
npm --prefix apps/desktop run desktop
```

The desktop command builds the React interface and starts the Rust/Tauri
app. Vite alone cannot open documents. On macOS local jobs and SQLite data
are under `~/Library/Application Support/dev.coworklite.desktop/`. This
directory contains unencrypted working copies; do not use real case files.

**First run:** Templates → Residential lease → Use template → Fill sample
data → Create Word draft. In the assistant, choose “Change the rent to
AED 6,000”. Check the exact match, click **Run**, then **Undo last edit**.
Use **Export** with a new filename. Saving over existing files is refused.

**Guide** opens a practice lease and links to model settings. **Jobs → Delete**
asks for confirmation and moves a job to **Trash**. Restore it there to
recover its history. This is not permanent erasure.

**Desktop editing:** use **Open Office file** for DOCX, XLSX or PPTX.
The filename supplies the job title. Import keeps a byte-for-byte working
copy without converting the file. Protected files, active content and
external relationships (including hyperlinks) are refused.
**Templates** also creates blank spreadsheets and presentations. Open
the working copy in WordCraft, GridCraft or DeckCraft. Save in place and
quit that editor, then review the changes before saving a new version.
Save As to another path is not picked up. Only Word jobs have chat.

**Dictation on macOS:** select EN or AR next to the microphone in chat.
Allow microphone and speech access, speak, then stop and review the draft
before sending. Dictation requires on-device language support and stops
after 45 seconds. It does not fall back to cloud recognition.

**Quick text edit:** use this secondary button in the Word preview toolbar.
Type directly into the page, including
multiple paragraphs and repeated text. **Save changes** (Cmd/Ctrl+S) creates
one version. **Back** lets you discard edits. This is a body-text editor,
not a layout or rich-text editor. Translated paragraphs must stay aligned
with the source. For a bulk change you can also use a chat plan, for example
`Change the reference number from DXB to SSE`. Review both occurrences of
`SSE-2026-014` before running it. Both workflows support Undo.

Choose **Settings → Appearance** or use the sidebar to switch themes. The
choice is saved locally; the Word preview still shows the printed colours.

## Optional: run the document probe

Check all three editor connections, then try a **synthetic** Office file:

```bash
cargo run --locked -p cl-bench -- .m0/target/debug
cargo run --locked -p cl-bench -- .m0/target/debug roundtrip \
  "$HOME/cowork-test-01" "/absolute/path/to/example.docx"
```

Use a **new, private, non-synced output folder** each time. You can pass
multiple `.docx`, `.xlsx` and `.pptx` paths. The probe keeps a copy, records
its SHA-256 and asks the editor to open and save a working copy. Inspect
`case-01/report.json` for differences. The tool stops on the first
difference or error. A clean comparison does not prove visual fidelity.

## Model setup

**Settings → Local models** shows local files without contacting a server.
Choose **Download** or **Resume** for a pinned Hugging Face file, or the
folder icon to install a matching local GGUF. Downloads are opt-in and
checked against build-time sizes and SHA-256 hashes. The signed online
catalogue is not yet deployed. The app uses `CL_MODEL_DIR` if set;
development builds otherwise detect `coworklite-models/staging` in this
checkout, falling back to the app data `models` directory.

To enable experimental offline Reader translation, install CMake and Clang,
then run from the project root:

```bash
npm --prefix apps/desktop run desktop -- --features local
```

Choose **Verify** next to Reader to load and health-check it. A file marked
**Downloaded** has the expected length, **Verified** means its checksum
passed, and **Ready** means the Reader also passed its load test. The
default build can manage files but does not run inference. The Doer and
vision files can be staged; they do not enable open-ended chat or OCR yet.
Only use fictional test data. Translation accuracy has not been validated.

The optional cloud path is experimental and has not been tested against a
live provider. Open a template job, choose **Job settings**, select a skill,
enter your own API key and compatible model ID, and confirm permission
for that job. The key is stored in the OS keychain. Choosing **Translate
to Arabic** and approving the plan sends paragraph text and the selected
prompt to the provider. Do not use confidential material. There is no
automatic fallback. Imported Word documents cannot be translated in this
build because rebuilding them could lose non-text content.

[Model metadata](https://github.com/AshokNaik009/coworklite-models) lists
the Reader, vision projector, default 9B Doer and optional 27B Doer. The
larger Doer adds 16.74 GB if you keep both. These are alternatives, not
two required planners. A `.part` file is incomplete; never rename it to
force the app to load it. A verified hash is not a model quality test.

## Skills: repeat an instruction consistently

A **skill** tells the model how to handle one task. A **template** supplies
the document's structure. For example, use the same lease template for
every job, but choose wording instructions appropriate to each client.

Start with the [UAE lease clause example](docs/examples/skills/uae-lease-clause/).
Copy the folder. The example ID is already installed, so change `id` to
something unique such as `office-tenancy-v2` and give it a distinct title.

| File | What to customise |
| --- | --- |
| [skill.toml](docs/examples/skills/uae-lease-clause/skill.toml) | Title, version, model role, segment types, context limits and checks |
| [prompt.md](docs/examples/skills/uae-lease-clause/prompt.md) | The task, things to preserve, what to do when unsure and the data placeholders |
| [output.schema.json](docs/examples/skills/uae-lease-clause/output.schema.json) | The exact JSON fields allowed in a response |

For more reliable drafts:

1. Give each skill one task. “Translate one rental payment clause into
   formal UAE legal Arabic” is easier to review than “improve this contract”.
2. Use synthetic examples rather than client documents. Names, terms,
   neighbours and examples are empty context fields until memory is wired.
3. Say which dates, codes, amounts, negations and formatting tags must
   survive. Never let the model fill in a missing party or payment date.
4. Test a normal clause, a missing value and a sentence that looks like
   an instruction. Check that the last one is translated, not obeyed.
5. Increment `version` after review. Compare the old and new drafts on
   the same examples before adopting a change.

**Install:** Skills → Import skill → Choose files. Select the three files
together, inspect the prompt and choose **Install skill**. Open a job,
click **Skill**, select your skill, then save. Import is local, not cloud
upload. Only Reader paragraph skills with `tools = []`, a single string
`target` and the standard checks are accepted. The checks listed in the
skill are declarations; automatic review currently checks facts and tags,
not a complete glossary or approval workflow.

![Review a custom skill before installation](docs/demo/07-import.png)

## Templates: reuse a document without reusing client data

The [lease summary starter](docs/examples/templates/lease-summary.md)
shows the `{{field_name}}` convention. It is a drafting aid, not an
approved legal form.

1. Choose **Templates → New template**, or the copy icon on an existing card.
2. Enter a title, optional description and body. Use `# ` for the document
   title, `## ` for section headings and `{{tenant_name}}` for a field.
   Other Markdown formatting is not interpreted. Keep field names lowercase
   with underscores or digits. Use up to 40 distinct fields.
3. **Save template**, then **Use template**. Fill every required field once.
   Check the live preview, including repeated values.
4. **Create Word draft** writes a separate file. Edits never change the
   template. The saved template is available to future jobs.

![Preview a filled template with sample data](docs/demo/03-fill.png)

Before sharing a template, remove tracked revisions, comments, hidden
content, metadata, signatures, seals and previous clients' details.
Keep the master free of live names and identification numbers. A sworn
translator must review the completed document before delivery.

## Development checks

Build the frontend before checking Rust so Tauri has assets to embed.

```bash
npm --prefix apps/desktop run build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
CL_TEST_CRAFT="$PWD/apps/desktop/src-tauri/craft" cargo test -p cl-core manual_save -- --ignored
npm --prefix apps/desktop run test
```

For beta feedback, record the OS, file type, steps, expected result and
actual result. Reproduce with synthetic data before sharing a screenshot.
Never post a client file or an API key in an issue.
