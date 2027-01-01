# Has GitHub build Sali. Use it through release.cmd:
#
#   release 0.5.0   raises the version, pushes it, and GitHub tests, builds and publishes it
#   release test    GitHub only tests and builds what is pushed. Nothing is published
#
# Before publishing, commit your work and write what is new in release-notes.md.
param([string]$Version)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Assert-Ok([string]$Problem) { if ($LASTEXITCODE -ne 0) { throw $Problem } }

# Shows the newest run of the Action for a branch or tag until it ends.
function Watch-Build([string]$Ref, [string]$After) {
    Write-Host 'Waiting for GitHub to start...'
    $run = $null
    for ($i = 0; $i -lt 30 -and -not $run; $i++) {
        Start-Sleep 3
        $newest = gh run list --workflow release.yml --branch $Ref --limit 1 --json databaseId --jq '.[0].databaseId'
        if ($newest -and $newest -ne $After) { $run = $newest }
    }
    if (-not $run) { throw 'GitHub did not start the build. Look at the Actions page.' }
    gh run watch $run --exit-status --interval 15
    Assert-Ok "The build failed. To see why: gh run view $run --log-failed"
    $script:run = $run
}

try {
    $branch = git branch --show-current
    if ($Version -eq 'test') {
        $before = gh run list --workflow release.yml --branch $branch --limit 1 --json databaseId --jq '.[0].databaseId'
        gh workflow run release.yml --ref $branch
        Assert-Ok 'GitHub could not start the build.'
        Watch-Build $branch $before
        Write-Host "The build works. To get the setup: gh run download $script:run"
        exit 0
    }

    if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'Give a version such as 0.5.0, or the word test.' }
    if (git status --porcelain) { throw 'Commit your work first.' }
    $cargo = [IO.File]::ReadAllText("$PSScriptRoot\Cargo.toml")
    $now = [regex]::Match($cargo, '(?m)^version = "(.+?)"').Groups[1].Value
    if ([version]$Version -le [version]$now) { throw "The version must be higher than $now." }
    git fetch --quiet --tags origin
    Assert-Ok 'GitHub can not be reached.'
    if (git tag --list "v$Version") { throw "Version $Version exists already." }
    if ([int](git rev-list --count "HEAD..origin/$branch")) { throw 'GitHub has newer work. Pull it first.' }

    # Only the first match is Sali's own version.
    $cargo = ([regex]'(?m)^version = ".+?"').Replace($cargo, "version = `"$Version`"", 1)
    [IO.File]::WriteAllText("$PSScriptRoot\Cargo.toml", $cargo)
    $build = [int](Get-Content build-number.txt) + 1
    Set-Content build-number.txt $build -Encoding ascii
    cargo update --quiet --package project_sali
    Assert-Ok 'Cargo.lock could not be updated.'
    git commit --quiet -m "Release Sali $Version (build $build)" -- Cargo.toml Cargo.lock build-number.txt
    Assert-Ok 'The new version could not be committed.'
    git tag "v$Version"
    git push --quiet --atomic origin HEAD "v$Version"
    Assert-Ok "Nothing was pushed. Try again with: git push --atomic origin HEAD v$Version"

    Watch-Build "v$Version" ''
    Write-Host "Sali $Version is published:"
    gh release view "v$Version" --json url --jq .url
} catch {
    Write-Host $_.Exception.Message -ForegroundColor Red
    exit 1
}
