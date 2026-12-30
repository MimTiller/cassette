#!/usr/bin/env bash
#
# Finish a web bundle so it can be served: `idealyst build --web --release`
# leaves out four things the page needs, because they are not part of the app:
#
#   sw.js, manifest.webmanifest   the service worker and install manifest that
#                                 index.html links (committed here: deploy/web-static/)
#   icons/icon-*.png              the installed app's icons, which those two and
#                                 index.html name (drawn from the app's mark,
#                                 discord-clone/icons/sunset.svg)
#   assets/DeepFilterNet3_onnx.tar.gz   the noise-suppression model the wasm
#                                 fetches at run time (7.8 MB, deliberately not
#                                 committed; downloaded from upstream at a
#                                 pinned revision and checked against its sha256)
#
# Without them the site still loads, but it cannot be installed as an app and
# noise suppression silently does nothing.
#
#   deploy/assemble-web.sh discord-clone/dist/web      (the folder to finish, in place)
#
# The model is cached in ${RWND_CACHE:-~/.cache/rwnd}, so it is fetched once.
set -euo pipefail

dest="${1:?usage: assemble-web.sh <bundle dir, e.g. discord-clone/dist/web>}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Same pin as idealyst-native's scripts/fetch-denoise-model.sh (deep_filter v0.5.6).
REV="978576aa8400552a4ce9730838c635aa30db5e61"
SHA256="c94d91f70911001c946e0fabb4aa9adc37045f45a03b56008cb0c8244cb63616"
URL="https://raw.githubusercontent.com/Rikorose/DeepFilterNet/${REV}/models/DeepFilterNet3_onnx.tar.gz"
cache="${RWND_CACHE:-$HOME/.cache/rwnd}"
model="$cache/DeepFilterNet3_onnx.tar.gz"

[ -f "$dest/index.html" ] || { echo "error: $dest has no index.html - not a built web bundle" >&2; exit 1; }

sum() { sha256sum "$1" | cut -d' ' -f1; }
if [ ! -f "$model" ] || [ "$(sum "$model")" != "$SHA256" ]; then
    mkdir -p "$cache"
    echo "fetching the DeepFilterNet3 model (7.8 MB) from DeepFilterNet@${REV:0:7}..."
    curl --fail --location --silent --show-error --output "$model.partial" "$URL"
    if [ "$(sum "$model.partial")" != "$SHA256" ]; then
        echo "error: model checksum mismatch (expected $SHA256, got $(sum "$model.partial"))" >&2
        rm -f "$model.partial"
        exit 1
    fi
    mv "$model.partial" "$model"
fi

mkdir -p "$dest/assets" "$dest/icons"
cp "$here/web-static/sw.js" "$here/web-static/manifest.webmanifest" "$dest/"
cp "$here"/web-static/icons/*.png "$dest/icons/"
cp "$model" "$dest/assets/DeepFilterNet3_onnx.tar.gz"

# Every file index.html links to must now exist. A missing one is not a 404 on
# the server: it answers with the page itself, so nobody notices.
icons="$(grep -hoE 'icons/[A-Za-z0-9_-]+\.(png|svg)' "$dest/index.html" "$dest/manifest.webmanifest" "$dest/sw.js" | sort -u)"
for f in sw.js manifest.webmanifest assets/DeepFilterNet3_onnx.tar.gz $icons; do
    [ -s "$dest/$f" ] || { echo "error: $dest/$f is missing after assembly" >&2; exit 1; }
done
echo "assembled $dest: sw.js, manifest.webmanifest, assets/DeepFilterNet3_onnx.tar.gz (sha256 verified)"
