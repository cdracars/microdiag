param(
    [ValidateSet('windows', 'linux')][string]$Platform = 'windows',
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    if ($Platform -eq 'linux') {
        $target = 'x86_64-unknown-linux-musl'
        $binary = 'microdiag'
        $source = Join-Path $root "target/$target/release/$binary"
        if (-not $SkipBuild) { & (Join-Path $PSScriptRoot 'build.ps1') -Platform linux }
    } else {
        $binary = 'microdiag.exe'
        $source = Join-Path $root "target/release/$binary"
        if (-not $SkipBuild) { & (Join-Path $PSScriptRoot 'build.ps1') -Platform windows }
    }
    if (-not $SkipBuild -and $LASTEXITCODE -ne 0) { throw 'Build failed' }
    $out = Join-Path $root "dist/microdiag-$Platform-x64"
    New-Item -ItemType Directory -Force -Path (Join-Path $out 'models') | Out-Null
    # Use the Windows host binary to verify both packages before copying weights.
    & (Join-Path $root 'target/release/microdiag.exe') verify --model-dir (Join-Path $root 'models')
    if ($LASTEXITCODE -ne 0) { throw 'Model verification failed' }
    Copy-Item -LiteralPath $source -Destination (Join-Path $out $binary) -Force
    foreach ($name in @('Qwen3-0.6B-Q8_0.gguf', 'tokenizer.json', 'LICENSE-QWEN.txt', 'manifest.json')) {
        Copy-Item -LiteralPath (Join-Path $root "models/$name") -Destination (Join-Path $out "models/$name") -Force
    }
    foreach ($name in @('README.md', 'LICENSE', 'THIRD_PARTY.md')) {
        Copy-Item -LiteralPath (Join-Path $root $name) -Destination (Join-Path $out $name) -Force
    }
    Write-Host "Portable package: $out"
} finally { Pop-Location }
