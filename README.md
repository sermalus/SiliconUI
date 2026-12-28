<p align="center">
  <img src="assets/banner.png" alt="SiliconUI" width="100%" />
</p>

<h1 align="center">SiliconUI</h1>

<p align="center">
  Нативный Rust UI-движок для Garry's Mod с реальным 3D Dual-Kawase размытием фона.<br/>
  Экраны пишутся в одном HTML/CSS-файле и работают внутри аддонов через <code>siliconui.Mount(...)</code>.
</p>

---

## Установка движка

### Windows (`x86-64`)

```powershell
irm https://raw.githubusercontent.com/sermalus/SiliconUI/main/installers/install.ps1 | iex
```

Ставит `gmcl_siliconui_win64.dll` в `garrysmod/lua/bin/`.

### Linux (native / Proton)

```sh
curl -fsSL https://raw.githubusercontent.com/sermalus/SiliconUI/main/installers/install.sh | sh
```

Сам определяет сборку и ставит `gmcl_siliconui_linux64.so` или `gmcl_siliconui_win64.dll` (DXVK).

## Для разработчиков аддонов

`SiliconUI` — только движок. HTML-экраны кладутся внутрь вашего аддона (`<addon>/silicon_ui/screens/<name>.html`) и подключаются из клиентского Lua:

```lua
siliconui.Mount("my_screen", file.Read("silicon_ui/screens/my_screen.html", "GAME"), {
    z = 10,
    interactive = true,
})
```

Спецификация CSS и директив `s-*` лежит в [`ai_kit/UI_SPEC.md`](ai_kit/UI_SPEC.md) и [`ai_kit/SKILL.md`](ai_kit/SKILL.md).

## Структура

- `crates/siliconui-core` — парсинг, layout и рендер-ядро
- `crates/siliconui-gmod` — нативный модуль для Garry's Mod (`win64` / `linux64`)
- `crates/siliconui-preview` — CLI превью и валидации экранов
- `ai_kit/` — спецификация `UI_SPEC.md`, `SKILL.md` и `silicon-preview.js`
- `installers/` — установщики для Windows и Linux

## Ссылки

- [Релизы](https://github.com/sermalus/SiliconUI/releases)
- [SiliconRP](https://github.com/sermalus/SiliconRP) — основная система на базе SiliconUI
