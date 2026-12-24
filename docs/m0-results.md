# M0 results - 24 December 2026

**Incomplete.** Only the macOS build and MCP discovery portion of the
first check has passed. Desktop development is proceeding in parallel.

## Craft CLI builds

Host: macOS 26.6.2 (25G83), arm64, 32 GiB, rustc and Cargo 1.99.1.
Used upstream source archives, unchanged lockfiles and a shared target
directory. Cargo's reported build times are not independent cold builds.

| Program | Pin | macOS build | Headless MCP | Windows | Linux |
| --- | --- | --- | --- | --- | --- |
| WordCraft 0.22.0 | `74b7edf` | Pass, 4m19s | Pass | Not run | Not run |
| GridCraft 0.20.0 | `75bd528` | Pass, 3m19s | Pass | Not run | Not run |
| DeckCraft 0.20.0 | `d188f9f` | Pass, 2m13s | Pass | Not run | Not run |

Checked the CLI argument parsers and MCP definitions at the pinned revisions.
All three accept `mcp --headless --automation-read-root DIR --automation-write-root DIR`.
WordCraft also accepts `--author "Cowork Lite"`. The probe starts separate
processes with cleared environments and empty temporary roots. It checks
protocol `2025-06-18`, server name, package version and the section 11
top-level tool names via `initialize` and `tools/list`. It does not execute
edits, validate nested commands, or prove file fidelity.

Reproduce from the repository root with each pinned source extracted under
`.m0/<name>-<short revision>`:

```sh
for source in wordcraft-74b7edf gridcraft-75bd528 deckcraft-d188f9f; do
  cargo build --locked --manifest-path ".m0/$source/Cargo.toml" \
    --target-dir .m0/target -p "${source%-*}-cli" || exit 1
done
cargo run --locked -p cl-bench -- .m0/target/debug
```

The manual `M0 Craft smoke tests` workflow pins full upstream commits.
It passed actionlint 1.7.12 locally; no hosted jobs have run.
`cargo fmt --all --check`, workspace Clippy with warnings denied and
`cargo test --workspace` passed. Desktop tests now run separately.
Do not mark the milestone complete.

## Local round-trip tool

Run against approved local files only. The destination must not exist and
must be outside any synced or version-controlled folder. It retains
confidential intake copies, SHA-256 records, work copies and saved results.

```sh
cargo run --locked -p cl-bench -- .m0/target/debug roundtrip \
  "$HOME/cowork-private-run-01" /absolute/path/to/input.docx
```

Multiple inputs are processed in argument order, one confined MCP session
per file. `open_*` and `save_*` receive only working paths. A difference,
editor warning or failed call stops the run. `report.json` records changes
by sorted part number, without client text. For safety the probe rejects
external relationships (including hyperlinks), VBA and ActiveX parts,
over 4,096 entries, over 32 MiB per part, over 128 MiB compressed or
over 256 MiB total unpacked. It is not a production file sandbox.

On macOS a generated two-paragraph English/Arabic DOCX passed an actual
WordCraft open/save and the original and intake SHA-256 matched. This is
not one of the 20 real files. Four Rust tests passed, including synthetic
header loss, moved formulas, shared strings and unsafe package rejection.
No live spreadsheet or presentation round trip has been evaluated.

The comparator checks paragraph runs, named sheets, cell contents and
formula text by address, structural counts and media hashes. It uses part
paths rather than resolving the complete relationship graph: renumbered
parts may trigger a false difference, and reordered slide references or
reassigned pictures may escape detection. It does not verify rendering,
formatting, every field type or the authenticity of the local binaries.
Use trusted local builds only. Shared formulas without explicit text
are unsupported and stop comparison.

## Remaining evidence

- No office corpus supplied: 0/20 round trips tested. No loss rate measured.
- RTL contract transformation and Microsoft Word repair check not run.
  Word was not found in `/Applications`.
- Windows engine build, model loading and unrestrained Paris checks not run.
- No blind scoring of 200 clauses or 20 scans and no 50-request Doer evaluation.
  These need approved local inputs and a translator; never put them in CI.
- No inference, memory or switching measurements. The optional 27B Doer
  does not replace either required Doer benchmark.

No stop threshold has been evaluated. The next evidence needed for the
first check is a Windows and Linux build. Keep any customer material out
of both repositories, including issues and workflow logs.

### Local engine follow-up

All four staged files passed SHA-256. On Apple silicon the Reader and 9B
Doer each returned Paris, but the initial probe aborted at process exit:
the static worker still owned the model during Metal teardown. This run
does not count as a clean pass. The worker must be joined before exit.

After closing the request channel and joining the worker on shutdown,
`target/debug/examples/health coworklite-models/staging reader doer`
returned Paris for both models and exited with status 0. This verifies
loading and switching on this Mac, not Arabic quality, scan processing,
the optional 27B model or the 50-request planning benchmark.
