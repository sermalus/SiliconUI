use crate::css::{
    BackgroundImage, Color, ComputedStyle, DisplayMode, OverflowMode, TextAlignMode,
};
use crate::dom::{NodeId, NodeKind, ParsedDocument};
use crate::layout::LayoutResult;
use crate::text::TextEngine;
use crate::BackdropBlurRegion;
use std::collections::HashMap;
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point,
    RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

pub fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let half = (w * 0.5).min(h * 0.5);
    let tl = r[0].clamp(0.0, half);
    let tr = r[1].clamp(0.0, half);
    let br = r[2].clamp(0.0, half);
    let bl = r[3].clamp(0.0, half);
    const K: f32 = 0.552_284_8;

    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);
    pb.line_to(x + w - tr, y);
    if tr > 0.0 {
        pb.cubic_to(x + w - tr + tr * K, y, x + w, y + tr - tr * K, x + w, y + tr);
    }
    pb.line_to(x + w, y + h - br);
    if br > 0.0 {
        pb.cubic_to(
            x + w,
            y + h - br + br * K,
            x + w - br + br * K,
            y + h,
            x + w - br,
            y + h,
        );
    }
    pb.line_to(x + bl, y + h);
    if bl > 0.0 {
        pb.cubic_to(x + bl - bl * K, y + h, x, y + h - bl + bl * K, x, y + h - bl);
    }
    pb.line_to(x, y + tl);
    if tl > 0.0 {
        pb.cubic_to(x, y + tl - tl * K, x + tl - tl * K, y, x + tl, y);
    }
    pb.close();
    pb.finish()
}

fn skia_color(c: Color, opacity: f32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba(
        c.r.clamp(0.0, 1.0),
        c.g.clamp(0.0, 1.0),
        c.b.clamp(0.0, 1.0),
        (c.a * opacity).clamp(0.0, 1.0),
    )
    .unwrap_or(tiny_skia::Color::TRANSPARENT)
}

#[allow(clippy::too_many_arguments)]
pub fn paint_tree(
    pixmap: &mut Pixmap,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    layout: &LayoutResult,
    text_overrides: &HashMap<NodeId, String>,
    input_values: &HashMap<NodeId, String>,
    scroll_offsets: &HashMap<NodeId, f32>,
    assets: &HashMap<String, Pixmap>,
    focused_node: Option<NodeId>,
    text_engine: &mut TextEngine,
) -> Vec<BackdropBlurRegion> {
    let mut blur_regions = Vec::new();
    let vw = pixmap.width() as f32;
    let vh = pixmap.height() as f32;

    let start = doc.body.unwrap_or(doc.root);
    paint_node(
        start,
        pixmap,
        doc,
        styles,
        layout,
        text_overrides,
        input_values,
        scroll_offsets,
        assets,
        focused_node,
        text_engine,
        1.0,
        0.0,
        None,
        vw,
        vh,
        &mut blur_regions,
    );

    blur_regions
}

