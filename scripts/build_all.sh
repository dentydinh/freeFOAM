#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

(
  cd "$ROOT"
  cargo build --release
)

ENGINE_SRC="$ROOT/src/engine"
ENGINE_BUILD="$ROOT/build/engine-linux"
CMAKE_CACHE="$ENGINE_BUILD/CMakeCache.txt"

(
  cd "$ENGINE_SRC"
  if [ ! -f "$CMAKE_CACHE" ]; then
    cmake --preset linux-x64-release
  fi
  cmake --build --preset linux-x64-release --parallel "$(nproc)"
)

DIST_STUDIO="$ROOT/dist/studio"
DIST_ENGINE="$ROOT/dist/engine"
rm -rf "$DIST_STUDIO" "$DIST_ENGINE"
mkdir -p "$DIST_STUDIO" "$DIST_ENGINE"

cp -f "$ROOT/target/release/freefoam-studio" "$DIST_STUDIO/freefoam-studio"

if [ -f "$ENGINE_BUILD/freeFOAM-engine" ]; then
  cp -f "$ENGINE_BUILD/freeFOAM-engine" "$DIST_ENGINE/freeFOAM-engine"
fi
find "$ENGINE_BUILD" -maxdepth 1 -type f -name "*.so*" -exec cp -a {} "$DIST_ENGINE/" \;
for sub in omniSolid usd; do
  if [ -d "$ENGINE_BUILD/$sub" ]; then
    cp -a "$ENGINE_BUILD/$sub" "$DIST_ENGINE/$sub"
  fi
done

VTK_SO_COUNT=$(find "$DIST_ENGINE" -maxdepth 1 -type f -name "*vtk*.so*" | wc -l)
echo "VTK_SO_COUNT=$VTK_SO_COUNT"
if [ "$VTK_SO_COUNT" -ne 0 ]; then
  echo "Expected VTK_SO_COUNT == 0, found $VTK_SO_COUNT" >&2
  exit 1
fi
