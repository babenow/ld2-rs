#!/usr/bin/env bash
# Подпись macOS .app Developer ID + нотаризация — «издатель» в Gatekeeper
# берётся из сертификата Developer ID Application (яблочный аккаунт).
#
# Требуется macOS с Xcode CLT (codesign, security, xcrun, spctl).
# Использование:
#   MACOS_SIGN_IDENTITY="Developer ID Application: Имя (TEAMID)" \
#   MACOS_CERT_P12_BASE64=... MACOS_CERT_PASSWORD=... \
#   MACOS_NOTARY_KEY_BASE64=... MACOS_NOTARY_KEY_ID=... MACOS_NOTARY_ISSUER=... \
#   bash scripts/sign-macos.sh ld2.app
#
# Без MACOS_NOTARY_* — подпись будет, но без нотаризации (Gatekeeper будет
# предупреждать на чужих машинах). Секреты и выпуск сертификата —
# docs/signing.md.
set -euo pipefail

APP="${1:-target/release/bundle/osx/ld2.app}"
IDENTITY="${MACOS_SIGN_IDENTITY:-}"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "скрипт только для macOS (codesign/notarytool)" >&2
    exit 1
fi
if [ ! -d "$APP" ]; then
    echo "нет bundle: $APP (сначала scripts/package-macos.sh)" >&2
    exit 1
fi
if [ -z "$IDENTITY" ]; then
    echo "не задан MACOS_SIGN_IDENTITY (например, 'Developer ID Application: Имя (TEAMID)')" >&2
    exit 1
fi

# ── Сертификат из секрета → временная связка ключей ──
if [ -n "${MACOS_CERT_P12_BASE64:-}" ]; then
    : "${RUNNER_TEMP:=$(mktemp -d)}"
    KEYCHAIN="$RUNNER_TEMP/ld2-sign.keychain-db"
    KEYCHAIN_PASS="${MACOS_KEYCHAIN_PASSWORD:-$(openssl rand -hex 16)}"
    CERT_P12="$RUNNER_TEMP/ld2-cert.p12"
    printf '%s' "$MACOS_CERT_P12_BASE64" | openssl base64 -d > "$CERT_P12"
    security create-keychain -p "$KEYCHAIN_PASS" "$KEYCHAIN"
    security set-keychain-settings -lut 21600 "$KEYCHAIN"
    security unlock-keychain -p "$KEYCHAIN_PASS" "$KEYCHAIN"
    security import "$CERT_P12" -k "$KEYCHAIN" \
        -P "${MACOS_CERT_PASSWORD:-}" \
        -T /usr/bin/codesign -T /usr/bin/security
    security set-key-partition-list -S apple-tool:,apple:,codesign: \
        -s -k "$KEYCHAIN_PASS" "$KEYCHAIN" >/dev/null
    security list-keychains -d user -s "$KEYCHAIN"
    security default-keychain -s "$KEYCHAIN"
    rm -f "$CERT_P12"
fi

# ── Подпись: hardened runtime обязателен для нотаризации ──
CODESIGN_ARGS=(--force --options runtime --timestamp --sign "$IDENTITY")
if [ -n "${MACOS_ENTITLEMENTS:-}" ]; then
    CODESIGN_ARGS+=(--entitlements "$MACOS_ENTITLEMENTS")
fi
# Подписываем вложенные бинарники (если появятся), затем сам bundle.
if [ -d "$APP/Contents/Frameworks" ]; then
    find "$APP/Contents/Frameworks" -type f -perm -111 -print0 |
        xargs -0 -r -n1 codesign "${CODESIGN_ARGS[@]}"
fi
codesign "${CODESIGN_ARGS[@]}" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"
echo "подписано: $IDENTITY"

# ── Нотаризация ──
: "${RUNNER_TEMP:=$(mktemp -d)}"
ZIP="$RUNNER_TEMP/ld2-notarize.zip"
ditto -c -k --keepParent "$APP" "$ZIP"

notary_args=()
if [ -n "${MACOS_NOTARY_KEY_BASE64:-}" ]; then
    KEY="$RUNNER_TEMP/ld2-notary-key.p8"
    printf '%s' "$MACOS_NOTARY_KEY_BASE64" | openssl base64 -d > "$KEY"
    chmod 600 "$KEY"
    notary_args=(--key "$KEY" --key-id "${MACOS_NOTARY_KEY_ID:?}" --issuer "${MACOS_NOTARY_ISSUER:?}")
elif [ -n "${MACOS_APPLE_ID:-}" ]; then
    notary_args=(--apple-id "$MACOS_APPLE_ID" \
        --team-id "${MACOS_APPLE_TEAM_ID:?}" \
        --password "${MACOS_APPLE_APP_PASSWORD:?}")
else
    echo "нотаризация пропущена: нет MACOS_NOTARY_KEY_BASE64 или MACOS_APPLE_ID" >&2
    exit 0
fi

submit_out="$(xcrun notarytool submit "$ZIP" "${notary_args[@]}" --wait)"
echo "$submit_out"
if ! printf '%s' "$submit_out" | grep -q "status: Accepted"; then
    echo "нотаризация не принята Apple (status != Accepted) — см. вывод выше" >&2
    exit 1
fi
rm -f "$ZIP"
xcrun stapler staple "$APP"
xcrun stapler validate "$APP"
spctl -a -vv --type execute "$APP"
echo "нотаризовано и застаплено: $APP"
