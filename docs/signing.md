# Подпись приложения и «издатель»

«Издатель» (Publisher) в Windows и macOS — это **не строка в коде и не поле
в `Cargo.toml`**, а сертификат, которым подписан бинарь:

| ОС | Что видит пользователь | Чем задаётся |
|---|---|---|
| Windows | «Издатель: …» в UAC и SmartScreen, вкладка «Цифровые подписи» в свойствах exe | Authenticode-подпись, Subject сертификата (`CN`/`O`) |
| macOS | имя разработчика в Gatekeeper, «Подписано: Developer ID Application: …» | `codesign` сертификатом Developer ID + нотаризация Apple |
| Linux | поля издателя нет | `SHA256SUMS` (+ опционально GPG, ADR-001) |

Скрипты в репозитории: [`scripts/sign-windows.ps1`](../scripts/sign-windows.ps1),
[`scripts/sign-macos.sh`](../scripts/sign-macos.sh). Release-workflow
(`.github/workflows/release.yml`) вызывает их автоматически, **если заданы
секреты**; без секретов собирается dev-only артефакт (Windows — без подписи,
macOS — ad-hoc `codesign -`).

---

## Windows (Authenticode)

### Как это выглядит

После подписи в свойствах exe появляется вкладка «Цифровые подписи», а при
запуске SmartScreen/UAC показывает имя из сертификата, например
`Издатель: Likedimion Studio`. Проверка:

```powershell
Get-AuthenticodeSignature .\ld2-gpui.exe | Format-List Status, SignerCertificate
# Status: Valid; Subject: CN=Likedimion Studio, O=...
```

### Что нужно для публичного доверия

С июня 2023 CA/Browser Forum требует хранить приватный ключ публично
доверенного кода-сертификата в **HSM/токене** — «просто pfx из интернета»
для публичного доверия больше не выдают. Рабочие варианты:

1. **Azure Trusted Signing** (рекомендуется для CI) — сертификат и ключ в
   облаке Azure, подпись через `signtool` + Trusted Signing dlib или
   GitHub Action `azure/trusted-signing-action`. Нужны Azure-подписка,
   пройденная Identity Validation (физлицо/ИП/юрлицо) и ~$9.99/мес.
   Издателем будет название, подтверждённое в Azure.
2. **OV/EV сертификат от CA** (Sectigo, DigiCert, GlobalSign, …) с облачным
   HSM (DigiCert KeyLocker, SSL.com eSigner) или USB-токеном на
   self-hosted runner. В CI удобнее облачный HSM.
3. **Self-signed** — только для локальной проверки механики подписи:
   `New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=Likedimion Studio"`.
   Издатель в свойствах появится, но на чужих ПК подпись будет
   «Unknown/Untrusted», SmartScreen продолжит предупреждать. Скрипт в этом
   случае запускайте с `-AllowUntrusted` (иначе `signtool verify` ожидаемо
   падает на недоверенной цепочке).

### Локальная подпись (PFX)

```powershell
# 1) сертификат с приватным ключом в .pfx (для self-signed/внутреннего PKI)
$env:WINDOWS_PFX_PASSWORD = "..."
./scripts/sign-windows.ps1 -Path target/release/ld2-gpui.exe `
    -Pfx C:\certs\ld2.pfx -Password $env:WINDOWS_PFX_PASSWORD
```

Скрипт сам находит `signtool.exe` (Windows SDK), ставит SHA-256 и
timestamp (иначе подпись истечёт вместе с сертификатом), затем делает
`signtool verify /pa` и печатает Subject (издателя).

Вручную то же самое:

```powershell
signtool sign /fd SHA256 /td SHA256 /tr http://timestamp.digicert.com `
  /f C:\certs\ld2.pfx /p $env:WINDOWS_PFX_PASSWORD `
  /d "Likedimion" target\release\ld2-gpui.exe
signtool verify /pa /v target\release\ld2-gpui.exe
```

Если сертификат уже в хранилище (токен/HSM/Cloud KSP):

```powershell
./scripts/sign-windows.ps1 -Path target/release/ld2-gpui.exe `
    -Thumbprint 0123ABCD... -MachineStore
```

### CI-секреты

| Секрет | Значение |
|---|---|
| `WINDOWS_PFX_BASE64` | `.pfx` в base64 (одна строка) |
| `WINDOWS_PFX_PASSWORD` | пароль `.pfx` |

```powershell
# получить base64 для секрета
[Convert]::ToBase64String([IO.File]::ReadAllBytes("C:\certs\ld2.pfx")) |
  Set-Clipboard
