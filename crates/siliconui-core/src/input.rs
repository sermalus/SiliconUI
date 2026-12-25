use crate::css::{ComputedStyle, DisplayMode, OverflowMode};
use crate::dom::{NodeId, ParsedDocument};
use crate::layout::LayoutResult;
use std::collections::HashMap;

pub fn hit_test(
    x: f32,
    y: f32,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    layout: &LayoutResult,
    scroll_offsets: &HashMap<NodeId, f32>,
) -> Option<NodeId> {
    let mut hit = None;
    for &id in &layout.order {
        let Some(node) = doc.nodes.get(id) else {
            continue;
        };
        if node.tag().is_none() {
            continue;
        }
        let st = styles.get(&id);
        if st.is_some_and(|s| s.display == DisplayMode::None || s.pointer_events_none || s.visibility_hidden) {
            continue;
        }
        let Some(r) = layout.rects.get(&id) else {
            continue;
        };
        let mut sy = 0.0f32;
        let mut cur = node.parent;
        while let Some(pid) = cur {
            sy += scroll_offsets.get(&pid).copied().unwrap_or(0.0);
            cur = doc.nodes[pid].parent;
        }
        let ry = r.y - sy;
        if x >= r.x && x <= r.x + r.w && y >= ry && y <= ry + r.h {
            hit = Some(id);
        }
    }
    hit
}

pub fn find_scrollable_ancestor(
    node_id: NodeId,
    doc: &ParsedDocument,
    styles: &HashMap<NodeId, ComputedStyle>,
    layout: &LayoutResult,
) -> Option<(NodeId, f32)> {
    let mut cur = Some(node_id);
    while let Some(id) = cur {
        if let (Some(st), Some(r)) = (styles.get(&id), layout.rects.get(&id)) {
            if matches!(st.overflow_y, OverflowMode::Auto | OverflowMode::Scroll) && r.content_h > r.h + 1.0 {
                return Some((id, r.content_h - r.h));
            }
        }
        cur = doc.nodes.get(id).and_then(|n| n.parent);
    }
    None
}
