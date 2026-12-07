$ErrorActionPreference = "Stop"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo was not found in PATH. Install Rust (stable-x86_64-pc-windows-msvc) or run the GitHub Actions workflow in .github/workflows/build-portable-exe.yml."
}

$fxc = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\fxc.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if (-not $fxc) {
    throw "Windows 10/11 SDK fxc.exe was not found. Enable 'Desktop development with C++' with a Windows 10/11 SDK in Visual Studio Installer."
}

$env:GPUI_FXC_PATH = $fxc
$sdkBin = Split-Path $fxc
if ($env:PATH -notlike "*$sdkBin*") {
    $env:PATH = "$sdkBin;$env:PATH"
}

cargo test
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo build --release --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
$exeSrc = "target\x86_64-pc-windows-msvc\release\netflash.exe"
$exeDst = "dist\netflash.exe"
Copy-Item -Force $exeSrc $exeDst

Write-Host "Built standalone portable executable: $((Resolve-Path $exeDst).Path)"