```

### Про SmartScreen

Подпись убирает «Unknown publisher», но **репутация SmartScreen** у нового
сертификата/файла набирается постепенно. EV-сертификаты и Azure Trusted
Signing обычно дают доверие быстрее; полностью «мгновенно» его не
гарантирует никто. Это не ошибка сборки.

---

## macOS (Developer ID + нотаризация)

Нужен Apple Developer Program (99 $/год) и сертификат
**Developer ID Application** (Keychain Access → Certificate Assistant или
developer.apple.com → Certificates). Нотаризация обязательна: без неё
Gatekeeper на чужом Mac скажет «приложение повреждено/от неизвестного
разработчика».

### 1. Сертификат → секрет

Экспортируйте сертификат с приватным ключом в `.p12` (Keychain Access →
«Экспортировать»), затем:

```bash
openssl base64 -in ld2-developer-id.p12 -A > cert.b64   # в секрет
security find-identity -v -p codesigning                 # точное имя identity
# → "Developer ID Application: Likedimion (TEAMID)"
```

### 2. Ключ нотаризации (App Store Connect API)

В App Store Connect → Users and Access → Integrations → App Store Connect API
создайте ключ с ролью Developer; скачайте `AuthKey_XXXXXXXXXX.p8`.
Нужны: файл ключа, Key ID, Issuer ID.

```bash
openssl base64 -in AuthKey_XXXXXXXXXX.p8 -A > notary-key.b64
```

Альтернатива — Apple ID + app-specific password (менее удобно для CI):
`MACOS_APPLE_ID`, `MACOS_APPLE_TEAM_ID`, `MACOS_APPLE_APP_PASSWORD`.

### 3. Подпись и нотаризация

```bash
# 1) собрать .app (Info.plist, icon.icns)
APP=ld2.app BIN=target/release/ld2-gpui bash scripts/package-macos.sh

# 2) Developer ID + hardened runtime + notarytool + staple
MACOS_SIGN_IDENTITY="Developer ID Application: Likedimion (TEAMID)" \
MACOS_CERT_P12_BASE64="$(cat cert.b64)" \
MACOS_CERT_PASSWORD="..." \
MACOS_NOTARY_KEY_BASE64="$(cat notary-key.b64)" \
MACOS_NOTARY_KEY_ID="XXXXXXXXXX" \
MACOS_NOTARY_ISSUER="00000000-0000-0000-0000-000000000000" \
bash scripts/sign-macos.sh ld2.app
```

Скрипт:

1. импортирует `.p12` во временную связку ключей;
2. подписывает bundle с `--options runtime --timestamp`
   (`MACOS_ENTITLEMENTS=path.plist` — если нужны entitlements);
3. заливает zip в `notarytool --wait`;
4. `stapler staple` + `spctl -a -vv --type execute`.

Проверка:

```bash
codesign -dv --verbose=4 ld2.app        # Authority: Developer ID Application: ...
spctl -a -vv --type execute ld2.app     # accepted, source=Notarized Developer ID
```

### CI-секреты

| Секрет | Значение |
|---|---|
| `MACOS_SIGN_IDENTITY` | `Developer ID Application: Имя (TEAMID)` |
| `MACOS_CERT_P12_BASE64` | `.p12` в base64 |
| `MACOS_CERT_PASSWORD` | пароль `.p12` |
| `MACOS_NOTARY_KEY_BASE64` | `AuthKey_*.p8` в base64 |
| `MACOS_NOTARY_KEY_ID` | Key ID из App Store Connect |
| `MACOS_NOTARY_ISSUER` | Issuer ID |
| `MACOS_APPLE_ID` / `MACOS_APPLE_TEAM_ID` / `MACOS_APPLE_APP_PASSWORD` | альтернатива API-ключу |

Без `MACOS_SIGN_IDENTITY` workflow делает ad-hoc подпись — такой `.app`
запускается только локально (dev-only), для релиза это не годится.

---

## Linux

Поля «издатель» в бинаре нет. Целостность релиза закрывают `SHA256SUMS-*.txt`
(уже публикуются) и, при необходимости, GPG-подпись артефактов/тегов
(ADR-001, `CONTRIBUTING.md`).

---

## Итог: что сделать один раз

1. Windows: получить сертификат (Azure Trusted Signing или OV/EV) → положить
   `WINDOWS_PFX_BASE64` + `WINDOWS_PFX_PASSWORD` в GitHub Secrets
   (или перейти на `azure/trusted-signing-action`).
2. macOS: Apple Developer Program → Developer ID Application → `.p12` и
   notary-ключ → пять секретов `MACOS_*`.
3. Поставить тег `vX.Y.Z` — workflow подпишет exe и `.app`, нотаризует и
   застаплит bundle, затем упакует `.zip`/`.dmg`.
