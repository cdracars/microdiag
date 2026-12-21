param([string]$Destination = (Join-Path $PSScriptRoot '../models'))
$ErrorActionPreference = 'Stop'
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../models/manifest.json') -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($artifact in $manifest.files) {
    $path = Join-Path $Destination $artifact.name
    if ((Test-Path -LiteralPath $path) -and ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -eq $artifact.sha256)) {
        Write-Host "Verified $($artifact.name)"
        continue
    }
    $part = "$path.part"
    & curl.exe --fail --location --retry 2 --output $part $artifact.url
    if ($LASTEXITCODE -ne 0) { throw "Download failed for $($artifact.name)" }
    if ((Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash.ToLowerInvariant() -ne $artifact.sha256) {
        throw "Checksum mismatch for $($artifact.name). The partial file was preserved."
    }
    Move-Item -LiteralPath $part -Destination $path -Force
}
$license = Join-Path $Destination 'LICENSE-QWEN.txt'
& curl.exe --fail --location --retry 2 --output $license 'https://modelscope.cn/models/Qwen/Qwen3-0.6B/resolve/master/LICENSE'
if ($LASTEXITCODE -ne 0) { throw 'Model license download failed' }
