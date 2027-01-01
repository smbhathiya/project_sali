# Makes a release: tests, builds with the next build number, and puts the app in `dist`.
# The version itself (such as 0.2.0) is in Cargo.toml.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$build = [int](Get-Content build-number.txt) + 1

cargo test
if ($LASTEXITCODE -ne 0) { throw 'The tests failed, so nothing was released.' }

$env:SALI_BUILD = $build
try { cargo build --release } finally { Remove-Item Env:SALI_BUILD }
if ($LASTEXITCODE -ne 0) { throw 'The build failed, so nothing was released.' }

New-Item -ItemType Directory -Force dist | Out-Null
$file = "dist\Sali-$version-build-$build.exe"
Copy-Item target\release\sali.exe $file
# Only a finished release uses up its number.
Set-Content build-number.txt $build -Encoding ascii
Write-Output "Released Sali $version (build $build): $file"
