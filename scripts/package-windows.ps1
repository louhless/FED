param(
    [string]$NsisPath,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    if (-not $SkipBuild) {
        cargo build --workspace --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    }
    $binary = Join-Path $repoRoot 'target\release\fed.exe'
    if (-not (Test-Path -LiteralPath $binary)) { throw "Missing release executable: $binary" }
    if ((Get-Item -LiteralPath $binary).VersionInfo.ProductVersion -ne 'Alpha 1a') {
        throw 'The executable is not Alpha 1a. Rebuild before packaging.'
    }
    if (-not $NsisPath) {
        $command = Get-Command makensis.exe -ErrorAction SilentlyContinue
        if ($command) { $NsisPath = $command.Source }
        else {
            $NsisPath = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'
        }
    }
    if (-not (Test-Path -LiteralPath $NsisPath)) {
        throw 'Install NSIS 3, or pass -NsisPath with the path to makensis.exe.'
    }
    $dist = Join-Path $repoRoot 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $installer = Join-Path $dist 'FED_alpha_1a.exe'
    $portable = Join-Path $dist 'FED_alpha_1a_portable.exe'
    Copy-Item -LiteralPath $binary -Destination $portable -Force
    Copy-Item -LiteralPath (Join-Path $repoRoot 'LICENSE') -Destination (Join-Path $dist 'LICENSE.txt') -Force
    & $NsisPath /V3 /WX /INPUTCHARSET UTF8 "/DREPO_ROOT=$repoRoot" "/DOUTPUT_FILE=$installer" (Join-Path $repoRoot 'packaging\windows\fed.nsi')
    if ($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed.' }
    $hashes = @($installer, $portable) | ForEach-Object {
        $hash = Get-FileHash -LiteralPath $_ -Algorithm SHA256
        '{0}  {1}' -f $hash.Hash.ToLowerInvariant(), (Split-Path -Leaf $_)
    }
    $hashes | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii
    Get-Item -LiteralPath $installer, $portable | Select-Object Name, Length
}
finally { Pop-Location }
