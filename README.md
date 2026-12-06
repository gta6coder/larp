# Larp F6 — Custom Build Source

This is the F6 stable source snapshot (commit `91eaa85`) of **Larp**, a
GPL-3.0-or-later Xbox Series → Windows D3D12 compatibility layer. It is an
unofficial custom build, not an official upstream release.

Larp runs a supported Xbox Series title natively on Windows from files the
user supplies. **This repository contains no game files, code, or assets.**
You need your own copy of the game. It is not affiliated with or endorsed by
the game's developer or publisher.

## F6 improvements

- **Texture mip publication correctness** — streamed mip publication handles
  read and upload failures, retries, and inherited predecessor pairs without
  publishing incomplete levels.
- **Descriptor and CPU optimizations** — cached heap view spans, skipped
  byte-slot scans, reused bind scratch, and earlier free-slot draining reduce
  per-frame CPU overhead.
- **Exact byte-offset typed buffer views** — off-grid typed views read the
  exact bytes requested; aligned views keep the by-element path.
- **Texture copy synchronization** — later copy runs are ordered against
  earlier copy sources.
- **Texture staging reservation accounting** — a released texture upload
  returns its staging reservation immediately instead of waiting for the next
  drain.

## Building

Requirements:

- Windows 10/11 x64
- Rust 1.98.1 (see `rust-toolchain.toml`)
- Visual Studio 2022 C++ Build Tools
- Windows 10/11 SDK with `dxc.exe`

```powershell
cargo build --release -p larp
```

Copy `target\release\larp.exe` into your `Larp\bin\` folder. The proprietary
DLSS/FSR runtime DLLs and the Agility SDK runtime are not included.

## Recommended configuration

`config\` contains a sanitized F6 setup:

| File | Destination | Values |
|---|---|---|
| `options.ini` | `Larp\options.ini` | stream budget 4000 MB, borderless, max preload, automatic controls |
| `settings.ini` | `Larp\data\7952987A\settings.ini` | 2560x1440, 30 FPS, upscaler off/native, sharpening off, frame generation off, Reflex boost, TAA 1 |
| `launch.ps1` | `Larp\bin\launch.ps1` | sets `LARP_SUBRENDER_WORKERS=6`, `LARP_PREWARM_PIPELINES=512`, `LARP_STALL_S=2` |
| `configure.cmd`, `series-x.cmd`, `series-s.cmd` | `Larp\` | game-folder setup and launch wrappers |

See `config\README.md` for placement details. Game files, saves, caches, logs,
recordings, credentials, and proprietary runtime dependencies are not included.

## Source provenance

This snapshot was exported with `git archive` from F6 stable `91eaa85`.
Publication-only changes are documented in `PROVENANCE.md`; no Rust source
code was modified. Upstream copyright and GPL notices remain with their
authors.

## License and credits

Licensed under **GPL-3.0-or-later**; see `LICENSE`.

Upstream and related projects:

- **VIctory** by Marvisak and contributors (GPL-3.0-or-later)
- **Darner** by tyr0nsur and contributors (GPL-3.0-or-later)
- **XCL** by ivall and contributors (GPL-2.0-only, behavioral reference)

Third-party license and notice files are retained under `crates/larp-gpu/`
(D3D12 Memory Allocator, NVIDIA Image Scaling).
