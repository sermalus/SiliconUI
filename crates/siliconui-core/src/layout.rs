use crate::css::{
    AlignMode, ComputedStyle, DisplayMode, FlexDir, FlexWrapMode, JustifyMode, LengthVal,
    OverflowMode, PositionMode,
};
use crate::dom::{NodeId, NodeKind, ParsedDocument};
use crate::text::TextEngine;
use std::collections::HashMap;
use taffy::prelude::*;
use taffy::geometry::Point;
use taffy::style::Overflow;

#[derive(Debug, Clone, Copy, Default)]
pub struct ComputedRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub content_h: f32,
}

pub struct LayoutResult {
    pub rects: HashMap<NodeId, ComputedRect>,
    pub order: Vec<NodeId>, // draw order sorted by z-index
}

struct NodeMeasureCtx<'a> {
    doc: &'a ParsedDocument,
    styles: &'a HashMap<NodeId, ComputedStyle>,
    text_engine: &'a mut TextEngine,
    text_overrides: &'a HashMap<NodeId, String>,
}

pub fn compute_layout(
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    text_overrides: &HashMap<NodeId, String>,
    text_engine: &mut TextEngine,
    viewport_w: f32,
    viewport_h: f32,
) -> LayoutResult {
    let mut taffy: TaffyTree<NodeId> = TaffyTree::new();
    let mut dom_to_taffy: HashMap<NodeId, taffy::NodeId> = HashMap::new();
    let start = doc.body.unwrap_or(doc.root);

    let root_tid = build_taffy_node(
        start,
        doc,
        styles,
        text_overrides,
        &mut taffy,
        &mut dom_to_taffy,
        viewport_w,
        viewport_h,
        true,
    );

    let ctx = NodeMeasureCtx {
        doc,
        styles,
        text_engine,
        text_overrides,
    };

    let avail = Size {
        width: AvailableSpace::Definite(viewport_w),
        height: AvailableSpace::Definite(viewport_h),
    };

    let _ = taffy.compute_layout_with_measure(
        root_tid,
        avail,
        |known, avail_space, _tid, node_ctx, _style| {
            let Some(dom_id) = node_ctx else {
                return Size::ZERO;
            };
            let dom_id = *dom_id;
            let node = &ctx.doc.nodes[dom_id];
            let st = ctx
                .styles
                .get(&dom_id)
                .or_else(|| node.parent.and_then(|p| ctx.styles.get(&p)))
                .cloned()
                .unwrap_or_default();

            let text = if let Some(ov) = ctx.text_overrides.get(&dom_id) {
                ov.as_str()
            } else if let NodeKind::Text(t) = &node.kind {
                t.as_str()
            } else if node.tag() == Some("input") || node.tag() == Some("textarea") {
                return Size {
                    width: known.width.unwrap_or(180.0),
                    height: known.height.unwrap_or(st.font_size + st.padding[0] + st.padding[2] + 12.0),
                };
            } else {
                return Size::ZERO;
            };

            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Size::ZERO;
            }
            let display_text = if st.text_uppercase {
                trimmed.to_uppercase()
            } else {
                trimmed.to_string()
            };
            let max_w = known.width.or(match avail_space.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let (tw, th) = ctx.text_engine.measure(
                &display_text,
                &st.font_family,
                st.font_size,
                st.font_weight,
                st.line_height,
                max_w,
                st.white_space,
            );
            Size {
                width: known.width.unwrap_or(tw),
                height: known.height.unwrap_or(th),
            }
        },
    );

    let mut rects = HashMap::new();
    let mut order = Vec::new();
    collect_rects(start, 0.0, 0.0, doc, styles, &taffy, &dom_to_taffy, &mut rects, &mut order);

    LayoutResult { rects, order }
}