#[allow(clippy::too_many_arguments)]
fn paint_node(
    dom_id: NodeId,
    pixmap: &mut Pixmap,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    layout: &LayoutResult,
    text_overrides: &HashMap<NodeId, String>,
    input_values: &HashMap<NodeId, String>,
    scroll_offsets: &HashMap<NodeId, f32>,
    assets: &HashMap<String, Pixmap>,
    focused_node: Option<NodeId>,
    text_engine: &mut TextEngine,
    parent_opacity: f32,
    scroll_dy: f32,
    clip_rect: Option<[f32; 4]>,
    vw: f32,
    vh: f32,
    blur_regions: &mut Vec<BackdropBlurRegion>,
) {
    let Some(node) = doc.nodes.get(dom_id) else {
        return;
    };
    let Some(rect) = layout.rects.get(&dom_id).copied() else {
        return;
    };
    let st = styles.get(&dom_id).cloned().unwrap_or_default();
    if st.display == DisplayMode::None || st.visibility_hidden || st.opacity <= 0.001 {
        return;
    }

    let opacity = parent_opacity * st.opacity;
    let x = rect.x + st.transform.translate_x;
    let y = rect.y - scroll_dy + st.transform.translate_y;
    let w = rect.w * st.transform.scale_x;
    let h = rect.h * st.transform.scale_y;

    // Text node
    if let NodeKind::Text(raw) = &node.kind {
        let content = text_overrides.get(&dom_id).map(|s| s.as_str()).unwrap_or(raw.as_str());
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            let pst = node.parent.and_then(|p| styles.get(&p)).cloned().unwrap_or_default();
            let display = if pst.text_uppercase {
                trimmed.to_uppercase()
            } else {
                trimmed.to_string()
            };
            let mut pm = pixmap.as_mut();
            text_engine.draw_text(
                &mut pm,
                &display,
                x,
                y,
                w.max(1.0),
                h.max(pst.line_height),
                &pst.font_family,
                pst.font_size,
                pst.font_weight,
                pst.line_height,
                pst.color,
                opacity,
                pst.text_align,
                pst.white_space,
                clip_rect,
            );
        }
        return;
    }

    // Optional clip mask for ancestor overflow:hidden/auto/scroll
    let clip_mask = clip_rect.and_then(|c| {
        let mut m = Mask::new(pixmap.width(), pixmap.height())?;
        let p = PathBuilder::from_rect(Rect::from_ltrb(
            c[0].max(0.0),
            c[1].max(0.0),
            c[2].min(vw).max(c[0] + 0.01),
            c[3].min(vh).max(c[1] + 0.01),
        )?);
        m.fill_path(&p, FillRule::Winding, true, Transform::identity());
        Some(m)
    });

    // Extract GPU BackdropBlurRegion if backdrop-filter: blur(...) is set
    if let Some(bf) = st.backdrop {
        if bf.blur_px > 0.1 && w > 2.0 && h > 2.0 {
            let tint = [st.bg_color.r, st.bg_color.g, st.bg_color.b, st.bg_color.a * opacity];
            blur_regions.push(BackdropBlurRegion {
                x,
                y,
                w,
                h,
                radius: st.border_radius,
                blur_px: bf.blur_px,
                saturate: bf.saturate,
                brightness: bf.brightness,
                tint,
                noise_alpha: st.frosted_noise,
            });
        }
    }

    // 1. Soft outer drop shadow (glass panels use analytic Gaussian SDF shadow in GPU shader)
    if st.backdrop.is_none() {
        for sh in &st.box_shadows {
            if sh.inset || sh.color.a <= 0.002 {
                continue;
            }
            let max_blur = sh.blur.min(24.0);
            let layers: usize = if max_blur > 1.0 { 12 } else { 1 };
            let total_alpha = (sh.color.a * 0.36).clamp(0.0, 0.28);
            for i in 0..layers {
                let t = if layers == 1 { 0.0 } else { (i + 1) as f32 / layers as f32 };
                let expand = sh.spread + max_blur * t;
                let falloff = (1.0 - t) * (1.0 - t);
                let a = total_alpha * falloff / (layers as f32 * 0.42);
                if a <= 0.001 {
                    continue;
                }
                let col = Color { a: a.clamp(0.0, 0.08), ..sh.color };
                let rad = [
                    (st.border_radius[0] + expand).max(0.0),
                    (st.border_radius[1] + expand).max(0.0),
                    (st.border_radius[2] + expand).max(0.0),
                    (st.border_radius[3] + expand).max(0.0),
                ];
                if let Some(p) = build_rounded_rect_path(
                    x + sh.x - expand,
                    y + sh.y - expand,
                    w + expand * 2.0,
                    h + expand * 2.0,
                    rad,
                ) {
                    let mut paint = Paint::default();
                    paint.set_color(skia_color(col, opacity));
                    paint.anti_alias = true;
                    pixmap.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                }
            }
        }
    }

    // 2. Background fill (skip solid fill duplication if GPU blur shader already tinted it,
    //    UNLESS background has gradient or no backdrop-filter)
    let path_opt = build_rounded_rect_path(x, y, w, h, st.border_radius);
    if let Some(ref path) = path_opt {
        if st.backdrop.is_none() && st.bg_color.a > 0.002 {
            let mut paint = Paint::default();
            paint.set_color(skia_color(st.bg_color, opacity));
            paint.anti_alias = true;
            pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
        }
        match &st.bg_image {
            BackgroundImage::LinearGradient { angle_deg, stops } if stops.len() >= 2 => {
                let rad = (angle_deg - 90.0).to_radians();
                let dx = rad.cos();
                let dy = rad.sin();
                let cx = x + w * 0.5;
                let cy = y + h * 0.5;
                let half_len = (dx.abs() * w + dy.abs() * h) * 0.5;
                let p0 = Point::from_xy(cx - dx * half_len, cy - dy * half_len);
                let p1 = Point::from_xy(cx + dx * half_len, cy + dy * half_len);
                let sk_stops: Vec<GradientStop> = stops
                    .iter()
                    .map(|s| GradientStop::new(s.pos, skia_color(s.color, opacity)))
                    .collect();
                if let Some(shader) = LinearGradient::new(p0, p1, sk_stops, SpreadMode::Pad, Transform::identity()) {
                    let mut paint = Paint::default();
                    paint.shader = shader;
                    paint.anti_alias = true;
                    pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                }
            }
            BackgroundImage::RadialGradient { stops } if stops.len() >= 2 => {
                let center = Point::from_xy(x + w * 0.5, y + h * 0.5);
                let r = (w.max(h) * 0.5).max(1.0);
                let sk_stops: Vec<GradientStop> = stops
                    .iter()
                    .map(|s| GradientStop::new(s.pos, skia_color(s.color, opacity)))
                    .collect();
                if let Some(shader) = RadialGradient::new(center, center, r, sk_stops, SpreadMode::Pad, Transform::identity()) {
                    let mut paint = Paint::default();
                    paint.shader = shader;
                    paint.anti_alias = true;
                    pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                }
            }
            BackgroundImage::Url(uri) => {
                if let Some(img) = assets.get(uri) {
                    let sx = w / img.width().max(1) as f32;
                    let sy = h / img.height().max(1) as f32;
                    let mut paint = Paint::default();
                    paint.shader = tiny_skia::Pattern::new(
                        img.as_ref(),
                        SpreadMode::Pad,
                        tiny_skia::FilterQuality::Bilinear,
                        opacity,
                        Transform::from_scale(sx, sy).post_translate(x, y),
                    );
                    pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                }
            }
            _ => {}
        }

        // 3. Borders (uniform stroke when all 4 sides match; per-side rects otherwise)
        let [bt, br, bb, bl] = &st.border;
        let uniform = (bt.width - br.width).abs() < 0.01
            && (bt.width - bb.width).abs() < 0.01
            && (bt.width - bl.width).abs() < 0.01
            && bt.color == br.color
            && bt.color == bb.color
            && bt.color == bl.color;
        if uniform {
            let bw = bt.width;
            if bw > 0.05 && bt.color.a > 0.002 {
                let inset = bw * 0.5;
                if let Some(bp) = build_rounded_rect_path(
                    x + inset,
                    y + inset,
                    (w - bw).max(0.5),
                    (h - bw).max(0.5),
                    [
                        (st.border_radius[0] - inset).max(0.0),
                        (st.border_radius[1] - inset).max(0.0),
                        (st.border_radius[2] - inset).max(0.0),
                        (st.border_radius[3] - inset).max(0.0),
                    ],
                ) {
                    let mut paint = Paint::default();
                    paint.set_color(skia_color(bt.color, opacity));
                    paint.anti_alias = true;
                    let stroke = Stroke { width: bw, ..Default::default() };
                    pixmap.stroke_path(&bp, &paint, &stroke, Transform::identity(), clip_mask.as_ref());
                }
            }
        } else {
            let sides = [
                (bt, x, y, w, bt.width),
                (br, x + w - br.width, y, br.width, h),
                (bb, x, y + h - bb.width, w, bb.width),
                (bl, x, y, bl.width, h),
            ];
            for (side, sx, sy, sw, sh) in sides {
                if side.width > 0.05 && side.color.a > 0.002 {
                    if let Some(r) = Rect::from_xywh(sx, sy, sw.max(0.1), sh.max(0.1)) {
                        let p = PathBuilder::from_rect(r);
                        let mut paint = Paint::default();
                        paint.set_color(skia_color(side.color, opacity));
                        pixmap.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                    }
                }
            }
        }
    }

    // 4. Inline <svg> via resvg
    if let NodeKind::Element { tag, raw_svg: Some(svg_xml), attrs } = &node.kind {
        if tag == "svg" {
            let mut xml = svg_xml.clone();
            // Apply CSS `color` as currentColor
            let hex = format!(
                "#{:02x}{:02x}{:02x}",
                (st.color.r.clamp(0.0, 1.0) * 255.0) as u8,
                (st.color.g.clamp(0.0, 1.0) * 255.0) as u8,
                (st.color.b.clamp(0.0, 1.0) * 255.0) as u8
            );
            xml = xml.replace("currentColor", &hex);
            let _ = attrs;
            let opt = resvg::usvg::Options::default();
            if let Ok(tree) = resvg::usvg::Tree::from_str(&xml, &opt) {
                let sz = tree.size();
                if sz.width() > 0.0 && sz.height() > 0.0 && w > 0.5 && h > 0.5 {
                    let sx = w / sz.width();
                    let sy = h / sz.height();
                    let tf = Transform::from_scale(sx, sy).post_translate(x, y);
                    let svg_clip = Mask::new(pixmap.width(), pixmap.height()).and_then(|mut m| {
                        let cx0 = clip_rect.map(|c| c[0].max(x)).unwrap_or(x).max(0.0);
                        let cy0 = clip_rect.map(|c| c[1].max(y)).unwrap_or(y).max(0.0);
                        let cx1 = clip_rect.map(|c| c[2].min(x + w)).unwrap_or(x + w).min(vw);
                        let cy1 = clip_rect.map(|c| c[3].min(y + h)).unwrap_or(y + h).min(vh);
                        let r = Rect::from_ltrb(cx0, cy0, cx1.max(cx0 + 0.01), cy1.max(cy0 + 0.01))?;
                        let p = PathBuilder::from_rect(r);
                        m.fill_path(&p, FillRule::Winding, true, Transform::identity());
                        Some(m)
                    });
                    if let Some(mut sub) = tiny_skia::Pixmap::new(
                        (w.ceil() as u32).max(1),
                        (h.ceil() as u32).max(1),
                    ) {
                        let sub_tf = Transform::from_scale(sx, sy);
                        let mut sub_pm = sub.as_mut();
                        resvg::render(&tree, sub_tf, &mut sub_pm);
                        let mut paint = tiny_skia::PixmapPaint::default();
                        paint.opacity = opacity;
                        paint.quality = tiny_skia::FilterQuality::Bilinear;
                        let draw_tf = if st.transform.rotate_deg.abs() > 0.01 {
                            let cx = w * 0.5;
                            let cy = h * 0.5;
                            Transform::from_rotate_at(st.transform.rotate_deg, cx, cy)
                                .post_translate(x, y)
                        } else {
                            Transform::from_translate(x.round(), y.round())
                        };
                        pixmap.draw_pixmap(
                            0,
                            0,
                            sub.as_ref(),
                            &paint,
                            draw_tf,
                            clip_mask.as_ref().or(svg_clip.as_ref()),
                        );
                    } else {
                        let mut pm = pixmap.as_mut();
                        resvg::render(&tree, tf, &mut pm);
                    }
                }
            }
            return;
        }
    }

    // 5. <img>
    if node.tag() == Some("img") {
        if let Some(src) = node.attr("src") {
            if let Some(img) = assets.get(src) {
                if let Some(ref p) = path_opt {
                    let sx = w / img.width().max(1) as f32;
                    let sy = h / img.height().max(1) as f32;
                    let mut paint = Paint::default();
                    paint.shader = tiny_skia::Pattern::new(
                        img.as_ref(),
                        SpreadMode::Pad,
                        tiny_skia::FilterQuality::Bilinear,
                        opacity,
                        Transform::from_scale(sx, sy).post_translate(x, y),
                    );
                    pixmap.fill_path(p, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
                }
            }
        }
        return;
    }

    // 6. <input> / <textarea>
    if node.tag() == Some("input") || node.tag() == Some("textarea") {
        let val = input_values
            .get(&dom_id)
            .map(|s| s.as_str())
            .or_else(|| node.attr("value"))
            .unwrap_or("");
        let placeholder = node.attr("placeholder").unwrap_or("");
        let (text, col) = if val.is_empty() {
            (placeholder, Color { a: st.color.a * 0.45, ..st.color })
        } else {
            (val, st.color)
        };
        let tx = x + st.padding[3];
        let ty = y + (h - st.line_height) * 0.5;
        let tw = (w - st.padding[1] - st.padding[3]).max(1.0);
        let mut pm = pixmap.as_mut();
        text_engine.draw_text(
            &mut pm,
            text,
            tx,
            ty,
            tw,
            st.line_height,
            &st.font_family,
            st.font_size,
            st.font_weight,
            st.line_height,
            col,
            opacity,
            TextAlignMode::Left,
            crate::css::WhiteSpaceMode::NoWrap,
            clip_rect,
        );
        if focused_node == Some(dom_id) {
            let (mw, _) = text_engine.measure(
                val,
                &st.font_family,
                st.font_size,
                st.font_weight,
                st.line_height,
                None,
                crate::css::WhiteSpaceMode::NoWrap,
            );
            let cx = tx + mw + 1.0;
            if let Some(rect_c) = Rect::from_xywh(cx, y + 6.0, 1.5, (h - 12.0).max(10.0)) {
                let cp = PathBuilder::from_rect(rect_c);
                let mut paint = Paint::default();
                paint.set_color(skia_color(st.color, opacity));
                pixmap.fill_path(&cp, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
            }
        }
        return;
    }

    // 7. s-text override on leaf element
    if let Some(ov) = text_overrides.get(&dom_id) {
        if node.children.is_empty() || node.children.iter().all(|&c| matches!(doc.nodes[c].kind, NodeKind::Text(_))) {
            let display = if st.text_uppercase {
                ov.to_uppercase()
            } else {
                ov.clone()
            };
            let tx = x + st.padding[3];
            let ty = y + st.padding[0];
            let tw = (w - st.padding[1] - st.padding[3]).max(1.0);
            let th = (h - st.padding[0] - st.padding[2]).max(st.line_height);
            let mut pm = pixmap.as_mut();
            text_engine.draw_text(
                &mut pm,
                &display,
                tx,
                ty,
                tw,
                th,
                &st.font_family,
                st.font_size,
                st.font_weight,
                st.line_height,
                st.color,
                opacity,
                st.text_align,
                st.white_space,
                clip_rect,
            );
            return;
        }
    }

    // Compute child clip + scroll offset
    let clips = matches!(
        st.overflow_y,
        OverflowMode::Hidden | OverflowMode::Auto | OverflowMode::Scroll
    ) || matches!(st.overflow_x, OverflowMode::Hidden);
    let child_clip = if clips {
        let nr = [x, y, x + w, y + h];
        Some(if let Some(c) = clip_rect {
            [c[0].max(nr[0]), c[1].max(nr[1]), c[2].min(nr[2]), c[3].min(nr[3])]
        } else {
            nr
        })
    } else {
        clip_rect
    };
    let my_scroll = scroll_offsets.get(&dom_id).copied().unwrap_or(0.0);

    let mut children = node.children.clone();
    children.sort_by_key(|&c| styles.get(&c).map(|s| s.z_index).unwrap_or(0));
    for ch in children {
        paint_node(
            ch,
            pixmap,
            doc,
            styles,
            layout,
            text_overrides,
            input_values,
            scroll_offsets,
            assets,
            focused_node,
            text_engine,
            opacity,
            scroll_dy + my_scroll,
            child_clip,
            vw,
            vh,
            blur_regions,
        );
    }

    // Subtle sleek scrollbar if scrollable content overflows
    if matches!(st.overflow_y, OverflowMode::Auto | OverflowMode::Scroll) && rect.content_h > h + 2.0 {
        let track_h = (h - 8.0).max(16.0);
        let thumb_h = (track_h * (h / rect.content_h)).clamp(20.0, track_h);
        let max_scroll = (rect.content_h - h).max(1.0);
        let thumb_y = y + 4.0 + (track_h - thumb_h) * (my_scroll / max_scroll).clamp(0.0, 1.0);
        if let Some(tp) = build_rounded_rect_path(x + w - 7.0, thumb_y, 3.5, thumb_h, [2.0; 4]) {
            let mut paint = Paint::default();
            paint.set_color(skia_color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.25 }, opacity));
            paint.anti_alias = true;
            pixmap.fill_path(&tp, &paint, FillRule::Winding, Transform::identity(), clip_mask.as_ref());
        }
    }
}

