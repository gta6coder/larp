# Recommended F6 configuration

These files reflect a stable F6 setup. Copy them into an existing `Larp\`
folder:

- `options.ini` -> `Larp\options.ini`
- `settings.ini` -> `Larp\data\7952987A\settings.ini` (merge the `[picture]`
  keys; the title fills missing keys with defaults)
- `launch.ps1` -> `Larp\bin\launch.ps1`
- `configure.cmd`, `series-x.cmd`, `series-s.cmd` -> `Larp\`

Run `configure.cmd` once to point at your game folder, then `series-x.cmd` or
`series-s.cmd`.

The launch script sets:

- `LARP_SUBRENDER_WORKERS=6` (recording workers)
- `LARP_PREWARM_PIPELINES=512`
- `LARP_STALL_S=2`

The settings select native 2560x1440, a 30 FPS cap, upscaler off, frame
generation off, Reflex boost, and TAA 1. The 4000 MB stream budget, borderless
display, maximum preload, and automatic controls are in `options.ini`.

Game files, saves, caches, logs, recordings, credentials, and proprietary
runtime dependencies are not included.
