---
name: silicon-ui
description: Create Zero-Port Garry's Mod interfaces in a single HTML/CSS file that runs identically in /generative ui, siliconui-preview, and the native Rust SiliconUI GMod engine with real 3D Dual-Kawase backdrop blur.
---

# SiliconUI Authoring Workflow

When creating or editing a Garry's Mod interface for SiliconUI:

1. Read `d:\Projects\SiliconUI\ai_kit\UI_SPEC.md` and follow only supported CSS properties and `s-*` directives.
2. Put all styling in a single `<style>` block using Flexbox/Grid, CSS custom properties (`:root`), local font names (e.g. `Manrope`, `Geist Mono`), and inline `<svg>` icons with `currentColor`.
3. Never use external CDN links (`http://`, `https://`, Google Fonts, Tailwind CDN).
4. Express interactivity exclusively with `s-text`, `s-if`, `s-for`, `s-class`, `s-style`, `s-value`, and `s-on:click` (`set(k, v)` / `emit(event, payload)`).
5. Wrap preview-only initial state and `silicon-preview.js` inside `<script data-preview>` so GMod ignores it cleanly.
6. Verify with:
   `siliconui-preview render <file.html> --state <state.json> --out <out.png> --validate`
   Fix every `error` and check the rendered PNG visually before mounting in GMod.
7. **Deployment boundary:** `SiliconUI` (`gmcl_siliconui_win64.dll` / `gmcl_siliconui_linux64.so`) is strictly the engine that renders screens. Always place each screen HTML file inside the target GMod addon (`<addon>/silicon_ui/screens/<name>.html`) and mount it from that addon's client Lua (`siliconui.Mount(id, file.Read("silicon_ui/screens/<name>.html", "GAME"), ...)`). Never bundle RP/gamemode screens inside the `SiliconUI` engine installer.
