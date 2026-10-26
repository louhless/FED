$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repoRoot = Split-Path -Parent $PSScriptRoot
$registry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FED'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'FED\FED.lnk'
if ((Test-Path -LiteralPath $registry) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'FED is already installed for this account. Use a clean account to test packaging.'
}
$installer = Join-Path $repoRoot 'dist\FED_alpha_1a.exe'
$testParent = Join-Path $repoRoot '.local\package-tests'
New-Item -ItemType Directory -Path $testParent -Force | Out-Null
$installDir = Join-Path $testParent ([Guid]::NewGuid().ToString('N'))
# /D must be the last argument and must not be quoted (NSIS command-line syntax).
$process = Start-Process -FilePath $installer -ArgumentList "/S /D=$installDir" -PassThru -Wait -WindowStyle Hidden
if ($process.ExitCode -ne 0) { throw "Installer exited with $($process.ExitCode)" }
$installed = Join-Path $installDir 'FED.exe'
$expected = (Get-FileHash -LiteralPath (Join-Path $repoRoot 'target\release\fed.exe')).Hash
if ((Get-FileHash -LiteralPath $installed).Hash -ne $expected) { throw 'Installed binary differs from release build.' }
$entry = Get-ItemProperty -LiteralPath $registry
if ($entry.DisplayVersion -ne 'Alpha 1a' -or $entry.InstallLocation -ne $installDir) {
    throw 'Windows Apps registration is incorrect.'
}
if ($entry.DisplayName -ne 'FED — Fast Editor :D' -or
    $entry.UninstallString -ne ('"{0}\Uninstall FED.exe"' -f $installDir)) {
    throw 'Windows Apps name or uninstaller command is incorrect.'
}
if (-not (Test-Path -LiteralPath $shortcut)) { throw 'Start menu shortcut is missing.' }
# Verify uninstall preserves unrelated files inside the selected directory.
$sentinel = Join-Path $installDir 'user-file.txt'
Set-Content -LiteralPath $sentinel -Value 'Keep this file'
$uninstaller = Join-Path $installDir 'Uninstall FED.exe'
$process = Start-Process -FilePath $uninstaller -ArgumentList '/S' -PassThru -Wait -WindowStyle Hidden
if ($process.ExitCode -ne 0) { throw "Uninstaller exited with $($process.ExitCode)" }
if ((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $registry) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'Uninstall left an executable, Apps entry, or Start menu shortcut.'
}
if ((Get-Content -LiteralPath $sentinel) -ne 'Keep this file') { throw 'Uninstall removed user data.' }
Remove-Item -LiteralPath $sentinel
# Non-recursive removal fails safely if unexpected files remain.
Remove-Item -LiteralPath $installDir
Write-Output 'Installer, Windows Apps registration, Start menu shortcut, and uninstall checks passed.'