#[allow(clippy::too_many_arguments)]
fn build_taffy_node(
    dom_id: NodeId,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    text_overrides: &HashMap<NodeId, String>,
    taffy: &mut TaffyTree<NodeId>,
    map: &mut HashMap<NodeId, taffy::NodeId>,
    vw: f32,
    vh: f32,
    is_root: bool,
) -> taffy::NodeId {
    let node = &doc.nodes[dom_id];
    let st = styles.get(&dom_id).cloned().unwrap_or_default();

    let mut tstyle = if is_root {
        let mut s = to_taffy_style(&st, vw, vh);
        s.size = Size {
            width: Dimension::Length(vw),
            height: Dimension::Length(vh),
        };
        s
    } else {
        to_taffy_style(&st, vw, vh)
    };

    // Pure whitespace text node
    if let NodeKind::Text(t) = &node.kind {
        let ov = text_overrides.get(&dom_id).map(|s| s.as_str());
        if ov.unwrap_or(t.as_str()).trim().is_empty() {
            tstyle.display = Display::None;
        }
        let tid = taffy.new_leaf_with_context(tstyle, dom_id).unwrap();
        map.insert(dom_id, tid);
        return tid;
    }

    // Inline <svg> or <input> or <img> are leaves
    if matches!(node.tag(), Some("svg") | Some("input") | Some("textarea") | Some("img")) {
        if node.tag() == Some("svg") {
            if matches!(st.width, LengthVal::Auto) {
                if let Some(w) = node.attr("width").and_then(|s| s.trim_end_matches("px").parse::<f32>().ok()) {
                    tstyle.size.width = Dimension::Length(w);
                }
            }
            if matches!(st.height, LengthVal::Auto) {
                if let Some(h) = node.attr("height").and_then(|s| s.trim_end_matches("px").parse::<f32>().ok()) {
                    tstyle.size.height = Dimension::Length(h);
                }
            }
        }
        let tid = taffy.new_leaf_with_context(tstyle, dom_id).unwrap();
        map.insert(dom_id, tid);
        return tid;
    }

    // If s-text override is set, treat element as a text leaf
    if let Some(ov) = text_overrides.get(&dom_id) {
        let _ = ov;
        if node.children.is_empty() || node.children.iter().all(|&c| matches!(doc.nodes[c].kind, NodeKind::Text(_))) {
            let tid = taffy.new_leaf_with_context(tstyle, dom_id).unwrap();
            map.insert(dom_id, tid);
            return tid;
        }
    }

    let mut children = Vec::new();
    for &ch in &node.children {
        let cst = styles.get(&ch);
        if cst.is_some_and(|s| s.display == DisplayMode::None) {
            continue;
        }
        if let NodeKind::Text(t) = &doc.nodes[ch].kind {
            if t.trim().is_empty() {
                continue;
            }
        }
        children.push(build_taffy_node(
            ch, doc, styles, text_overrides, taffy, map, vw, vh, false,
        ));
    }

    let tid = if children.is_empty() {
        taffy.new_leaf_with_context(tstyle, dom_id).unwrap()
    } else {
        taffy.new_with_children(tstyle, &children).unwrap()
    };
    map.insert(dom_id, tid);
    tid
}

fn to_dim(lv: LengthVal, vw: f32, vh: f32) -> Dimension {
    match lv {
        LengthVal::Px(v) => Dimension::Length(v),
        LengthVal::Percent(p) => Dimension::Percent(p / 100.0),
        LengthVal::Vw(v) => Dimension::Length(vw * v / 100.0),
        LengthVal::Vh(v) => Dimension::Length(vh * v / 100.0),
        LengthVal::Auto => Dimension::Auto,
    }
}

fn to_lpa(lv: LengthVal, vw: f32, vh: f32) -> LengthPercentageAuto {
    match lv {
        LengthVal::Px(v) => LengthPercentageAuto::Length(v),
        LengthVal::Percent(p) => LengthPercentageAuto::Percent(p / 100.0),
        LengthVal::Vw(v) => LengthPercentageAuto::Length(vw * v / 100.0),
        LengthVal::Vh(v) => LengthPercentageAuto::Length(vh * v / 100.0),
        LengthVal::Auto => LengthPercentageAuto::Auto,
    }
}

