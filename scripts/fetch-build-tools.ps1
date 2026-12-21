$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $root '.tools'
$archive = Join-Path $tools 'llvm-mingw.zip'
$hash = '3a8a99a53ba23f48e8f9c41214e3170a97aeb1b0b7d9dd2eb4e2c514669a2797'
$url = 'https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-x86_64.zip'
New-Item -ItemType Directory -Force -Path $tools | Out-Null
if (-not (Test-Path -LiteralPath $archive) -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $hash) {
    & curl.exe --fail --location --retry 2 --output $archive $url
    if ($LASTEXITCODE -ne 0) { throw 'LLVM-MinGW download failed' }
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $hash) { throw 'LLVM-MinGW checksum mismatch' }
Expand-Archive -LiteralPath $archive -DestinationPath $tools -Force
Write-Host 'Build tools are available locally in .tools. They are not needed by the portable app.'
