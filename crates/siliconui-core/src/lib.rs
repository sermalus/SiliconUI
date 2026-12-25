pub mod anim;
pub mod css;
pub mod dom;
pub mod input;
pub mod layout;
pub mod paint;
pub mod reactive;
pub mod text;
pub mod validator;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

use css::{apply_declaration, resolve_style, ComputedStyle, DisplayMode, InteractionState, StylesheetSet};
use dom::{NodeId, NodeKind, ParsedDocument};
use layout::{compute_layout, LayoutResult};
use reactive::{eval_bool, eval_class_map, eval_expr, eval_string, eval_style_map, parse_actions, ActionCall, Scope};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Instant;
use text::TextEngine;
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use validator::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropBlurRegion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: [f32; 4], // tl, tr, br, bl
    pub blur_px: f32,
    pub saturate: f32,
    pub brightness: f32,
    pub tint: [f32; 4], // srgb rgba 0..1
    pub noise_alpha: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiEvent {
    pub layer: String,
    pub event: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EngineStats {
    pub layout_ms: f32,
    pub paint_ms: f32,
    pub blur_regions: usize,
    pub layer_count: usize,
    pub ram_kb: usize,
}

pub struct Layer {
    pub id: String,
    pub z: i32,
    pub interactive: bool,
    pub visible: bool,
    pub raw_html: String,
    pub doc: ParsedDocument,
    pub sheet: StylesheetSet,
    pub scope: Scope,
    pub styles: HashMap<NodeId, ComputedStyle>,
    pub text_overrides: HashMap<NodeId, String>,
    pub input_values: HashMap<NodeId, String>,
    pub scroll_offsets: HashMap<NodeId, f32>,
    pub interaction: HashMap<NodeId, InteractionState>,
    pub node_scopes: HashMap<NodeId, Scope>,
    pub hovered: Option<NodeId>,
    pub active: Option<NodeId>,
    pub focused: Option<NodeId>,
    pub layout: Option<LayoutResult>,
    pub dirty: bool,
}

pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub pixels_rgba: Vec<u8>,
    pub blur_regions: Vec<BackdropBlurRegion>,
    pub stats: EngineStats,
}

pub struct SiliconEngine {
    width: u32,
    height: u32,
    layers: Vec<Layer>,
    text_engine: TextEngine,
    assets: HashMap<String, Pixmap>,
    events: Vec<UiEvent>,
    last_stats: EngineStats,
    start_time: Instant,
    dirty: bool,
}

impl Default for SiliconEngine {
    fn default() -> Self {
        Self::new(1280, 720)
    }
}