fn to_taffy_style(st: &ComputedStyle, vw: f32, vh: f32) -> Style {
    let mut s = Style::default();
    s.display = match st.display {
        DisplayMode::Flex | DisplayMode::InlineFlex => Display::Flex,
        DisplayMode::Grid => Display::Grid,
        DisplayMode::Block | DisplayMode::InlineBlock => Display::Block,
        DisplayMode::None => Display::None,
    };
    s.position = match st.position {
        PositionMode::Absolute | PositionMode::Fixed => Position::Absolute,
        PositionMode::Relative => Position::Relative,
    };
    s.inset = Rect {
        top: to_lpa(st.inset[0], vw, vh),
        right: to_lpa(st.inset[1], vw, vh),
        bottom: to_lpa(st.inset[2], vw, vh),
        left: to_lpa(st.inset[3], vw, vh),
    };
    s.size = Size {
        width: to_dim(st.width, vw, vh),
        height: to_dim(st.height, vw, vh),
    };
    s.min_size = Size {
        width: to_dim(st.min_width, vw, vh),
        height: to_dim(st.min_height, vw, vh),
    };
    s.max_size = Size {
        width: to_dim(st.max_width, vw, vh),
        height: to_dim(st.max_height, vw, vh),
    };
    s.aspect_ratio = st.aspect_ratio;
    s.flex_direction = match st.flex_dir {
        FlexDir::Row => FlexDirection::Row,
        FlexDir::Column => FlexDirection::Column,
        FlexDir::RowReverse => FlexDirection::RowReverse,
        FlexDir::ColumnReverse => FlexDirection::ColumnReverse,
    };
    s.flex_wrap = match st.flex_wrap {
        FlexWrapMode::Wrap => FlexWrap::Wrap,
        FlexWrapMode::NoWrap => FlexWrap::NoWrap,
    };
    s.flex_grow = st.flex_grow;
    s.flex_shrink = st.flex_shrink;
    s.flex_basis = to_dim(st.flex_basis, vw, vh);
    s.align_items = Some(map_align(st.align_items));
    s.align_self = st.align_self.map(map_align);
    s.justify_content = Some(match st.justify_content {
        JustifyMode::FlexStart => JustifyContent::FlexStart,
        JustifyMode::Center => JustifyContent::Center,
        JustifyMode::FlexEnd => JustifyContent::FlexEnd,
        JustifyMode::SpaceBetween => JustifyContent::SpaceBetween,
        JustifyMode::SpaceAround => JustifyContent::SpaceAround,
        JustifyMode::SpaceEvenly => JustifyContent::SpaceEvenly,
    });
    s.gap = Size {
        width: LengthPercentage::Length(st.gap[1]),
        height: LengthPercentage::Length(st.gap[0]),
    };
    s.padding = Rect {
        top: LengthPercentage::Length(st.padding[0]),
        right: LengthPercentage::Length(st.padding[1]),
        bottom: LengthPercentage::Length(st.padding[2]),
        left: LengthPercentage::Length(st.padding[3]),
    };
    s.margin = Rect {
        top: to_lpa(st.margin[0], vw, vh),
        right: to_lpa(st.margin[1], vw, vh),
        bottom: to_lpa(st.margin[2], vw, vh),
        left: to_lpa(st.margin[3], vw, vh),
    };
    s.border = Rect {
        top: LengthPercentage::Length(st.border[0].width),
        right: LengthPercentage::Length(st.border[1].width),
        bottom: LengthPercentage::Length(st.border[2].width),
        left: LengthPercentage::Length(st.border[3].width),
    };
    s.overflow = Point {
        x: map_overflow(st.overflow_x),
        y: map_overflow(st.overflow_y),
    };
    if !st.grid_cols.is_empty() {
        s.grid_template_columns = st.grid_cols.iter().map(|t| parse_grid_track(t)).collect();
    }
    if !st.grid_rows.is_empty() {
        s.grid_template_rows = st.grid_rows.iter().map(|t| parse_grid_track(t)).collect();
    }
    s
}

fn map_align(a: AlignMode) -> AlignItems {
    match a {
        AlignMode::Stretch => AlignItems::Stretch,
        AlignMode::FlexStart => AlignItems::FlexStart,
        AlignMode::Center => AlignItems::Center,
        AlignMode::FlexEnd => AlignItems::FlexEnd,
        AlignMode::Baseline => AlignItems::Baseline,
    }
}

fn map_overflow(o: OverflowMode) -> Overflow {
    match o {
        OverflowMode::Hidden => Overflow::Hidden,
        OverflowMode::Auto | OverflowMode::Scroll => Overflow::Scroll,
        OverflowMode::Visible => Overflow::Visible,
    }
}

fn parse_grid_track(t: &str) -> TrackSizingFunction {
    let s = t.trim();
    if let Some(fr) = s.strip_suffix("fr") {
        TrackSizingFunction::Single(NonRepeatedTrackSizingFunction {
            min: MinTrackSizingFunction::Auto,
            max: MaxTrackSizingFunction::Fraction(fr.parse().unwrap_or(1.0)),
        })
    } else if let Some(px) = s.strip_suffix("px") {
        let v = px.parse().unwrap_or(100.0);
        TrackSizingFunction::Single(NonRepeatedTrackSizingFunction {
            min: MinTrackSizingFunction::Fixed(LengthPercentage::Length(v)),
            max: MaxTrackSizingFunction::Fixed(LengthPercentage::Length(v)),
        })
    } else {
        TrackSizingFunction::Single(NonRepeatedTrackSizingFunction {
            min: MinTrackSizingFunction::Auto,
            max: MaxTrackSizingFunction::Auto,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_rects(
    dom_id: NodeId,
    ox: f32,
    oy: f32,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    taffy: &TaffyTree<NodeId>,
    map: &HashMap<NodeId, taffy::NodeId>,
    rects: &mut HashMap<NodeId, ComputedRect>,
    order: &mut Vec<NodeId>,
) {
    let Some(&tid) = map.get(&dom_id) else {
        return;
    };
    let Ok(layout) = taffy.layout(tid) else {
        return;
    };
    let x = ox + layout.location.x;
    let y = oy + layout.location.y;
    let w = layout.size.width;
    let h = layout.size.height;
    let content_h = layout.content_size.height.max(h);
    rects.insert(dom_id, ComputedRect { x, y, w, h, content_h });
    order.push(dom_id);

    let mut children = doc.nodes[dom_id].children.clone();
    children.sort_by_key(|&c| styles.get(&c).map(|s| s.z_index).unwrap_or(0));
    for ch in children {
        collect_rects(ch, x, y, doc, styles, taffy, map, rects, order);
    }
}
