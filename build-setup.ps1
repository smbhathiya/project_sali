# Tests and builds Sali, and puts the app and its setup in `dist`. Works here and on GitHub.
# The version is in Cargo.toml, and the build number in build-number.txt.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$build = [int](Get-Content build-number.txt)

$iscc = @("$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles) |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing. Install it with: winget install JRSoftware.InnoSetup' }

cargo test
if ($LASTEXITCODE -ne 0) { throw 'The tests failed.' }

$env:SALI_BUILD = $build
try { cargo build --release } finally { Remove-Item Env:SALI_BUILD }
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\sali.exe "dist\Sali-$version-build-$build.exe"
& $iscc /Q "/DAppVersion=$version" "/DAppBuild=$build" installer\sali.iss
if ($LASTEXITCODE -ne 0) { throw 'The setup could not be made.' }
Write-Output "Made dist\Sali-Setup-v$version-build-$build.exe"
