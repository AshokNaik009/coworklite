#!/bin/sh
# Builds whisper.cpp's command-line program for dictation. It runs as its own
# process: linking it into the app would clash with the copy of ggml inside the
# language model engine.
set -eu
cd "$(dirname "$0")/.."
commit=96ec4d9823e9d0211944172da35f9f29134af990 # v1.9.6
src=.m0/whisper-$commit
if [ ! -d "$src" ]; then
  git init -q "$src"
  git -C "$src" fetch -q --depth 1 https://github.com/ggml-org/whisper.cpp "$commit"
  git -C "$src" checkout -q FETCH_HEAD
fi
test "$(git -C "$src" rev-parse HEAD)" = "$commit"
cmake -S "$src" -B "$src/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
  -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_NATIVE=OFF -DWHISPER_BUILD_TESTS=OFF \
  -DWHISPER_BUILD_SERVER=OFF -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0
cmake --build "$src/build" --target whisper-cli --parallel 6
mkdir -p apps/desktop/src-tauri/craft
cp "$src/build/bin/whisper-cli" apps/desktop/src-tauri/craft/whisper-cli
cp "$src/LICENSE" apps/desktop/src-tauri/craft/whisper-LICENSE
