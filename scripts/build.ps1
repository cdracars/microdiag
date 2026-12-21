param([ValidateSet('windows', 'linux')][string]$Platform = 'windows', [switch]$Test)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$previousPath = $env:PATH
$previousLibraryPath = $env:LIBRARY_PATH
Push-Location $root
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:PATH = "$(Join-Path $env:USERPROFILE '.cargo/bin');$env:PATH"
    }
    if ($Platform -eq 'windows') {
        $llvm = Join-Path $root '.tools/llvm-mingw-20261215-ucrt-x86_64/bin'
        if (Test-Path -LiteralPath $llvm) { $env:PATH = "$llvm;$env:PATH" }
        $libdir = (& rustup run stable-x86_64-pc-windows-gnu rustc --print target-libdir).Trim()
        if ($LASTEXITCODE -ne 0) { throw 'Cannot locate Rust target libraries' }
        $nativeLibs = Join-Path $libdir 'self-contained'
        # Append Rust's GCC archives after the LLVM toolchain's own CRT libraries.
        $env:LIBRARY_PATH = $nativeLibs
        if ($previousLibraryPath) { $env:LIBRARY_PATH += ";$previousLibraryPath" }
        if ($Test) { & rustup run stable-x86_64-pc-windows-gnu cargo test --locked --release }
        else { & rustup run stable-x86_64-pc-windows-gnu cargo build --locked --release }
    } else {
        & rustup target add x86_64-unknown-linux-musl --toolchain stable-x86_64-pc-windows-gnu
        if ($LASTEXITCODE -ne 0) { throw 'Rust target installation failed' }
        if ($Test) { throw 'Run Linux tests through a Linux Rust toolchain; cross-build packages without -Test' }
        & rustup run stable-x86_64-pc-windows-gnu cargo build --locked --release --target x86_64-unknown-linux-musl
    }
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally {
    $env:PATH = $previousPath
    $env:LIBRARY_PATH = $previousLibraryPath
    Pop-Location
}
