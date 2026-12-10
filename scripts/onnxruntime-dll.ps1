# Puts Microsoft's onnxruntime.dll at app/src-tauri/onnxruntime.dll for the Windows app.
#
# On Windows the app loads onnxruntime at run time instead of linking it (see the `ort` entry in
# app/src-tauri/Cargo.toml), and bundles this file beside the executable
# (app/src-tauri/tauri.windows.conf.json). The version is the one the app's `ort` was built for.
# Run by `just install-app` on Windows and by the CI and release workflows.

$ErrorActionPreference = 'Stop'
# The progress bar slows Invoke-WebRequest down many times over.
$ProgressPreference = 'SilentlyContinue'

$version = '1.20.0'
$sha256 = 'B372DE85CEDD9387A0D4386B982265E8420E5BCC2F29394317E76525B832942E'

$dest = Join-Path $PSScriptRoot '..\app\src-tauri\onnxruntime.dll'
$stamp = "$dest.version"
if ((Test-Path $dest) -and (Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq $version)) {
    Write-Host "onnxruntime $version already in place"
    exit 0
}

$name = "onnxruntime-win-x64-$version"
$work = Join-Path ([System.IO.Path]::GetTempPath()) "vizier-$name"
$zip = "$work.zip"
Write-Host "fetching $name"
Invoke-WebRequest -Uri "https://github.com/microsoft/onnxruntime/releases/download/v$version/$name.zip" -OutFile $zip
$actual = (Get-FileHash -Algorithm SHA256 $zip).Hash
if ($actual -ne $sha256) {
    Remove-Item $zip
    throw "onnxruntime $version archive has SHA-256 $actual, expected $sha256"
}
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
Expand-Archive -Path $zip -DestinationPath $work
Copy-Item (Join-Path $work "$name\lib\onnxruntime.dll") $dest -Force
Set-Content -Path $stamp -Value $version
Remove-Item -Recurse -Force $work, $zip
Write-Host "onnxruntime $version -> $dest"