impl SiliconEngine {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width: width.max(16),
            height: height.max(16),
            layers: Vec::new(),
            text_engine: TextEngine::new(),
            assets: HashMap::new(),
            events: Vec::new(),
            last_stats: EngineStats::default(),
            start_time: Instant::now(),
            dirty: true,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(16);
        let h = height.max(16);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            for l in &mut self.layers {
                l.dirty = true;
            }
            self.dirty = true;
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty || self.layers.iter().any(|l| l.dirty)
    }

    pub fn load_font(&mut self, family: &str, raw: &[u8]) -> Result<usize, String> {
        let n = self.text_engine.load_font_bytes(family, raw)?;
        for l in &mut self.layers {
            l.dirty = true;
        }
        self.dirty = true;
        Ok(n)
    }

    pub fn load_asset(&mut self, uri: &str, raw: &[u8]) -> Result<(), String> {
        let img = image::load_from_memory(raw)
            .map_err(|e| format!("image decode failed: {e}"))?
            .to_rgba8();
        let w = img.width();
        let h = img.height();
        let mut pm = Pixmap::new(w, h).ok_or("Pixmap alloc failed")?;
        let dst = pm.data_mut();
        for (i, px) in img.pixels().enumerate() {
            let a = px[3] as f32 / 255.0;
            dst[i * 4] = (px[0] as f32 * a + 0.5) as u8;
            dst[i * 4 + 1] = (px[1] as f32 * a + 0.5) as u8;
            dst[i * 4 + 2] = (px[2] as f32 * a + 0.5) as u8;
            dst[i * 4 + 3] = px[3];
        }
        self.assets.insert(uri.to_string(), pm);
        self.dirty = true;
        Ok(())
    }

    pub fn mount(&mut self, id: &str, html: &str, z: i32, interactive: bool) {
        let doc = ParsedDocument::parse(html);
        let sheet = StylesheetSet::parse_css_list(&doc.stylesheets);
        let existing_state = self
            .layers
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.scope.clone())
            .unwrap_or_else(|| Scope::from_json("{}"));
        let existing_vis = self
            .layers
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.visible)
            .unwrap_or(true);

        self.layers.retain(|l| l.id != id);
        let mut layer = Layer {
            id: id.to_string(),
            z,
            interactive,
            visible: existing_vis,
            raw_html: html.to_string(),
            doc,
            sheet,
            scope: existing_state,
            styles: HashMap::new(),
            text_overrides: HashMap::new(),
            input_values: HashMap::new(),
            scroll_offsets: HashMap::new(),
            interaction: HashMap::new(),
            node_scopes: HashMap::new(),
            hovered: None,
            active: None,
            focused: None,
            layout: None,
            dirty: true,
        };
        rebuild_reactive_dom(&mut layer, self.width as f32, self.height as f32);
        self.layers.push(layer);
        self.layers.sort_by_key(|l| l.z);
        self.dirty = true;
    }

    pub fn unmount(&mut self, id: &str) {
        let before = self.layers.len();
        self.layers.retain(|l| l.id != id);
        if self.layers.len() != before {
            self.dirty = true;
        }
    }

    pub fn set_state(&mut self, id: &str, json: &str) {
        let Ok(val) = serde_json::from_str::<Value>(json) else {
            return;
        };
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
            // Merge object keys into existing state so local UI keys (e.g. active tab) survive partial updates
            if let (Value::Object(cur), Value::Object(new)) = (&mut layer.scope.state, &val) {
                if cur == new {
                    return;
                }
                for (k, v) in new {
                    cur.insert(k.clone(), v.clone());
                }
            } else if layer.scope.state == val {
                return;
            } else {
                layer.scope.state = val;
            }
            rebuild_reactive_dom(layer, self.width as f32, self.height as f32);
            layer.dirty = true;
            self.dirty = true;
        }
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
            if layer.visible != visible {
                layer.visible = visible;
                self.dirty = true;
            }
        }
    }

    pub fn poll_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn stats(&self) -> EngineStats {
        self.last_stats.clone()
    }

    pub fn validate(&self, id: &str) -> Vec<Diagnostic> {
        let Some(layer) = self.layers.iter().find(|l| l.id == id) else {
            return Vec::new();
        };
        let mut diags = validator::validate_stylesheet(&layer.sheet);
        if let Some(ref lay) = layer.layout {
            for (&nid, rect) in &lay.rects {
                if let Some(st) = layer.styles.get(&nid) {
                    if st.position == css::PositionMode::Fixed && rect.w > 0.0 {
                        if rect.x + rect.w > self.width as f32 + 2.0 || rect.y + rect.h > self.height as f32 + 2.0 {
                            diags.push(Diagnostic {
                                severity: "warning",
                                code: "viewport-overflow",
                                message: format!(
                                    "Element <{}> extends outside viewport ({}x{} at {:.0},{:.0})",
                                    layer.doc.nodes[nid].tag().unwrap_or("?"),
                                    rect.w as i32,
                                    rect.h as i32,
                                    rect.x,
                                    rect.y
                                ),
                            });
                        }
                    }
                }
            }
        }
        diags
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        for layer in self.layers.iter_mut().rev() {
            if !layer.visible || !layer.interactive {
                continue;
            }
            let Some(ref lay) = layer.layout else {
                continue;
            };
            let hit = input::hit_test(x, y, &layer.doc, &layer.styles, lay, &layer.scroll_offsets);
            if hit != layer.hovered {
                if let Some(prev) = layer.hovered {
                    layer.interaction.entry(prev).or_default().hover = false;
                }
                if let Some(cur) = hit {
                    layer.interaction.entry(cur).or_default().hover = true;
                }
                layer.hovered = hit;
                resolve_all_styles(layer, self.width as f32, self.height as f32);
                layer.dirty = true;
                self.dirty = true;
            }
            break;
        }
    }

    pub fn on_mouse_down(&mut self, button: u8, x: f32, y: f32) {
        if button != 0 {
            return;
        }
        let mut emitted = Vec::new();
        let mut state_changed = false;
        let vw = self.width as f32;
        let vh = self.height as f32;

        for layer in self.layers.iter_mut().rev() {
            if !layer.visible || !layer.interactive {
                continue;
            }
            let Some(ref lay) = layer.layout else {
                continue;
            };
            let hit = input::hit_test(x, y, &layer.doc, &layer.styles, lay, &layer.scroll_offsets);
            // Update focus
            if layer.focused != hit {
                if let Some(prev) = layer.focused {
                    layer.interaction.entry(prev).or_default().focus = false;
                }
                if let Some(cur) = hit {
                    if matches!(layer.doc.nodes[cur].tag(), Some("input") | Some("textarea")) {
                        layer.interaction.entry(cur).or_default().focus = true;
                        layer.focused = Some(cur);
                    } else {
                        layer.focused = None;
                    }
                } else {
                    layer.focused = None;
                }
            }
            if let Some(cur) = hit {
                layer.interaction.entry(cur).or_default().active = true;
                layer.active = Some(cur);
                // Walk ancestors to find closest s-on:click handler
                let mut scan = Some(cur);
                while let Some(nid) = scan {
                    if let Some(spec) = layer.doc.nodes[nid].attr("s-on:click") {
                        let scope = layer.node_scopes.get(&nid).unwrap_or(&layer.scope).clone();
                        for call in parse_actions(spec, &scope) {
                            match call {
                                ActionCall::Set { key, value } => {
                                    if let Value::Object(ref mut m) = layer.scope.state {
                                        m.insert(key, value);
                                        state_changed = true;
                                    }
                                }
                                ActionCall::Emit { event, payload } => {
                                    emitted.push(UiEvent {
                                        layer: layer.id.clone(),
                                        event,
                                        payload,
                                    });
                                }
                            }
                        }
                        break;
                    }
                    scan = layer.doc.nodes[nid].parent;
                }
                if state_changed {
                    rebuild_reactive_dom(layer, vw, vh);
                } else {
                    resolve_all_styles(layer, vw, vh);
                }
                layer.dirty = true;
                self.dirty = true;
            }
            break;
        }
        self.events.extend(emitted);
    }

    pub fn on_mouse_up(&mut self, button: u8) {
        if button != 0 {
            return;
        }
        for layer in self.layers.iter_mut() {
            if let Some(prev) = layer.active.take() {
                layer.interaction.entry(prev).or_default().active = false;
                resolve_all_styles(layer, self.width as f32, self.height as f32);
                layer.dirty = true;
                self.dirty = true;
            }
        }
    }

    pub fn on_wheel(&mut self, delta: f32, x: f32, y: f32) {
        for layer in self.layers.iter_mut().rev() {
            if !layer.visible || !layer.interactive {
                continue;
            }
            let Some(ref lay) = layer.layout else {
                continue;
            };
            if let Some(hit) = input::hit_test(x, y, &layer.doc, &layer.styles, lay, &layer.scroll_offsets) {
                if let Some((scroll_id, max_scroll)) = input::find_scrollable_ancestor(hit, &layer.doc, &layer.styles, lay) {
                    let cur = layer.scroll_offsets.get(&scroll_id).copied().unwrap_or(0.0);
                    let next = (cur - delta * 42.0).clamp(0.0, max_scroll);
                    if (next - cur).abs() > 0.1 {
                        layer.scroll_offsets.insert(scroll_id, next);
                        layer.dirty = true;
                        self.dirty = true;
                    }
                }
            }
            break;
        }
    }

    pub fn on_char(&mut self, ch: char) {
        if ch.is_control() && ch != '\u{8}' {
            return;
        }
        let mut emitted = Vec::new();
        for layer in self.layers.iter_mut().rev() {
            if !layer.visible || !layer.interactive {
                continue;
            }
            let Some(fid) = layer.focused else {
                continue;
            };
            let val = layer.input_values.entry(fid).or_default();
            if ch == '\u{8}' {
                val.pop();
            } else {
                val.push(ch);
            }
            let new_val = val.clone();
            if let Some(bind) = layer.doc.nodes[fid].attr("s-value").map(|s| s.to_string()) {
                if let Value::Object(ref mut m) = layer.scope.state {
                    m.insert(bind.clone(), Value::String(new_val.clone()));
                }
                emitted.push(UiEvent {
                    layer: layer.id.clone(),
                    event: "input".to_string(),
                    payload: serde_json::json!({ "field": bind, "value": new_val }),
                });
            }
            layer.dirty = true;
            self.dirty = true;
            break;
        }
        self.events.extend(emitted);
    }

    pub fn on_key_down(&mut self, vk: u32) {
        // Backspace = 0x08, Return = 0x0D, Escape = 0x1B
        if vk == 0x08 {
            self.on_char('\u{8}');
        } else if vk == 0x0D {
            for layer in self.layers.iter_mut().rev() {
                if layer.visible && layer.interactive {
                    if let Some(fid) = layer.focused {
                        let val = layer.input_values.get(&fid).cloned().unwrap_or_default();
                        let field = layer.doc.nodes[fid].attr("s-value").unwrap_or("").to_string();
                        self.events.push(UiEvent {
                            layer: layer.id.clone(),
                            event: "submit".to_string(),
                            payload: serde_json::json!({ "field": field, "value": val }),
                        });
                    }
                    break;
                }
            }
        } else if vk == 0x1B {
            for layer in self.layers.iter().rev() {
                if layer.visible && layer.interactive {
                    self.events.push(UiEvent {
                        layer: layer.id.clone(),
                        event: "escape".to_string(),
                        payload: Value::Null,
                    });
                    break;
                }
            }
        }
    }

    /// Advances infinite CSS spin animations on visible layers without touching static UI.
    pub fn tick_animations(&mut self) -> bool {
        let now_ms = self.start_time.elapsed().as_secs_f32() * 1000.0;
        let mut animating = false;
        for layer in &mut self.layers {
            if !layer.visible {
                continue;
            }
            for st in layer.styles.values_mut() {
                if st.animation_infinite
                    && st.animation_duration_ms > 1.0
                    && st.animation_name.as_deref() == Some("spin")
                {
                    st.transform.rotate_deg = (now_ms / st.animation_duration_ms * 360.0) % 360.0;
                    layer.dirty = true;
                    animating = true;
                }
            }
        }
        if animating {
            self.dirty = true;
        }
        animating
    }

    pub fn render_frame(&mut self) -> Option<RenderedFrame> {
        if !self.is_dirty() {
            return None;
        }
        let mut canvas = Pixmap::new(self.width, self.height)?;
        let mut all_blur = Vec::new();
        let mut total_layout_ms = 0.0f32;
        let mut total_paint_ms = 0.0f32;

        for layer in &mut self.layers {
            if !layer.visible {
                layer.dirty = false;
                continue;
            }
            let t0 = Instant::now();
            let layout = compute_layout(
                &layer.doc,
                &layer.styles,
                &layer.text_overrides,
                &mut self.text_engine,
                self.width as f32,
                self.height as f32,
            );
            total_layout_ms += t0.elapsed().as_secs_f32() * 1000.0;

            let t1 = Instant::now();
            let mut layer_pm = Pixmap::new(self.width, self.height)?;
            let blurs = paint::paint_tree(
                &mut layer_pm,
                &layer.doc,
                &layer.styles,
                &layout,
                &layer.text_overrides,
                &layer.input_values,
                &layer.scroll_offsets,
                &self.assets,
                layer.focused,
                &mut self.text_engine,
            );
            all_blur.extend(blurs);
            canvas.draw_pixmap(
                0,
                0,
                layer_pm.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            total_paint_ms += t1.elapsed().as_secs_f32() * 1000.0;
            layer.layout = Some(layout);
            layer.dirty = false;
        }
        self.dirty = false;

        let pixels_rgba = canvas.take();
        let ram_kb = pixels_rgba.len() / 1024;
        let stats = EngineStats {
            layout_ms: total_layout_ms,
            paint_ms: total_paint_ms,
            blur_regions: all_blur.len(),
            layer_count: self.layers.len(),
            ram_kb,
        };
        self.last_stats = stats.clone();

        Some(RenderedFrame {
            width: self.width,
            height: self.height,
            pixels_rgba,
            blur_regions: all_blur,
            stats,
        })
    }
}

