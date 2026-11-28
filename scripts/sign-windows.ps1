# Подпись Windows-бинаря (Authenticode) — «издатель» в свойствах exe,
# UAC-запросе и SmartScreen берётся из Subject сертификата, а не из кода.
#
# Примеры:
#   # .pfx (файл сертификата + пароль, обычно из CI-секрета):
#   $env:WINDOWS_PFX_PASSWORD = "..."
#   ./scripts/sign-windows.ps1 -Path target/release/ld2-gpui.exe `
#       -Pfx C:\certs\ld2.pfx -Password $env:WINDOWS_PFX_PASSWORD
#
#   # сертификат уже в хранилище (HSM/токен, Cloud KSP):
#   ./scripts/sign-windows.ps1 -Path target/release/ld2-gpui.exe `
#       -Thumbprint 0123ABCD... -MachineStore
#
# Публично доверенный сертификат (OV/EV) с 2023 требует HSM/токена —
# см. docs/signing.md. Для локальной проверки подойдёт self-signed.
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [string]$Pfx,
    [string]$Password,
    [string]$Thumbprint,
    [switch]$MachineStore,
    [switch]$AllowUntrusted,
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [string]$Description = "Likedimion"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $Path)) { throw "нет файла для подписи: $Path" }
if (-not $Pfx -and -not $Thumbprint) {
    throw "нужен -Pfx <файл.pfx> (+ -Password) или -Thumbprint <отпечаток>"
}

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $roots = @(
        "${env:ProgramFiles(x86)}\Windows Kits\10\bin",
        "$env:ProgramFiles\Windows Kits\10\bin"
    )
    foreach ($root in $roots) {
        if (-not (Test-Path $root)) { continue }
        $found = Get-ChildItem $root -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    throw "signtool.exe не найден: установите Windows SDK (winget install Microsoft.WindowsSDK)"
}

$signtool = Find-SignTool

$signArgs = @(
    "sign",
    "/fd", "SHA256",
    "/td", "SHA256",
    "/tr", $TimestampUrl,
    "/d", $Description
)
if ($Pfx) {
    $signArgs += @("/f", $Pfx)
    if ($Password) { $signArgs += @("/p", $Password) }
} else {
    $signArgs += @("/sha1", $Thumbprint)
    if ($MachineStore) { $signArgs += "/sm" }
}
$signArgs += $Path

Write-Host "Подпись: $Path"
& $signtool @signArgs
if ($LASTEXITCODE -ne 0) { throw "signtool sign завершился с кодом $LASTEXITCODE" }

& $signtool verify /pa /v $Path
if ($LASTEXITCODE -ne 0) {
    if ($AllowUntrusted) {
        Write-Warning "подпись есть, но цепочка не доверена (self-signed/внутренний PKI): -AllowUntrusted"
    } else {
        throw "signtool verify: подпись не прошла проверку"
    }
}

$sig = Get-AuthenticodeSignature $Path
Write-Host ""
Write-Host "Статус:  $($sig.Status)"
Write-Host "Издатель: $($sig.SignerCertificate.Subject)"
