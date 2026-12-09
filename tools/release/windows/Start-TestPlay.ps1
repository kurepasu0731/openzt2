# Run from the unpacked Windows portable package. Only local files are written.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'openzt2.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw 'openzt2.exe must be beside this script.'
}
$oldArchive = $env:OPENZT2_Z2F_PATH
$oldReport = $env:OPENZT2_TEST_REPORT_DIR
$gameDir = $oldArchive
if (-not $gameDir -and (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'entities.z2f'))) {
    $gameDir = $PSScriptRoot
}
if (-not $gameDir) {
    $gameDir = (Read-Host 'Zoo Tycoon 2 installation folder (contains .z2f files)').Trim().Trim('"')
}
if (-not $gameDir -or -not (Test-Path -LiteralPath $gameDir -PathType Container)) {
    throw 'Game folder not found.'
}
$root = Join-Path $PSScriptRoot 'TestReports'
$id = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + ([guid]::NewGuid().ToString('N').Substring(0, 8))
$session = Join-Path $root $id
$null = New-Item -ItemType Directory -Path $session -Force
$zip = Join-Path $root ("OpenZT2-report-" + $id + ".zip")
$exitCode = 'not started'
try {
    $env:OPENZT2_Z2F_PATH = (Resolve-Path -LiteralPath $gameDir).Path
    $env:OPENZT2_TEST_REPORT_DIR = $session
    $commitFile = Join-Path $PSScriptRoot 'BUILD_COMMIT.txt'
    $commit = if (Test-Path -LiteralPath $commitFile) { (Get-Content -LiteralPath $commitFile -Raw).Trim() } else { 'unknown' }
    $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    @("schema=1", "build_commit=$commit", "exe_sha256=$hash", "start_utc=$([DateTime]::UtcNow.ToString('o'))") |
        Set-Content -LiteralPath (Join-Path $session 'session.txt') -Encoding UTF8
    Write-Host 'TEST PLAY: Ctrl+Shift+1 render, 2 texture/UI, 3 camera, 4 first-person'
    Write-Host '           5 audio, 6 simulation, 7 performance, 8 pass, F8 other'
    Write-Host 'Play normally, mark issues, then close the game to create one ZIP.'
    $process = Start-Process -FilePath $exe -WorkingDirectory $PSScriptRoot -PassThru -Wait `
        -RedirectStandardOutput (Join-Path $session 'stdout.log') `
        -RedirectStandardError (Join-Path $session 'stderr.log')
    $exitCode = $process.ExitCode
} finally {
    $env:OPENZT2_Z2F_PATH = $oldArchive
    $env:OPENZT2_TEST_REPORT_DIR = $oldReport
    @("exit_code=$exitCode", "end_utc=$([DateTime]::UtcNow.ToString('o'))") |
        Add-Content -LiteralPath (Join-Path $session 'session.txt') -Encoding UTF8
    Compress-Archive -LiteralPath $session -DestinationPath $zip -CompressionLevel Optimal
    Write-Host "Report ZIP: $zip"
    Write-Host 'Review the ZIP before sharing. It may contain game logs and in-game names.'
}
