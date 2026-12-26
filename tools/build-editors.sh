#!/bin/sh
# Build the pinned editors' own web versions and place them where the desktop
# app serves them. Needs: rustup target add wasm32-unknown-unknown, and trunk.
# The sources are the pinned checkouts in .m0, the same ones as the CLIs.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
trunk=${TRUNK:-trunk}
for source in wordcraft-74b7edf gridcraft-75bd528 deckcraft-d188f9f; do
  name=${source%-*}
  dir=$root/.m0/$source
  (cd "$dir/apps/$name-web" && CARGO_TARGET_DIR=$root/.m0/target-web "$trunk" build --release --locked)
  mkdir -p "$root/apps/desktop/public/editors/$name"
  rsync -a --delete --exclude .trunk-lock --exclude .stage "$dir/dist/web/" "$root/apps/desktop/public/editors/$name/"
  perl "$root/tools/editor-page.pl" "$root/apps/desktop/public/editors/$name/index.html"
  cp "$dir"/LICENSE* "$dir"/NOTICE* "$root/apps/desktop/public/editors/$name/" 2>/dev/null || true
done