/// CPU box-blur + rounded SDF glass composite for `siliconui-preview` (matches GPU Dual-Kawase look).
pub fn apply_cpu_backdrop_blur(canvas: &mut Pixmap, regions: &[BackdropBlurRegion]) {
    if regions.is_empty() {
        return;
    }
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let src = canvas.data().to_vec();

    // Create 1/2-res blurred buffer for fast smooth frosted blur
    let hw = (w / 2).max(1);
    let hh = (h / 2).max(1);
    let mut half = vec![0.0f32; hw * hh * 3];
    for y in 0..hh {
        for x in 0..hw {
            let si = ((y * 2).min(h - 1) * w + (x * 2).min(w - 1)) * 4;
            let di = (y * hw + x) * 3;
            half[di] = src[si] as f32;
            half[di + 1] = src[si + 1] as f32;
            half[di + 2] = src[si + 2] as f32;
        }
    }

    let max_blur = regions.iter().map(|r| r.blur_px).fold(0.0f32, f32::max);
    let rad = ((max_blur / 4.0) as usize).clamp(1, 10);
    let mut tmp = vec![0.0f32; hw * hh * 3];
    // 2 separable box blur passes ≈ smooth Gaussian/Kawase
    for _ in 0..2 {
        for y in 0..hh {
            for x in 0..hw {
                let mut sum = [0.0f32; 3];
                let mut cnt = 0.0;
                let x0 = x.saturating_sub(rad);
                let x1 = (x + rad).min(hw - 1);
                for sx in x0..=x1 {
                    let i = (y * hw + sx) * 3;
                    sum[0] += half[i];
                    sum[1] += half[i + 1];
                    sum[2] += half[i + 2];
                    cnt += 1.0;
                }
                let o = (y * hw + x) * 3;
                tmp[o] = sum[0] / cnt;
                tmp[o + 1] = sum[1] / cnt;
                tmp[o + 2] = sum[2] / cnt;
            }
        }
        for y in 0..hh {
            for x in 0..hw {
                let mut sum = [0.0f32; 3];
                let mut cnt = 0.0;
                let y0 = y.saturating_sub(rad);
                let y1 = (y + rad).min(hh - 1);
                for sy in y0..=y1 {
                    let i = (sy * hw + x) * 3;
                    sum[0] += tmp[i];
                    sum[1] += tmp[i + 1];
                    sum[2] += tmp[i + 2];
                    cnt += 1.0;
                }
                let o = (y * hw + x) * 3;
                half[o] = sum[0] / cnt;
                half[o + 1] = sum[1] / cnt;
                half[o + 2] = sum[2] / cnt;
            }
        }
    }

    let data = canvas.data_mut();
    for r in regions {
        let x0 = (r.x.max(0.0) as usize).min(w);
        let y0 = (r.y.max(0.0) as usize).min(h);
        let x1 = ((r.x + r.w).ceil().max(0.0) as usize).min(w);
        let y1 = ((r.y + r.h).ceil().max(0.0) as usize).min(h);
        let hsw = r.w * 0.5;
        let hsh = r.h * 0.5;
        let cx = r.x + hsw;
        let cy = r.y + hsh;

        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let py = y as f32 + 0.5 - cy;
                let rad_c = if px > 0.0 {
                    if py > 0.0 { r.radius[2] } else { r.radius[1] }
                } else if py > 0.0 {
                    r.radius[3]
                } else {
                    r.radius[0]
                }
                .min(hsw.min(hsh));
                let qx = px.abs() - hsw + rad_c;
                let qy = py.abs() - hsh + rad_c;
                let dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad_c;
                let mask = (0.5 - dist).clamp(0.0, 1.0);
                if mask <= 0.001 {
                    continue;
                }
                let bi = ((y / 2).min(hh - 1) * hw + (x / 2).min(hw - 1)) * 3;
                let mut cr = half[bi] / 255.0 * r.brightness;
                let mut cg = half[bi + 1] / 255.0 * r.brightness;
                let mut cb = half[bi + 2] / 255.0 * r.brightness;
                let luma = 0.2126 * cr + 0.7152 * cg + 0.0722 * cb;
                cr = luma + (cr - luma) * r.saturate;
                cg = luma + (cg - luma) * r.saturate;
                cb = luma + (cb - luma) * r.saturate;
                let ta = r.tint[3];
                cr = cr * (1.0 - ta) + r.tint[0] * ta;
                cg = cg * (1.0 - ta) + r.tint[1] * ta;
                cb = cb * (1.0 - ta) + r.tint[2] * ta;
                let oi = (y * w + x) * 4;
                data[oi] = ((cr.clamp(0.0, 1.0) * 255.0) * mask + data[oi] as f32 * (1.0 - mask)) as u8;
                data[oi + 1] = ((cg.clamp(0.0, 1.0) * 255.0) * mask + data[oi + 1] as f32 * (1.0 - mask)) as u8;
                data[oi + 2] = ((cb.clamp(0.0, 1.0) * 255.0) * mask + data[oi + 2] as f32 * (1.0 - mask)) as u8;
                data[oi + 3] = 255;
            }
        }
    }
}