fn rebuild_reactive_dom(layer: &mut Layer, vw: f32, vh: f32) {
    let base_doc = ParsedDocument::parse(&layer.raw_html);
    let mut out_doc = ParsedDocument {
        nodes: Vec::new(),
        root: 0,
        body: None,
        stylesheets: base_doc.stylesheets.clone(),
        font_links: base_doc.font_links.clone(),
    };
    let root_id = out_doc.alloc(None, NodeKind::Document);
    out_doc.root = root_id;

    let mut text_overrides = HashMap::new();
    let mut node_scopes = HashMap::new();
    let mut input_values = HashMap::new();
    let old_inputs = std::mem::take(&mut layer.input_values);
    let _ = old_inputs;

    let start = base_doc.body.unwrap_or(base_doc.root);
    let body_id = out_doc.alloc(
        Some(root_id),
        NodeKind::Element {
            tag: "body".to_string(),
            attrs: base_doc.nodes[start]
                .kind
                .clone_attrs()
                .unwrap_or_default(),
            raw_svg: None,
        },
    );
    out_doc.body = Some(body_id);
    node_scopes.insert(body_id, layer.scope.clone());

    for &ch in &base_doc.nodes[start].children {
        clone_reactive(
            &base_doc,
            ch,
            body_id,
            &layer.scope,
            &mut out_doc,
            &mut text_overrides,
            &mut node_scopes,
            &mut input_values,
        );
    }

    layer.doc = out_doc;
    layer.text_overrides = text_overrides;
    layer.node_scopes = node_scopes;
    layer.input_values = input_values;
    resolve_all_styles(layer, vw, vh);
}

