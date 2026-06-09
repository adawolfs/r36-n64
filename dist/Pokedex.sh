#!/bin/bash
# ArkOS Ports launcher for the espN64 SDL2 Pokédex.
# Place this at /roms/ports/Pokedex.sh and, under /roms/ports/r36s_input_demo/:
#   - pokedex                (the binary)
#   - red.png blue.png yellow.png   (cartridge art)
#   - assets/pokemon/<dex>.png      (Pokemon front sprites, shipped beside the binary)

DIR="/roms/ports/r36s_input_demo"
cd "$DIR" || exit 1

# Fullscreen on the device panel.
export POKEDEX_FULLSCREEN=1

# Let SDL pick the console video backend. If the screen stays black, try forcing one:
#   export SDL_VIDEODRIVER=kmsdrm     # most ArkOS RK3326 builds
#   export SDL_VIDEODRIVER=fbcon      # fallback

# Logs (resolution + controller button indices) go here:
./pokedex > /tmp/pokedex.log 2>&1
