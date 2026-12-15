# Packs the release build: the .asi, the documented settings file, licences and docs, a zip of them, SHA-256 sums
# and a build report.
param(
    [Parameter(Mandatory)] [string] $Target,
    [Parameter(Mandatory)] [string] $Reports,
    [Parameter(Mandatory)] [string] $OutDir
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dll = "target/$Target/release/tropicalia_fm.dll"
if (!(Test-Path -LiteralPath $dll -PathType Leaf)) { throw "not built: $dll" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
# tropicalia-fm-<version>.zip: a "mods" folder ready to copy into the game's, the install / verify guide, licences
$name = "tropicalia-fm-$version"
$stage = Join-Path $OutDir $name
$mods = Join-Path $stage 'mods'
New-Item -ItemType Directory -Force -Path $mods | Out-Null
Copy-Item -LiteralPath $dll -Destination (Join-Path $OutDir 'tropicalia-fm.asi')
Copy-Item -LiteralPath $dll -Destination (Join-Path $mods 'tropicalia-fm.asi')
Copy-Item -LiteralPath 'examples/tropicalia-fm.toml' -Destination $mods
(Get-Content -Raw -Encoding utf8 'packaging/LEIA-ME.txt').Replace('{VERSION}', $version) |
    Set-Content -Path (Join-Path $stage 'LEIA-ME.txt') -Encoding utf8
foreach ($f in @('README.md', 'README.pt-BR.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md')) {
    if (Test-Path -LiteralPath $f) { Copy-Item -LiteralPath $f -Destination $stage }
}
# the files inside, for a check after extracting (the release page's SHA256SUMS.txt is the one to trust)
$root = (Resolve-Path -LiteralPath $stage).Path
$inner = Get-ChildItem -LiteralPath $root -File -Recurse | Sort-Object FullName | ForEach-Object {
    $rel = $_.FullName.Substring($root.Length + 1).Replace([char]'/', [char]'\')
    '{0}  {1}' -f (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant(), $rel
}
$inner | Set-Content -Path (Join-Path $root 'CHECKSUMS.txt') -Encoding ascii
$zip = Join-Path $OutDir "$name.zip"
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
Remove-Item -Recurse -Force -LiteralPath $stage

Push-Location $OutDir
try {
    $sums = Get-ChildItem -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' -and $_.Name -ne 'BUILD-REPORT.md' } |
        Sort-Object Name | ForEach-Object { '{0}  {1}' -f (Get-FileHash -Algorithm SHA256 -LiteralPath $_.Name).Hash.ToLowerInvariant(), $_.Name }
    $sums | Set-Content -Path 'SHA256SUMS.txt' -Encoding ascii
} finally { Pop-Location }

function Summary([string] $file) {
    $p = Join-Path $Reports $file
    if (!(Test-Path $p)) { return '(not run)' }
    $lines = Get-Content $p | Where-Object { $_ -match '^test result:|^exit code:' }
    return ($lines -join '; ')
}
$ignored = @()
$ip = Join-Path $Reports 'plugin-ignored-tests.txt'
if (Test-Path $ip) { $ignored = Get-Content $ip }
$report = @(
    "# Build report: Tropicália FM $version"
    ''
    '**Experimental build. Automated tests only; nothing here was validated in the game.**'
    ''
    "- Commit: ``$env:GITHUB_SHA``"
    "- Ref: ``$env:GITHUB_REF``"
    "- Workflow run: $env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY/actions/runs/$env:GITHUB_RUN_ID"
    "- Runner: $env:ImageOS $env:ImageVersion"
    "- Compiler: $((rustc -V) -join ' ')"
    "- Target: $Target"
    ''
    '## Tests'
    ''
    "- Core (platform-independent): $(Summary 'core-tests.txt')"
    "- Plugin, full suite in one process: $(Summary 'plugin-tests.txt')"
    ''
    "Environment-dependent tests (need Spotify, the game or an audio device; ``#[ignore]``, not run in CI): $($ignored.Count)"
    ''
    ($ignored | ForEach-Object { "- ``$($_ -replace ': test$','')``" })
    ''
    '## SHA-256'
    ''
    '```'
    (Get-Content (Join-Path $OutDir 'SHA256SUMS.txt'))
    '```'
)
$report | Set-Content -Path (Join-Path $OutDir 'BUILD-REPORT.md') -Encoding utf8
Get-Content (Join-Path $OutDir 'BUILD-REPORT.md') | Out-Host
