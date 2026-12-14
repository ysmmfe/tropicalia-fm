# Runs every automated test that does not need the game, Spotify or an audio device, and writes the output to
# $OutDir for the build report. Tests that need those are #[ignore]d in the source and listed in the report.
param(
    [Parameter(Mandatory)] [string] $Target,
    [Parameter(Mandatory)] [string] $OutDir
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$failed = @()

function Invoke-Logged([string] $Name, [string[]] $CargoArgs) {
    Write-Host "::group::$Name"
    $log = Join-Path $OutDir "$Name.txt"
    & cargo @CargoArgs 2>&1 | Tee-Object -FilePath $log | Out-Host
    $code = $LASTEXITCODE
    Write-Host '::endgroup::'
    "exit code: $code" | Add-Content -Path $log
    if ($code -ne 0) { Write-Host "::error::$Name failed (exit $code)"; $script:failed += $Name }
}

Invoke-Logged 'core-tests' @('test', '-p', 'tropicalia-fm-core', '--locked', '--target', $Target)
# the whole plugin suite in one process
Invoke-Logged 'plugin-tests' @('test', '-p', 'tropicalia-fm', '--lib', '--locked', '--target', $Target)
# environment-dependent tests (need Spotify, the game or a device): listed, not run
& cargo test -p tropicalia-fm --lib --locked --target $Target -- --list --ignored 2>$null |
    Where-Object { $_ -match ': test$' } | Set-Content -Path (Join-Path $OutDir 'plugin-ignored-tests.txt')

if ($failed.Count -gt 0) { throw ('Failed: ' + ($failed -join ', ')) }
