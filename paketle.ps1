# GitHub'a yüklenecek kaynak klasörünü ve taşınabilir zip'i dagitim\ içine üretir.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Derlenen dosyada bu bilgisayarın klasör adları (kullanıcı adı) kalmasın.
# Klasör adında boşluk olabileceği için ayraç olarak 0x1F kullanılır.
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=kullanici$([char]0x1F)--remap-path-prefix=$PSScriptRoot=."
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release --target-dir target\paket
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$cikti = Join-Path $PSScriptRoot 'dagitim'
if (Test-Path $cikti) { Remove-Item $cikti -Recurse -Force -Confirm:$false }
$kaynak = New-Item -ItemType Directory -Force (Join-Path $cikti 'kaynak')
$tasinabilir = New-Item -ItemType Directory -Force (Join-Path $cikti 'Old Grandmaster')

Copy-Item -Recurse src, ui, assets, icons, capabilities, docs -Destination $kaynak
Remove-Item (Join-Path $kaynak 'assets\respawn_tr.png') -ErrorAction SilentlyContinue -Confirm:$false
Copy-Item Cargo.toml, Cargo.lock, build.rs, build.ps1, paketle.ps1, tauri.conf.json, .gitignore, README.md, SORUMLULUK_REDDI.md, LICENSE, UCUNCU_TARAF_LISANSLARI.txt -Destination $kaynak

Copy-Item 'target\paket\release\old-grandmaster.exe' (Join-Path $tasinabilir 'Old Grandmaster.exe')
Copy-Item README.md, SORUMLULUK_REDDI.md, LICENSE, UCUNCU_TARAF_LISANSLARI.txt -Destination $tasinabilir
Copy-Item ui\pirata-OFL.txt (Join-Path $tasinabilir 'PIRATA_ONE_LISANSI.txt')
New-Item -ItemType Directory -Force (Join-Path $tasinabilir 'veri') | Out-Null
Set-Content -Encoding utf8 (Join-Path $tasinabilir 'veri\BENI_SILME.txt') 'Programin ayarlari bu klasore yazilir.'

Compress-Archive -Path $tasinabilir -DestinationPath (Join-Path $cikti 'old-grandmaster-portable.zip') -Force
Write-Host 'Hazir: dagitim\kaynak ve dagitim\old-grandmaster-portable.zip'
