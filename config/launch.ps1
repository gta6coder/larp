param(
    [ValidateSet("series-s", "series-x")]
    [string]$Console = "series-s"
)

$root = Split-Path $PSScriptRoot -Parent

if (!(Test-Path "$root\game-dir.txt")) {
    throw "Run configure.cmd first."
}

$game = (Get-Content "$root\game-dir.txt" -Raw).Trim()
$exe = Join-Path $game "game_scarlett_master.exe"

if (!(Test-Path $exe)) {
    throw "Game executable not found."
}

if (!(Test-Path "$root\bin\larp.exe")) {
    throw "larp.exe is missing."
}

$env:LARP_GAME_DIR = $game
$env:LARP_CACHE_DIR = "$root\cache"
$env:LARP_DATA_DIR = "$root\data"
$env:LARP_DLSS_PATH = "$root\bin\dlss"
$env:LARP_FSR_PATH = "$root\bin\fsr"
$env:LARP_SDL_PATH = "$root\bin"
$env:LARP_SHADER_REPLACE = "$root\bin\shader-replace"

$env:LARP_SUBRENDER_WORKERS = "6"
$env:LARP_PREWARM_PIPELINES = "512"
$env:LARP_STALL_S = "2"

$options = Get-Content "$root\options.ini" -Raw |
    ConvertFrom-StringData

$env:LARP_DISPLAY_MODE = $options.display_mode
$env:LARP_PRELOAD_THREADS = $options.preload_threads
$env:LARP_CONTROLS = $options.controls

$runArgs = @(
    "run",
    $exe,
    "--execute",
    "--console",
    $Console
)

if ($options.stream_budget -match '^\d+$') {
    $runArgs += @("--stream-budget", $options.stream_budget)
}
elseif ($Console -eq "series-x") {
    $runArgs += @("--stream-budget", "3000")
}

Set-Location "$root\bin"

& "$root\bin\larp.exe" @runArgs 2>&1 |
    ForEach-Object { $_.ToString() } |
    Tee-Object -FilePath "$root\play.log"

exit $LASTEXITCODE
