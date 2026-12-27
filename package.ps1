# Makes a zip for Windows with everything the app needs: target\TrainzCollectionManager-Windows.zip
# Run it with: powershell -ExecutionPolicy Bypass -File package.ps1

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not (Test-Path "7-zip\7z.exe")) {
    throw "Put 7z.exe, 7z.dll and License.txt from https://7-zip.org in a folder called 7-zip first."
}
cargo build --release --bin trainz-collection-manager
if ($LASTEXITCODE -ne 0) { throw "The app could not be built." }

$folder = "target\TrainzCollectionManager"
if (Test-Path $folder) { Remove-Item $folder -Recurse }
New-Item $folder -ItemType Directory | Out-Null
Copy-Item "target\release\trainz-collection-manager.exe" "$folder\Trainz Collection Manager.exe"
Copy-Item "7-zip" "$folder\7-zip" -Recurse
Copy-Item "LICENSE" "$folder\LICENSE.txt"
Copy-Item "ui\icons\LICENCE.txt" "$folder\ICONS-LICENCE.txt"

Compress-Archive "$folder\*" "$folder-Windows.zip" -Force
Write-Host "Ready: $folder-Windows.zip"
