#!/usr/bin/env sh
set -eu

BASE_URL="${SILICONUI_BASE_URL:-https://github.com/sermalus/SiliconUI/releases/latest/download}"

find_steam_roots() {
  for p in \
    "$HOME/.local/share/Steam" \
    "$HOME/.steam/steam" \
    "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam" \
    "$HOME/storage" \
    "$HOME/storage/Steam" \
    "$HOME/storage/SteamLibrary" \
    "$HOME/storage/Games/Steam" \
    "/mnt" \
    "/run/media/${USER:-}"
  do
    [ -d "$p" ] && printf '%s\n' "$p"
  done
}

GMOD_DIR="${SILICONUI_GMOD_DIR:-${1:-}}"

if [ -n "$GMOD_DIR" ] && [ ! -d "$GMOD_DIR/garrysmod" ]; then
  if [ -d "$GMOD_DIR/common/GarrysMod/garrysmod" ]; then
    GMOD_DIR="$GMOD_DIR/common/GarrysMod"
  elif [ -d "$GMOD_DIR/steamapps/common/GarrysMod/garrysmod" ]; then
    GMOD_DIR="$GMOD_DIR/steamapps/common/GarrysMod"
  else
    GMOD_DIR=""
  fi
fi

if [ -z "$GMOD_DIR" ]; then
  OLD_IFS="$IFS"
  IFS='
'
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
  IFS="$OLD_IFS"
fi

if [ -z "$GMOD_DIR" ] && [ -d "$HOME/storage" ]; then
  found="$(find "$HOME/storage" -maxdepth 5 -type d -name "GarrysMod" 2>/dev/null | head -n 1 || true)"
  if [ -n "$found" ] && [ -d "$found/garrysmod" ]; then
    GMOD_DIR="$found"
  fi
fi

if [ -z "$GMOD_DIR" ]; then
  echo "[SiliconUI] Папка Garry's Mod не найдена." >&2
  echo "Укажи путь вручную: curl -fsSL https://raw.githubusercontent.com/sermalus/SiliconUI/main/installers/install.sh | SILICONUI_GMOD_DIR=/путь/к/GarrysMod sh" >&2
  exit 1
fi

DEST_DIR="$GMOD_DIR/garrysmod/lua/bin"
mkdir -p "$DEST_DIR"

echo "[SiliconUI] Папка Garry's Mod: $GMOD_DIR"

if [ -f "$GMOD_DIR/gmod_win64.exe" ]; then
  echo "[SiliconUI] Скачиваю модуль (Proton/Windows)..."
  curl -fsSL "$BASE_URL/gmcl_siliconui_win64.dll" -o "$DEST_DIR/gmcl_siliconui_win64.dll"
else
  echo "[SiliconUI] Скачиваю модуль (Native Linux)..."
  curl -fsSL "$BASE_URL/gmcl_siliconui_linux64.so" -o "$DEST_DIR/gmcl_siliconui_linux64.so"
fi

echo ""
echo "[SiliconUI] Готово! Всё скачалось и установилось."
echo "Можете закрыть терминал. Если Garry's Mod открыт — перезапустите игру."