#[allow(clippy::too_many_arguments)]
fn clone_reactive(
    src: &ParsedDocument,
    src_id: NodeId,
    dst_parent: NodeId,
    scope: &Scope,
    dst: &mut ParsedDocument,
    text_ov: &mut HashMap<NodeId, String>,
    node_scopes: &mut HashMap<NodeId, Scope>,
    input_vals: &mut HashMap<NodeId, String>,
) {
    let node = &src.nodes[src_id];
    match &node.kind {
        NodeKind::Text(t) => {
            dst.alloc(Some(dst_parent), NodeKind::Text(t.clone()));
        }
        NodeKind::Element { tag, attrs, raw_svg } => {
            // s-for="item, idx in list"
            if let Some(for_expr) = attrs.get("s-for") {
                if let Some((lhs, rhs)) = for_expr.split_once(" in ") {
                    let parts: Vec<&str> = lhs.split(',').map(|s| s.trim()).collect();
                    let item_name = parts.first().copied().unwrap_or("item");
                    let idx_name = parts.get(1).copied();
                    let list_val = eval_expr(rhs.trim(), scope);
                    if let Value::Array(arr) = list_val {
                        for (i, item) in arr.iter().enumerate() {
                            let mut sub = scope.clone();
                            sub.locals.insert(item_name.to_string(), item.clone());
                            if let Some(inm) = idx_name {
                                sub.locals.insert(inm.to_string(), Value::from(i as u64));
                            }
                            let mut clean_attrs = attrs.clone();
                            clean_attrs.remove("s-for");
                            emit_element(src, src_id, tag, clean_attrs, raw_svg, dst_parent, &sub, dst, text_ov, node_scopes, input_vals);
                        }
                    }
                    return;
                }
            }
            emit_element(src, src_id, tag, attrs.clone(), raw_svg, dst_parent, scope, dst, text_ov, node_scopes, input_vals);
        }
        NodeKind::Document => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_element(
    src: &ParsedDocument,
    src_id: NodeId,
    tag: &str,
    mut attrs: HashMap<String, String>,
    raw_svg: &Option<String>,
    dst_parent: NodeId,
    scope: &Scope,
    dst: &mut ParsedDocument,
    text_ov: &mut HashMap<NodeId, String>,
    node_scopes: &mut HashMap<NodeId, Scope>,
    input_vals: &mut HashMap<NodeId, String>,
) {
    // s-if="expr"
    if let Some(cond) = attrs.remove("s-if") {
        if !eval_bool(&cond, scope) {
            return;
        }
    }
    // s-class="active: tab == 0, danger: hp <= 20"
    if let Some(cls_spec) = attrs.remove("s-class") {
        let mut classes: Vec<String> = attrs
            .get("class")
            .unwrap_or(&String::new())
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        for (cls, on) in eval_class_map(&cls_spec, scope) {
            if on && !classes.contains(&cls) {
                classes.push(cls);
            } else if !on {
                classes.retain(|c| c != &cls);
            }
        }
        attrs.insert("class".to_string(), classes.join(" "));
    }
    // s-style="width: hp + '%'"
    if let Some(st_spec) = attrs.remove("s-style") {
        let mut base = attrs.get("style").cloned().unwrap_or_default();
        for (k, v) in eval_style_map(&st_spec, scope) {
            if !base.is_empty() && !base.ends_with(';') {
                base.push(';');
            }
            base.push_str(&format!("{k}: {v};"));
        }
        attrs.insert("style".to_string(), base);
    }
    // Dynamic s-text
    let stext = attrs.remove("s-text").map(|expr| eval_string(&expr, scope));
    let svalue = attrs.get("s-value").map(|bind| reactive::to_display_string(&scope.lookup(bind)));

    let new_id = dst.alloc(
        Some(dst_parent),
        NodeKind::Element {
            tag: tag.to_string(),
            attrs,
            raw_svg: raw_svg.clone(),
        },
    );
    node_scopes.insert(new_id, scope.clone());

    if let Some(t) = stext {
        text_ov.insert(new_id, t);
        return;
    }
    if let Some(v) = svalue {
        input_vals.insert(new_id, v);
    }
    if raw_svg.is_some() {
        return;
    }

    for &ch in &src.nodes[src_id].children {
        clone_reactive(src, ch, new_id, scope, dst, text_ov, node_scopes, input_vals);
    }
}

fn resolve_all_styles(layer: &mut Layer, vw: f32, vh: f32) {
    layer.styles.clear();
    let start = layer.doc.body.unwrap_or(layer.doc.root);
    let mut root_default = ComputedStyle::default();
    root_default.display = DisplayMode::Flex;
    root_default.custom_vars = layer.sheet.root_vars.clone();
    resolve_recursive(
        &layer.doc,
        start,
        &root_default,
        &layer.sheet,
        &layer.interaction,
        vw,
        vh,
        &mut layer.styles,
    );
}

#[allow(clippy::too_many_arguments)]
fn resolve_recursive(
    doc: &ParsedDocument,
    node_id: NodeId,
    parent_style: &ComputedStyle,
    sheet: &StylesheetSet,
    interaction: &HashMap<NodeId, InteractionState>,
    vw: f32,
    vh: f32,
    out: &mut HashMap<NodeId, ComputedStyle>,
) {
    let st = resolve_style(doc, node_id, parent_style, sheet, interaction, vw, vh);
    let children = doc.nodes[node_id].children.clone();
    out.insert(node_id, st.clone());
    for ch in children {
        if matches!(doc.nodes[ch].kind, NodeKind::Element { .. }) {
            resolve_recursive(doc, ch, &st, sheet, interaction, vw, vh, out);
        }
    }
}

trait CloneAttrs {
    fn clone_attrs(&self) -> Option<HashMap<String, String>>;
}
impl CloneAttrs for NodeKind {
    fn clone_attrs(&self) -> Option<HashMap<String, String>> {
        match self {
            NodeKind::Element { attrs, .. } => Some(attrs.clone()),
            _ => None,
        }
    }
}

// Re-export apply_declaration cleanly
pub use css::apply_declaration as apply_css_declaration;

#[allow(dead_code)]
fn _keep_apply() {
    let mut s = ComputedStyle::default();
    apply_declaration(&mut s, "opacity", "1", 100.0, 100.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reactive_eval_and_render() {
        let html = r#"
        <!doctype html>
        <html>
        <head>
          <style>
            :root { --accent: oklch(0.75 0.16 55); }
            body { display: flex; align-items: flex-end; padding: 24px; }
            .card {
              width: 320px; padding: 16px; border-radius: 18px;
              background: rgba(15, 18, 22, 0.55);
              backdrop-filter: blur(20px) saturate(130%);
              border: 1px solid rgba(255,255,255,0.12);
              display: flex; flex-direction: column; gap: 8px;
            }
            .danger { color: #ff4d4f; }
            .row { display: flex; justify-content: space-between; }
          </style>
        </head>
        <body>
          <div class="card">
            <div class="row">
              <span s-text="hp" s-class="danger: hp <= 20">100</span>
              <span s-if="armor > 0" s-text="'ARM ' + armor"></span>
            </div>
            <div class="item" s-for="it in items" s-text="it.name"></div>
          </div>
          <script data-preview>window.IGNORE_ME = true;</script>
        </body>
        </html>
        "#;

        let mut engine = SiliconEngine::new(1280, 720);
        engine.mount("hud", html, 10, true);
        engine.set_state(
            "hud",
            r#"{"hp": 15, "armor": 50, "items": [{"name": "Аптечка"}, {"name": "Топор"}]}"#,
        );
        let frame = engine.render_frame().expect("frame rendered");
        assert_eq!(frame.width, 1280);
        assert_eq!(frame.height, 720);
        assert_eq!(frame.blur_regions.len(), 1);
        assert!((frame.blur_regions[0].blur_px - 20.0).abs() < 0.1);
        assert!(!engine.is_dirty(), "static HUD should not stay dirty");
        assert!(engine.render_frame().is_none(), "static HUD should skip repaint");
    }

    #[test]
    fn test_css_expressions() {
        let scope = Scope::from_json(r#"{"tab": 1, "hp": 20, "name": "Иван"}"#);
        assert!(eval_bool("tab == 1 && hp <= 20", &scope));
        assert_eq!(eval_string("hp + '%'", &scope), "20%");
        assert_eq!(eval_string("hp <= 20 ? 'low' : 'ok'", &scope), "low");
        assert_eq!(eval_string("'Привет, ' + name", &scope), "Привет, Иван");
    }

    #[test]
    fn test_validator_flags_external_url() {
        let html = r#"<style>.a { background-image: url(https://example.com/a.png); unknown-prop: 1; }</style><div></div>"#;
        let mut engine = SiliconEngine::new(800, 600);
        engine.mount("t", html, 1, false);
        let diags = engine.validate("t");
        assert!(diags.iter().any(|d| d.code == "external-url"));
        assert!(diags.iter().any(|d| d.code == "unsupported-css-prop"));
    }

    #[test]
    fn test_spring_physics() {
        let mut sp = anim::SpringState::new(0.0, 260.0, 22.0);
        sp.set_target(1.0);
        for _ in 0..120 {
            sp.step(1.0 / 60.0);
        }
        assert!((sp.value - 1.0).abs() < 0.01);
    }
}
