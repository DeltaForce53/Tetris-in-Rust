#!/bin/sh
# Assemble le site (web/dist) et le serveur (web/bin) :
#  - logique du jeu compilée en WebAssembly,
#  - serveur du classement compilé en binaire statique (musl).
set -e
cd "$(dirname "$0")"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

cargo build --release --target wasm32-unknown-unknown
[ -f static/icons/icon-512.png ] || python3 tools/make_icons.py
mkdir -p dist bin data
cp -r static/. dist/
cp target/wasm32-unknown-unknown/release/tetris_web.wasm dist/tetris.wasm

(cd ../server && cargo build --release --target x86_64-unknown-linux-musl)
# Copie puis renommage : remplacement atomique, même si le serveur tourne.
cp ../server/target/x86_64-unknown-linux-musl/release/tetris-server bin/tetris-server.new
mv bin/tetris-server.new bin/tetris-server

echo "Site prêt dans $(pwd)/dist, serveur dans $(pwd)/bin"
echo "Pour appliquer une mise à jour du serveur : docker compose restart"
