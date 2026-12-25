# SiliconUI — Authoring Specification (Zero-Port HTML/CSS for GMod)

Every screen is a single `.html` file that renders identically in:
1. `/generative ui` (via `silicon-preview.js` inside `<script data-preview>`)
2. `siliconui-preview.exe` (`render --validate` / `watch`)
3. Garry's Mod (`gmcl_siliconui_win64.dll` / `gmcl_siliconui_linux64.so`)

## Supported CSS Properties
- **Layout:** `display` (`flex`, `inline-flex`, `grid`, `block`, `inline-block`, `none`), `position` (`relative`, `absolute`, `fixed`), `top`, `right`, `bottom`, `left`, `inset`, `width`, `height`, `min/max-width`, `min/max-height`, `aspect-ratio`, `flex`, `flex-direction`, `flex-wrap`, `flex-grow`, `flex-shrink`, `flex-basis`, `align-items`, `align-self`, `justify-content`, `grid-template-columns` (`repeat(N, 1fr)` or tracks), `grid-template-rows`, `gap`, `row-gap`, `column-gap`, `padding*`, `margin*`, `overflow*`, `z-index`, `box-sizing`.
- **Visual:** `background`, `background-color`, `background-image` (`linear-gradient`, `radial-gradient`, `url(asset://...)`), `border*`, `border-radius` (per-corner supported), `box-shadow` (outer), `opacity`, `backdrop-filter: blur(px) saturate(%) brightness(%)`, `--frosted-noise` (`0..0.25`), `transform` (`translate`, `translateX`, `translateY`, `scale`, `rotate`), `pointer-events`, `cursor`, `visibility`.
- **Colors:** `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()`, `oklch()`, `color-mix()` (lowered cleanly via `lightningcss`).
- **CSS Variables & Calc:** `:root { --var: ... }`, `var(--var, fallback)`, additive `calc()`.
- **Typography:** `color`, `font-family`, `font-size`, `font-weight` (100–900), `line-height`, `letter-spacing`, `text-align`, `white-space`, `text-overflow: ellipsis`, `text-transform: uppercase`.
- **Pseudo-classes:** `:hover`, `:active`, `:focus`, `:disabled`, `:first-child`, `:last-child`, `:not(...)`.
- **Icons:** inline `<svg>` with `currentColor` (rendered natively via `resvg`).
- **Fonts:** NEVER use external `https://fonts.googleapis.com` URLs. Load local `.ttf`/`.otf`/`.woff2` via `siliconui.LoadFont(name, rawBytes)` in Lua or `--font` in `siliconui-preview`.

## Reactive Directives (`s-*`)
- `s-text="expr"` — set element text.
- `s-if="expr"` — conditionally render element.
- `s-for="item, idx in list"` — repeat element for each array item.
- `s-class="cls1: cond1, cls2: cond2"` — toggle CSS classes.
- `s-style="width: hp + '%'; opacity: active ? 1 : 0.4"` — dynamic inline styles.
- `s-value="field"` — bind `<input>` / `<textarea>` value.
- `s-on:click="set('tab', 1); emit('action', item.id)"` — update local UI state or send JSON event to GMod Lua.

## Performance Rules
- Prefer `backdrop-filter: blur(18px) saturate(125%)` only on top-level floating cards/windows (1–6 regions per frame).
- Keep static HUD panels free of `infinite` animations so SiliconUI sleeps at **0.0 ms CPU** when nothing changes.
- Always run `siliconui-preview render <screen.html> --validate` before shipping to GMod.
