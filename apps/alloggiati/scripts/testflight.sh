#!/bin/sh
# Costruisce l'app iOS firmata per l'App Store e la carica su TestFlight.
# Da eseguire su un Mac, dalla cartella apps/alloggiati:
#
#   APPLE_API_KEY=<ID chiave> APPLE_API_ISSUER=<ID emittente> \
#   APPLE_API_KEY_PATH=~/chiavi/AuthKey_<ID chiave>.p8 sh scripts/testflight.sh
#
# La chiave API di App Store Connect (ruolo App Manager o Admin) resta fuori
# dal repository. Con SOLO_BUILD=1 crea l'IPA senza caricarlo.
set -eu

: "${APPLE_API_KEY:?manca APPLE_API_KEY (ID della chiave API)}"
: "${APPLE_API_ISSUER:?manca APPLE_API_ISSUER (ID emittente)}"
: "${APPLE_API_KEY_PATH:?manca APPLE_API_KEY_PATH (percorso del file .p8)}"
[ -f "$APPLE_API_KEY_PATH" ] || { echo "File non trovato: $APPLE_API_KEY_PATH" >&2; exit 1; }
export APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH

cd "$(dirname "$0")/.."
[ -d src-tauri/gen/apple ] || { echo "Manca src-tauri/gen/apple: eseguire cargo tauri ios init" >&2; exit 1; }

# Ogni caricamento vuole un numero di build nuovo e crescente.
BUILD_NUMBER="${BUILD_NUMBER:-$(date +%Y%m%d%H%M)}"

npm ci
rm -rf src-tauri/gen/apple/build
# --build-number produrrebbe 0.1.0.N, che l'App Store rifiuta (massimo tre numeri).
cargo tauri ios build --export-method app-store-connect --ci \
  --config "{\"bundle\":{\"iOS\":{\"bundleVersion\":\"$BUILD_NUMBER\"}}}"

IPA="$(find src-tauri/gen/apple/build -name '*.ipa' | head -n 1)"
[ -n "$IPA" ] || { echo "IPA non trovato" >&2; exit 1; }
echo "IPA: $IPA (build $BUILD_NUMBER)"

[ "${SOLO_BUILD:-0}" = "1" ] && exit 0

# altool cerca AuthKey_<ID>.p8 in questa cartella.
API_PRIVATE_KEYS_DIR="$(cd "$(dirname "$APPLE_API_KEY_PATH")" && pwd)"
export API_PRIVATE_KEYS_DIR
xcrun altool --upload-app --type ios --file "$IPA" \
  --apiKey "$APPLE_API_KEY" --apiIssuer "$APPLE_API_ISSUER"
