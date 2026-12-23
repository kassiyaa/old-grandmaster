# Derler ve calisir program klasorunu (Program\) hazirlar. Programi calistirmaz.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
New-Item -ItemType Directory -Force 'Program\bin' | Out-Null
Copy-Item 'target\release\old-grandmaster.exe' 'Program\Old Grandmaster.exe' -Force
if (Test-Path 'bin') { Copy-Item 'bin\*.exe' 'Program\bin\' -Force }
Write-Host 'Hazir: Program\Old Grandmaster.exe'
