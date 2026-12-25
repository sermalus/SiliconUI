#!/usr/bin/env sh
set -eu

BASE_URL="${SILICONUI_BASE_URL:-https://github.com/sermalus/SiliconUI/releases/latest/download}"

find_steam_roots() {
  for p in "$HOME/.local/share/Steam" "$HOME/.steam/steam" "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"; do
    [ -d "$p" ] && echo "$p"
  done
}

GMOD_DIR=""
for root in $(find_steam_roots); do
  if [ -d "$root/steamapps/common/GarrysMod/garrysmod" ]; then
    GMOD_DIR="$root/steamapps/common/GarrysMod"
    break
  fi
  vdf="$root/steamapps/libraryfolders.vdf"
  if [ -f "$vdf" ]; then
    for lib in $(grep -oE '"path"[[:space:]]+"[^"]+"' "$vdf" | sed -E 's/.*"([^"]+)"/\1/'); do
      if [ -d "$lib/steamapps/common/GarrysMod/garrysmod" ]; then
        GMOD_DIR="$lib/steamapps/common/GarrysMod"
        break
      fi
    done
  fi
  [ -n "$GMOD_DIR" ] && break
done

if [ -z "$GMOD_DIR" ]; then
  echo "[SiliconUI] Garry's Mod not found." >&2
  exit 1
fi

DEST_DIR="$GMOD_DIR/garrysmod/lua/bin"
mkdir -p "$DEST_DIR"

if [ -f "$GMOD_DIR/gmod_win64.exe" ]; then
  echo "[SiliconUI] Detected Proton/Windows GMod build at $GMOD_DIR"
  curl -fsSL "$BASE_URL/gmcl_siliconui_win64.dll" -o "$DEST_DIR/gmcl_siliconui_win64.dll"
  echo "[SiliconUI] Installed gmcl_siliconui_win64.dll (DXVK mode)."
else
  echo "[SiliconUI] Detected Native Linux GMod build at $GMOD_DIR"
  curl -fsSL "$BASE_URL/gmcl_siliconui_linux64.so" -o "$DEST_DIR/gmcl_siliconui_linux64.so"
  echo "[SiliconUI] Installed gmcl_siliconui_linux64.so."
fi
