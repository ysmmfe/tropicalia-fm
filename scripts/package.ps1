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
$name = "tropicalia-fm-$version-windows-x64"
$stage = Join-Path $OutDir $name
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item -LiteralPath $dll -Destination (Join-Path $OutDir 'tropicalia-fm.asi')
Copy-Item -LiteralPath $dll -Destination (Join-Path $stage 'tropicalia-fm.asi')
Copy-Item -LiteralPath 'examples/tropicalia-fm.toml' -Destination $stage
foreach ($f in @('README.md', 'README.pt-BR.md', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md')) {
    if (Test-Path -LiteralPath $f) { Copy-Item -LiteralPath $f -Destination $stage }
}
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
