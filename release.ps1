# Makes a release: tests, builds with the next build number, and puts the app and its setup in `dist`.
# The version itself (such as 0.2.0) is in Cargo.toml.
# With -Publish it also pushes the code and puts the setup on GitHub, where Sali finds it as an
# update. Commit everything and raise `version` in Cargo.toml first, and write what is new in
# release-notes.md.
param([switch]$Publish)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$build = [int](Get-Content build-number.txt) + 1

if ($Publish) {
    if (git status --porcelain) { throw 'Commit everything first.' }
    git ls-remote --exit-code --tags origin "refs/tags/v$version" | Out-Null
    if ($LASTEXITCODE -eq 0) { throw "Version $version is already published. Raise it in Cargo.toml." }
}

$iscc = @("$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles) |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing. Install it with: winget install JRSoftware.InnoSetup' }

cargo test
if ($LASTEXITCODE -ne 0) { throw 'The tests failed, so nothing was released.' }

$env:SALI_BUILD = $build
try { cargo build --release } finally { Remove-Item Env:SALI_BUILD }
if ($LASTEXITCODE -ne 0) { throw 'The build failed, so nothing was released.' }

New-Item -ItemType Directory -Force dist | Out-Null
$file = "dist\Sali-$version-build-$build.exe"
Copy-Item target\release\sali.exe $file
& $iscc /Q "/DAppVersion=$version" "/DAppBuild=$build" installer\sali.iss
if ($LASTEXITCODE -ne 0) { throw 'The setup could not be made, so nothing was released.' }
$setup = "dist\Sali-Setup-v$version-build-$build.exe"
# Only a finished release uses up its number.
Set-Content build-number.txt $build -Encoding ascii
Write-Output "Released Sali $version (build $build): $setup and $file"

if ($Publish) {
    git commit --quiet -m "Release Sali $version (build $build)" -- build-number.txt
    git push --quiet -u origin HEAD
    if ($LASTEXITCODE -ne 0) { throw 'The code could not be pushed.' }
    gh release create "v$version" $setup --target (git rev-parse HEAD) --title "Sali $version" --notes-file release-notes.md
    if ($LASTEXITCODE -ne 0) { throw 'The release could not be put on GitHub.' }
}
