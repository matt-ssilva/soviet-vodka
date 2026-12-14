#!/usr/bin/env bash
# Packages a soviet-vodka portable release from Linux cross-builds, with the
# layout of scripts/build-release.ps1: dist/vodka-win64/, dist/vodka-win64.zip
# and dist/SHA256SUMS.txt. See docs/soviet-vodka.md for the builds.
#
# usage: scripts/package-soviet.sh VODKA_EXE LAUNCHER_EXE
#   Both executables must carry the same VODKA-BUILD-ID, of a commit with HEAD's sources.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
[[ $# -eq 2 ]] || { echo 'usage: scripts/package-soviet.sh VODKA_EXE LAUNCHER_EXE' >&2; exit 2; }
exe=$1 launcher=$2

build_id() { grep -aoE 'VODKA-BUILD-ID:[0-9a-z-]+;' "$1" | head -n1 | sed 's/^VODKA-BUILD-ID://; s/;$//'; }
id=$(build_id "$exe")
[[ -n $id && $id == "$(build_id "$launcher")" ]] || { echo "Build IDs differ or are missing: '$id' / '$(build_id "$launcher")'." >&2; exit 1; }
# The binaries' commit must hold the same sources as HEAD (docs and this script aside).
commit=${id%%-*}
git cat-file -e "$commit^{commit}" 2>/dev/null || { echo "Build ID $id names no commit here." >&2; exit 1; }
git diff --quiet "$commit" HEAD -- . ':(exclude)docs' ':(exclude)*.md' ':(exclude)scripts/package-soviet.sh' ':(exclude)scripts/ivy-audit.py' ||
    { echo "Sources changed since $commit, the commit of build $id: rebuild." >&2; exit 1; }
git diff --quiet HEAD -- . ':(exclude)docs' ':(exclude)*.md' ':(exclude)scripts/package-soviet.sh' ':(exclude)scripts/ivy-audit.py' ||
    { echo 'Uncommitted source changes: commit and rebuild.' >&2; exit 1; }
grep -aq 'VODKA-CPU:ivybridge;' "$exe" || { echo "$exe is not an Ivy Bridge build." >&2; exit 1; }
if grep -aq 'VODKA-CPU:x86-64-v3;' "$exe"; then echo "$exe is an x86-64-v3 build." >&2; exit 1; fi

shaders=target/shader-replace
retired=$(sed -n '/^const RETIRED/,/^];/p' crates/larp-gpu/src/retired_shaders.rs | grep -oE '"[0-9a-f]{16}\.(compute|pixel|vertex|mesh)"' | tr -d '"')
dist=dist pkg=dist/vodka-win64
rm -rf "$pkg" dist/vodka-win64.zip dist/SHA256SUMS.txt
mkdir -p "$pkg"/{linux,scripts,licenses,shader-replace/nvidia-od}
cp "$exe" "$pkg/vodka.exe"
cp "$launcher" "$pkg/vodka-launcher.exe"
cp LICENSE README.md CHANGELOG.md "$pkg/"
cp linux/run.sh linux/setup.sh linux/common.sh linux/README.md "$pkg/linux/"
cp scripts/get-runtimes.ps1 "$pkg/scripts/"
cp crates/larp-gpu/d3d12ma/LICENSE.txt "$pkg/licenses/D3D12MA-LICENSE.txt"
cp crates/larp-gpu/d3d12ma/NOTICES.txt "$pkg/licenses/D3D12MA-NOTICES.txt"
cp crates/larp-ultrawide/CREDITS.txt "$pkg/licenses/VI-Ultrawide-CREDITS.txt"

count=0
for src in shaders/replace/*; do
    name=$(basename -- "$src")
    stem=${name%.*} ext=${name##*.}
    grep -qxF "$stem" <<<"$retired" && continue
    case $ext in
        hlsl) out="$shaders/$stem.dxil" ;;
        views|interface|cbvs|srvs|tsrvs|tuavs) out="$shaders/$name" ;;
        *) continue ;;
    esac
    [[ -s $out && ! $out -ot $src ]] || { echo "Missing or stale $out: build vodka.exe first." >&2; exit 1; }
    [[ $ext == hlsl ]] || cmp -s "$out" "$src" || { echo "$out differs from $src." >&2; exit 1; }
    cp "$out" "$pkg/shader-replace/"
    count=$((count + 1))
done
od=191ecaed66eea3b1.compute.dxil
[[ -s $shaders/nvidia-od/$od ]] || { echo "Missing $shaders/nvidia-od/$od." >&2; exit 1; }
cmp -s "$shaders/nvidia-od/$od" "$shaders/$od" && { echo "nvidia-od/$od equals the optimized shader." >&2; exit 1; }
cp "$shaders/nvidia-od/$od" "$pkg/shader-replace/nvidia-od/"

(cd "$dist" && find vodka-win64 -type f | LC_ALL=C sort | TZ=UTC zip -q -X -9 -@ vodka-win64.zip)
(cd "$dist" && sha256sum vodka-win64.zip > SHA256SUMS.txt)
echo "Packaged build $id: $count shader files, $(du -h "$dist/vodka-win64.zip" | cut -f1) -> $dist/vodka-win64.zip"
cat "$dist/SHA256SUMS.txt"
