# Record native Rewind states with fresh portable settings. Requires FFmpeg.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$binary = Join-Path $root 'target/release/fed.exe'
$images = Join-Path $root 'docs/images'
$frames = Join-Path $root ('.local/rewind-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $frames | Out-Null
$exe = Join-Path $frames 'FED_portable.exe'
Copy-Item -LiteralPath $binary -Destination $exe
foreach ($step in 1..6) {
    $png = Join-Path $frames "$step.png"
    $process = Start-Process -FilePath $exe -WorkingDirectory $frames -WindowStyle Hidden -PassThru -ArgumentList "--demo=$step --screenshot $step.png"
    if (-not $process.WaitForExit(30000) -or $process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $png)) {
        throw "Failed to capture Rewind step $step in $frames."
    }
}
$index = 0
foreach ($step in 3,3,3,2,1,1,2,3,3,4,5,6,6,5,4) {
    Copy-Item -LiteralPath (Join-Path $frames "$step.png") -Destination (Join-Path $frames "frame$index.png")
    $index++
}
$filter = 'scale=1200:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=bayer:bayer_scale=4'
& ffmpeg -loglevel error -y -framerate 2 -i (Join-Path $frames 'frame%d.png') -filter_complex $filter -loop 0 (Join-Path $images 'rewind.gif')
if ($LASTEXITCODE -ne 0) { throw 'Could not encode the Rewind GIF.' }
Write-Output "Original frame captures in $frames"
