# espN64 R36S Pokedex Client

This is the R36S handheld companion app for [espN64](../). It runs as an ArkOS
Ports entry, connects to the ESP32 over Wi-Fi, streams R36S controls to the N64,
uploads local Game Boy ROMs/saves, and mirrors in-game saves back to the handheld.

The current UI is SDL2-based and styled after the first-generation red Pokedex. The
main play screen focuses on the loaded game, save state, trainer name, player ID, and
party summary. Long game/save/trainer/party text scrolls horizontally inside the LCD
panels so it stays aligned instead of being cut off.

![R36S](doc/Console.jpg)

## Features

- Fullscreen SDL2 Pokedex UI for the R36S display.
- Gamepad-only ESP32 address entry.
- WebSocket input streaming to the ESP32/N64 controller emulator.
- Local file browser for `.gb`, `.gbc`, and `.srm` files.
- ROM upload via `POST /api/rom`.
- Save upload via `POST /api/save`.
- In-game save auto-sync from the ESP32 via `GET /api/save`.
- Save metadata parsing for supported Pokemon Gen I / Gen II saves:
  trainer name, player ID, party count, and party names when decodable.
- Synced saves are written beside the ROM under `/roms/gb/n64`.

## Controls

### Address Screen

| Control | Action |
| --- | --- |
| D-pad Left/Right | Select IP/port field |
| D-pad Up/Down | Change selected value |
| L1/R1 | Change selected value by 10 |
| A | Connect |
| SELECT + START | Quit |

### Play Screen

| Control | Action |
| --- | --- |
| R36S controls | Stream to the N64 game |
| SELECT + X | Browse ROMs |
| SELECT + Y | Browse saves |
| SELECT + START | Quit |

### Browser

| Control | Action |
| --- | --- |
| D-pad Up/Down | Move selection |
| A | Enter directory or upload selected file |
| B | Go to parent directory |
| SELECT | Return to play |

## Game And Save Directory

The app treats this directory as the canonical place for Transfer Pak Game Boy games:

```text
/roms/gb/n64
```

Recommended layout:

```text
/roms/gb/n64/Pokemon Yellow.gb
/roms/gb/n64/Pokemon Yellow.srm
/roms/gb/n64/backups/
```

When a save is detected during N64 play, the app writes:

```text
/roms/gb/n64/<game>.srm
/roms/gb/n64/backups/<game>-YYYYMMDD-HHMMSS.srm
```

`<game>` is chosen from the matching ROM filename when possible, so the R36S emulator
can load the synced save beside the game.

## Build For The R36S

The R36S target is ARM64 Linux with dynamic SDL2 linking. The Docker build below is the
known-good path used for this repo.

```bash
cd /path/to/espN64/r36s-input-demo
export PATH="$HOME/.rd/bin:$PATH"

timeout 600 docker run --rm --platform linux/arm64 \
  -v "$PWD":/work -w /work \
  -e CARGO_TARGET_DIR=/work/target-arkos \
  -e CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=cc \
  rust:1-bullseye \
  bash -c 'apt-get update -qq && apt-get install -y -qq libsdl2-dev libsdl2-image-dev pkg-config >/dev/null && cargo build --release --features sdl --bin pokedex'
```

Output:

```text
target-arkos/release/pokedex
```

Check the artifact:

```bash
file target-arkos/release/pokedex
ls -lh target-arkos/release/pokedex
```

Expected type: `ELF 64-bit ... ARM aarch64`.

## Build Locally For Development

On macOS/Linux with SDL2 development libraries available:

```bash
cargo build --release --features sdl --bin pokedex
cargo test --features sdl
```

The local binary is for the host machine, not the R36S.

## Install On ArkOS

Copy the binary and launcher to the R36S SD card:

```text
/roms/ports/r36s_input_demo/pokedex
/roms/ports/Pokedex.sh
```

Use the provided launcher:

```text
dist/Pokedex.sh
```

Make both executable:

```bash
chmod +x /roms/ports/r36s_input_demo/pokedex
chmod +x /roms/ports/Pokedex.sh
```

The launcher sets `POKEDEX_FULLSCREEN=1` and writes logs to:

```text
/tmp/pokedex.log
```

## Runtime Requirements

- ESP32 running espN64 and connected to the same Wi-Fi network as the R36S.
- ESP32 IP address or hostname available for manual entry.
- ArkOS with SDL2 runtime support.
- Game Boy ROMs and saves stored under `/roms/gb/n64` for the best sync behavior.

## Save Metadata

The UI parses supported Pokemon save files locally on the R36S. Metadata is advisory:
uploads and autosyncs still work if parsing fails.

Displayed when available:

- loaded game title
- save status
- trainer name
- player ID
- party count
- party names

Unsupported, invalid, or missing saves show a concise unavailable state instead of
stale data from a previous save.

## Troubleshooting

### Black Screen

The launcher lets SDL pick the video backend. If the screen stays black, edit
`Pokedex.sh` and try one of:

```bash
export SDL_VIDEODRIVER=kmsdrm
export SDL_VIDEODRIVER=fbcon
```

### Controls Or Combos Do Not Work

Check the log:

```text
/tmp/pokedex.log
```

The SDL input layer prefers controller events and only accepts raw SELECT/START events
when needed, which avoids X/Y duplicate recognition while preserving `SELECT + X`,
`SELECT + Y`, and `SELECT + START`.

### Save Does Not Appear In The R36S Emulator

Confirm the ROM and save are next to each other:

```text
/roms/gb/n64/<game>.gb
/roms/gb/n64/<game>.srm
```

If ArkOS/RetroArch is configured to use a central save directory, either enable saves in
the content directory or point the save directory at `/roms/gb/n64`.

## Related Docs

- [R36S client](../docs/remote-control/r36s-client.md)
- [Wi-Fi provisioning](../docs/remote-control/wifi-provisioning.md)
- [Input protocol](../docs/remote-control/input-protocol.md)
