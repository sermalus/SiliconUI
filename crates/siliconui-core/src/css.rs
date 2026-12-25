use crate::dom::{DomNode, NodeId, ParsedDocument};
use lightningcss::stylesheet::{MinifyOptions, ParserOptions, PrinterOptions, StyleSheet};
use lightningcss::targets::{Browsers, Targets};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32, // 0..1 sRGB
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const WHITE: Self = Self { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    pub const BLACK: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

    pub fn to_rgba8(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            (self.g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            (self.b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            (self.a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LengthVal {
    Px(f32),
    Percent(f32),
    Vw(f32),
    Vh(f32),
    Auto,
}

impl LengthVal {
    pub fn resolve(self, base: f32, vw: f32, vh: f32) -> f32 {
        match self {
            Self::Px(v) => v,
            Self::Percent(p) => base * (p / 100.0),
            Self::Vw(v) => vw * (v / 100.0),
            Self::Vh(v) => vh * (v / 100.0),
            Self::Auto => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Flex,
    Grid,
    Block,
    InlineFlex,
    InlineBlock,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDir {
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexWrapMode {
    NoWrap,
    Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignMode {
    Stretch,
    FlexStart,
    Center,
    FlexEnd,
    Baseline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JustifyMode {
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionMode {
    Relative,
    Absolute,
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverflowMode {
    Visible,
    Hidden,
    Auto,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignMode {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteSpaceMode {
    Normal,
    NoWrap,
    PreWrap,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GradientStop {
    pub color: Color,
    pub pos: f32, // 0..1
}

#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundImage {
    None,
    LinearGradient {
        angle_deg: f32,
        stops: Vec<GradientStop>,
    },
    RadialGradient {
        stops: Vec<GradientStop>,
    },
    Url(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoxShadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    pub inset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropFilter {
    pub blur_px: f32,
    pub saturate: f32,
    pub brightness: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2D {
    pub translate_x: f32,
    pub translate_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotate_deg: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate_deg: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BorderSide {
    pub width: f32,
    pub color: Color,
}

impl Default for BorderSide {
    fn default() -> Self {
        Self {
            width: 0.0,
            color: Color::TRANSPARENT,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransitionSpec {
    pub duration_ms: f32,
    pub delay_ms: f32,
    pub spring_stiffness: Option<f32>,
    pub spring_damping: Option<f32>,
    pub bezier: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    pub display: DisplayMode,
    pub position: PositionMode,
    pub inset: [LengthVal; 4], // top, right, bottom, left
    pub width: LengthVal,
    pub height: LengthVal,
    pub min_width: LengthVal,
    pub min_height: LengthVal,
    pub max_width: LengthVal,
    pub max_height: LengthVal,
    pub flex_dir: FlexDir,
    pub flex_wrap: FlexWrapMode,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: LengthVal,
    pub align_items: AlignMode,
    pub align_self: Option<AlignMode>,
    pub justify_content: JustifyMode,
    pub grid_cols: Vec<String>,
    pub grid_rows: Vec<String>,
    pub gap: [f32; 2], // row, col
    pub padding: [f32; 4], // t, r, b, l
    pub margin: [LengthVal; 4], // t, r, b, l
    pub overflow_x: OverflowMode,
    pub overflow_y: OverflowMode,
    pub z_index: i32,
    pub box_sizing_border: bool,
    pub aspect_ratio: Option<f32>,

    // Visual
    pub bg_color: Color,
    pub bg_image: BackgroundImage,
    pub border: [BorderSide; 4], // t, r, b, l
    pub border_radius: [f32; 4], // tl, tr, br, bl
    pub box_shadows: Vec<BoxShadow>,
    pub opacity: f32,
    pub backdrop: Option<BackdropFilter>,
    pub transform: Transform2D,
    pub pointer_events_none: bool,
    pub cursor_pointer: bool,
    pub visibility_hidden: bool,
    pub frosted_noise: f32,

    // Typography (inherited)
    pub color: Color,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u16,
    pub line_height: f32, // px
    pub line_height_explicit: bool,
    pub letter_spacing: f32,
    pub text_align: TextAlignMode,
    pub white_space: WhiteSpaceMode,
    pub text_overflow_ellipsis: bool,
    pub text_uppercase: bool,

    // Transitions & Animations
    pub transition: Option<TransitionSpec>,
    pub animation_name: Option<String>,
    pub animation_duration_ms: f32,
    pub animation_infinite: bool,
    pub custom_vars: HashMap<String, String>,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: DisplayMode::Block,
            position: PositionMode::Relative,
            inset: [LengthVal::Auto; 4],
            width: LengthVal::Auto,
            height: LengthVal::Auto,
            min_width: LengthVal::Auto,
            min_height: LengthVal::Auto,
            max_width: LengthVal::Auto,
            max_height: LengthVal::Auto,
            flex_dir: FlexDir::Row,
            flex_wrap: FlexWrapMode::NoWrap,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: LengthVal::Auto,
            align_items: AlignMode::Stretch,
            align_self: None,
            justify_content: JustifyMode::FlexStart,
            grid_cols: Vec::new(),
            grid_rows: Vec::new(),
            gap: [0.0, 0.0],
            padding: [0.0; 4],
            margin: [LengthVal::Px(0.0); 4],
            overflow_x: OverflowMode::Visible,
            overflow_y: OverflowMode::Visible,
            z_index: 0,
            box_sizing_border: true,
            aspect_ratio: None,
            bg_color: Color::TRANSPARENT,
            bg_image: BackgroundImage::None,
            border: [
                BorderSide::default(),
                BorderSide::default(),
                BorderSide::default(),
                BorderSide::default(),
            ],
            border_radius: [0.0; 4],
            box_shadows: Vec::new(),
            opacity: 1.0,
            backdrop: None,
            transform: Transform2D::default(),
            pointer_events_none: false,
            cursor_pointer: false,
            visibility_hidden: false,
            frosted_noise: 0.0,
            color: Color { r: 0.94, g: 0.94, b: 0.96, a: 1.0 },
            font_family: "Manrope".to_string(),
            font_size: 14.0,
            font_weight: 400,
            line_height: 19.6,
            line_height_explicit: false,
            letter_spacing: 0.0,
            text_align: TextAlignMode::Left,
            white_space: WhiteSpaceMode::Normal,
            text_overflow_ellipsis: false,
            text_uppercase: false,
            transition: None,
            animation_name: None,
            animation_duration_ms: 0.0,
            animation_infinite: false,
            custom_vars: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Declaration {
    pub prop: String,
    pub value: String,
    pub important: bool,
}

#[derive(Debug, Clone)]
pub struct CssRule {
    pub selector: String,
    pub specificity: u32,
    pub order: u32,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone)]
pub struct KeyframeStop {
    pub progress: f32,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone)]
pub struct FontFaceRule {
    pub family: String,
    pub weight: u16,
    pub src: String,
}

#[derive(Debug, Clone, Default)]
pub struct StylesheetSet {
    pub rules: Vec<CssRule>,
    pub keyframes: HashMap<String, Vec<KeyframeStop>>,
    pub font_faces: Vec<FontFaceRule>,
    pub root_vars: HashMap<String, String>,
    pub warnings: Vec<String>,
}

impl StylesheetSet {
    pub fn parse_css_list(sheets: &[String]) -> Self {
        let mut set = Self::default();
        let mut order: u32 = 0;

        for raw in sheets {
            let lowered = lower_with_lightningcss(raw);
            let src = lowered.as_deref().unwrap_or(raw.as_str());
            parse_rules_into(src, &mut set, &mut order);
        }

        // Collect :root custom properties
        for r in &set.rules {
            if r.selector.trim() == ":root" || r.selector.trim() == "html" {
                for d in &r.declarations {
                    if d.prop.starts_with("--") {
                        set.root_vars.insert(d.prop.clone(), d.value.clone());
                    }
                }
            }
        }
        set
    }
}

/// Use lightningcss to flatten modern CSS nesting, oklch(), color-mix(), and normalize syntax.
fn lower_with_lightningcss(raw: &str) -> Option<String> {
    let mut sheet = StyleSheet::parse(raw, ParserOptions::default()).ok()?;
    let targets = Targets::from(Browsers {
        chrome: Some(80 << 16), // lowers oklch, color-mix, nesting cleanly to rgba/flat rules
        ..Default::default()
    });
    let _ = sheet.minify(MinifyOptions {
        targets,
        ..Default::default()
    });
    let res = sheet
        .to_css(PrinterOptions {
            minify: false,
            targets,
            ..Default::default()
        })
        .ok()?;
    Some(res.code)
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    for (rel, ch) in s[open_idx..].char_indices() {
        if let Some(q) = in_str {
            if ch == q {
                in_str = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_str = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + rel);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_rules_into(raw: &str, set: &mut StylesheetSet, order: &mut u32) {
    let src = strip_comments(raw);
    let mut pos = 0;
    while pos < src.len() {
        let Some(open_rel) = src[pos..].find('{') else {
            break;
        };
        let open = pos + open_rel;
        let prelude = src[pos..open].trim();
        let Some(close) = find_matching_brace(&src, open) else {
            break;
        };
        let body = &src[open + 1..close];
        pos = close + 1;

        if prelude.is_empty() {
            continue;
        }

        if prelude.starts_with("@keyframes") {
            let name = prelude
                .trim_start_matches("@keyframes")
                .trim()
                .to_string();
            let stops = parse_keyframes_body(body);
            set.keyframes.insert(name, stops);
            continue;
        }
        if prelude.starts_with("@font-face") {
            let decls = parse_declarations(body);
            let mut fam = String::new();
            let mut wt = 400u16;
            let mut src_url = String::new();
            for d in decls {
                match d.prop.as_str() {
                    "font-family" => fam = d.value.trim_matches(|c| c == '"' || c == '\'').to_string(),
                    "font-weight" => wt = parse_font_weight(&d.value),
                    "src" => src_url = d.value,
                    _ => {}
                }
            }
            if !fam.is_empty() {
                set.font_faces.push(FontFaceRule {
                    family: fam,
                    weight: wt,
                    src: src_url,
                });
            }
            continue;
        }
        if prelude.starts_with("@media") || prelude.starts_with("@supports") {
            // Unwrap blocks naively (assume desktop 1920x1080 context)
            if !prelude.contains("prefers-reduced-motion: reduce") {
                parse_rules_into(body, set, order);
            }
            continue;
        }
        if prelude.starts_with('@') {
            continue;
        }

        let decls = parse_declarations(body);
        for sel in split_top_level(prelude, ',') {
            let sel = sel.trim();
            if sel.is_empty() {
                continue;
            }
            *order += 1;
            set.rules.push(CssRule {
                selector: sel.to_string(),
                specificity: compute_specificity(sel),
                order: *order,
                declarations: decls.clone(),
            });
        }
    }
}

fn parse_keyframes_body(body: &str) -> Vec<KeyframeStop> {
    let mut stops = Vec::new();
    let mut pos = 0;
    while pos < body.len() {
        let Some(open_rel) = body[pos..].find('{') else {
            break;
        };
        let open = pos + open_rel;
        let sel = body[pos..open].trim();
        let Some(close) = find_matching_brace(body, open) else {
            break;
        };
        let decls = parse_declarations(&body[open + 1..close]);
        pos = close + 1;
        for part in sel.split(',') {
            let p = part.trim();
            let prog = if p == "from" {
                0.0
            } else if p == "to" {
                1.0
            } else if let Some(n) = p.strip_suffix('%') {
                n.trim().parse::<f32>().unwrap_or(0.0) / 100.0
            } else {
                continue;
            };
            stops.push(KeyframeStop {
                progress: prog.clamp(0.0, 1.0),
                declarations: decls.clone(),
            });
        }
    }
    stops.sort_by(|a, b| a.progress.partial_cmp(&b.progress).unwrap_or(std::cmp::Ordering::Equal));
    stops
}

pub fn parse_declarations(body: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    for item in split_top_level(body, ';') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let Some(colon) = item.find(':') else {
            continue;
        };
        let prop = item[..colon].trim().to_ascii_lowercase();
        let mut val = item[colon + 1..].trim().to_string();
        let mut important = false;
        if let Some(stripped) = val.strip_suffix("!important") {
            important = true;
            val = stripped.trim().to_string();
        }
        if !prop.is_empty() && !val.is_empty() {
            out.push(Declaration { prop, value: val, important });
        }
    }
    out
}

pub fn split_top_level(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut paren = 0i32;
    let mut in_str: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = in_str {
            if ch == q {
                in_str = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_str = Some(ch),
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            c if c == sep && paren == 0 => {
                parts.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn compute_specificity(sel: &str) -> u32 {
    let mut ids = 0u32;
    let mut classes = 0u32;
    let mut tags = 0u32;
    let mut chars = sel.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '#' => {
                ids += 1;
                while chars.peek().is_some_and(|x| x.is_alphanumeric() || *x == '-' || *x == '_') {
                    chars.next();
                }
            }
            '.' | ':' => {
                if chars.peek() == Some(&':') {
                    chars.next();
                }
                classes += 1;
                while chars.peek().is_some_and(|x| x.is_alphanumeric() || *x == '-' || *x == '_') {
                    chars.next();
                }
            }
            '[' => {
                classes += 1;
                for x in chars.by_ref() {
                    if x == ']' {
                        break;
                    }
                }
            }
            '>' | '+' | '~' | ' ' | '\t' | '*' => {}
            x if x.is_ascii_alphabetic() => {
                tags += 1;
                while chars.peek().is_some_and(|y| y.is_alphanumeric() || *y == '-' || *y == '_') {
                    chars.next();
                }
            }
            _ => {}
        }
    }
    ids * 10_000 + classes * 100 + tags
}

#[derive(Debug, Default, Clone, Copy)]
pub struct InteractionState {
    pub hover: bool,
    pub active: bool,
    pub focus: bool,
    pub disabled: bool,
}

fn matches_selector(
    doc: &ParsedDocument,
    node_id: NodeId,
    selector: &str,
    states: &HashMap<NodeId, InteractionState>,
) -> bool {
    let sel = selector.trim();
    if sel.is_empty() {
        return false;
    }
    // Tokenize combinators: " " (descendant) and ">" (child)
    let mut tokens: Vec<(&str, bool)> = Vec::new(); // (compound, direct_child_of_prev)
    let mut cur_start = 0;
    let mut bracket = 0i32;
    let mut paren = 0i32;
    let mut pending_child = false;
    let bytes = sel.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'[' => bracket += 1,
            b']' => bracket = (bracket - 1).max(0),
            b'(' => paren += 1,
            b')' => paren = (paren - 1).max(0),
            b'>' if bracket == 0 && paren == 0 => {
                let part = sel[cur_start..i].trim();
                if !part.is_empty() {
                    tokens.push((part, pending_child));
                }
                pending_child = true;
                cur_start = i + 1;
            }
            b' ' | b'\t' | b'\n' if bracket == 0 && paren == 0 => {
                let part = sel[cur_start..i].trim();
                if !part.is_empty() {
                    tokens.push((part, pending_child));
                    pending_child = false;
                }
                cur_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = sel[cur_start..].trim();
    if !tail.is_empty() {
        tokens.push((tail, pending_child));
    }
    if tokens.is_empty() {
        return false;
    }

    let (last, mut want_parent_direct) = tokens.pop().unwrap();
    if !matches_compound(doc, node_id, last, states) {
        return false;
    }

    let mut cur_parent = doc.nodes[node_id].parent;
    while let Some((part, part_is_direct)) = tokens.pop() {
        if want_parent_direct {
            let Some(pid) = cur_parent else {
                return false;
            };
            if !matches_compound(doc, pid, part, states) {
                return false;
            }
            cur_parent = doc.nodes[pid].parent;
        } else {
            let mut found = false;
            let mut scan = cur_parent;
            while let Some(pid) = scan {
                if matches_compound(doc, pid, part, states) {
                    cur_parent = doc.nodes[pid].parent;
                    found = true;
                    break;
                }
                scan = doc.nodes[pid].parent;
            }
            if !found {
                return false;
            }
        }
        want_parent_direct = part_is_direct;
    }
    true
}

fn matches_compound(
    doc: &ParsedDocument,
    node_id: NodeId,
    comp: &str,
    states: &HashMap<NodeId, InteractionState>,
) -> bool {
    let node = &doc.nodes[node_id];
    let Some(tag) = node.tag() else {
        return false;
    };
    let st = states.get(&node_id).copied().unwrap_or_default();
    let is_disabled = st.disabled || node.attr("disabled").is_some();

    let mut rest = comp;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('*') {
            rest = after;
        } else if let Some(after) = rest.strip_prefix('#') {
            let end = after.find(|c: char| matches!(c, '.' | '#' | ':' | '[')).unwrap_or(after.len());
            let id_name = &after[..end];
            if node.id_attr() != Some(id_name) {
                return false;
            }
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(|c: char| matches!(c, '.' | '#' | ':' | '[')).unwrap_or(after.len());
            let cls = &after[..end];
            if !node.has_class(cls) {
                return false;
            }
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else {
                return false;
            };
            let expr = &after[..end];
            if let Some((k, v)) = expr.split_once('=') {
                let k = k.trim();
                let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                if node.attr(k) != Some(v) {
                    return false;
                }
            } else if node.attr(expr.trim()).is_none() {
                return false;
            }
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix(':') {
            if let Some(_after2) = after.strip_prefix(':') {
                // Skip pseudo-elements like ::before, ::placeholder
                return false;
            }
            let end = after.find(|c: char| matches!(c, '.' | '#' | ':' | '[')).unwrap_or(after.len());
            let pseudo = &after[..end];
            let ok = match pseudo {
                "hover" => st.hover && !is_disabled,
                "active" => st.active && !is_disabled,
                "focus" => st.focus,
                "disabled" => is_disabled,
                "root" => tag == "html" || tag == "body",
                "first-child" => is_nth_element_child(doc, node_id, true),
                "last-child" => is_nth_element_child(doc, node_id, false),
                _ => {
                    if let Some(inner) = pseudo.strip_prefix("not(").and_then(|s| s.strip_suffix(')')) {
                        !matches_compound(doc, node_id, inner.trim(), states)
                    } else {
                        false
                    }
                }
            };
            if !ok {
                return false;
            }
            rest = &after[end..];
        } else {
            let end = rest.find(|c: char| matches!(c, '.' | '#' | ':' | '[')).unwrap_or(rest.len());
            let name = &rest[..end];
            if !name.eq_ignore_ascii_case(tag) {
                return false;
            }
            rest = &rest[end..];
        }
    }
    true
}

fn is_nth_element_child(doc: &ParsedDocument, node_id: NodeId, first: bool) -> bool {
    let Some(pid) = doc.nodes[node_id].parent else {
        return true;
    };
    let siblings: Vec<NodeId> = doc.nodes[pid]
        .children
        .iter()
        .copied()
        .filter(|&id| doc.nodes[id].tag().is_some())
        .collect();
    if first {
        siblings.first() == Some(&node_id)
    } else {
        siblings.last() == Some(&node_id)
    }
}

pub fn resolve_style(
    doc: &ParsedDocument,
    node_id: NodeId,
    parent_style: &ComputedStyle,
    sheet: &StylesheetSet,
    states: &HashMap<NodeId, InteractionState>,
    vw: f32,
    vh: f32,
) -> ComputedStyle {
    let mut style = ComputedStyle::default();
    // Inherit typographic properties & CSS vars
    style.color = parent_style.color;
    style.font_family = parent_style.font_family.clone();
    style.font_size = parent_style.font_size;
    style.font_weight = parent_style.font_weight;
    style.line_height = parent_style.line_height;
    style.line_height_explicit = parent_style.line_height_explicit;
    style.letter_spacing = parent_style.letter_spacing;
    style.text_align = parent_style.text_align;
    style.white_space = parent_style.white_space;
    style.text_uppercase = parent_style.text_uppercase;
    style.visibility_hidden = parent_style.visibility_hidden;
    style.custom_vars = parent_style.custom_vars.clone();

    let node: &DomNode = &doc.nodes[node_id];
    if let Some(tag) = node.tag() {
        // Minimal UA defaults
        match tag {
            "span" | "em" | "i" | "small" | "label" => {
                style.display = DisplayMode::InlineBlock;
            }
            "button" => {
                style.display = DisplayMode::InlineFlex;
                style.align_items = AlignMode::Center;
                style.justify_content = JustifyMode::Center;
                style.cursor_pointer = true;
            }
            "input" | "textarea" => {
                style.display = DisplayMode::Flex;
                style.align_items = AlignMode::Center;
            }
            "h1" => {
                style.font_size = 28.0;
                style.font_weight = 700;
            }
            "h2" => {
                style.font_size = 22.0;
                style.font_weight = 600;
            }
            "h3" => {
                style.font_size = 18.0;
                style.font_weight = 600;
            }
            "strong" | "b" => {
                style.display = DisplayMode::InlineBlock;
                style.font_weight = 700;
            }
            _ => {}
        }
    }

    // Collect matching rules sorted by (important, specificity, order)
    let mut matched: Vec<(&Declaration, u8, u32, u32)> = Vec::new();
    for rule in &sheet.rules {
        if matches_selector(doc, node_id, &rule.selector, states) {
            for d in &rule.declarations {
                matched.push((d, if d.important { 2 } else { 0 }, rule.specificity, rule.order));
            }
        }
    }
    let inline_decls = node
        .attr("style")
        .map(parse_declarations)
        .unwrap_or_default();
    for (idx, d) in inline_decls.iter().enumerate() {
        matched.push((d, if d.important { 3 } else { 1 }, 1_000_000, idx as u32));
    }
    matched.sort_by_key(|&(_, imp, spec, ord)| (imp, spec, ord));

    // Pass 1: custom vars
    for (d, _, _, _) in &matched {
        if d.prop.starts_with("--") {
            style.custom_vars.insert(d.prop.clone(), d.value.clone());
        }
    }

    // Pass 2: apply declarations with var() & calc() resolution
    for (d, _, _, _) in matched {
        if d.prop.starts_with("--") {
            continue;
        }
        let val = resolve_vars(&d.value, &style.custom_vars, &sheet.root_vars, 0);
        apply_declaration(&mut style, &d.prop, &val, vw, vh);
    }

    if !style.line_height_explicit {
        style.line_height = style.font_size * 1.35;
    }

    style
}

fn resolve_vars(
    input: &str,
    local: &HashMap<String, String>,
    root: &HashMap<String, String>,
    depth: u8,
) -> String {
    if depth > 8 || !input.contains("var(") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find("var(") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 4..];
        let mut p = 1i32;
        let mut end = after.len();
        for (i, ch) in after.char_indices() {
            match ch {
                '(' => p += 1,
                ')' => {
                    p -= 1;
                    if p == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let inner = &after[..end];
        let parts = split_top_level(inner, ',');
        let var_name = parts[0].trim();
        let fallback = parts.get(1).map(|s| s.trim());
        let resolved = local
            .get(var_name)
            .or_else(|| root.get(var_name))
            .map(|s| s.as_str())
            .or(fallback)
            .unwrap_or("");
        out.push_str(&resolve_vars(resolved, local, root, depth + 1));
        rest = if end < after.len() { &after[end + 1..] } else { "" };
    }
    out.push_str(rest);
    out
}

pub fn apply_declaration(style: &mut ComputedStyle, prop: &str, val: &str, vw: f32, vh: f32) {
    let v = val.trim();
    match prop {
        "display" => {
            style.display = match v {
                "flex" => DisplayMode::Flex,
                "inline-flex" => DisplayMode::InlineFlex,
                "grid" | "inline-grid" => DisplayMode::Grid,
                "inline-block" | "inline" => DisplayMode::InlineBlock,
                "none" => DisplayMode::None,
                _ => DisplayMode::Block,
            };
        }
        "position" => {
            style.position = match v {
                "absolute" => PositionMode::Absolute,
                "fixed" => PositionMode::Fixed,
                _ => PositionMode::Relative,
            };
        }
        "top" => style.inset[0] = parse_length(v, vw, vh),
        "right" => style.inset[1] = parse_length(v, vw, vh),
        "bottom" => style.inset[2] = parse_length(v, vw, vh),
        "left" => style.inset[3] = parse_length(v, vw, vh),
        "inset" => {
            let p = parse_box_lengths(v, vw, vh);
            style.inset = p;
        }
        "width" => style.width = parse_length(v, vw, vh),
        "height" => style.height = parse_length(v, vw, vh),
        "min-width" => style.min_width = parse_length(v, vw, vh),
        "min-height" => style.min_height = parse_length(v, vw, vh),
        "max-width" => style.max_width = parse_length(v, vw, vh),
        "max-height" => style.max_height = parse_length(v, vw, vh),
        "aspect-ratio" => {
            if let Some((a, b)) = v.split_once('/') {
                if let (Ok(x), Ok(y)) = (a.trim().parse::<f32>(), b.trim().parse::<f32>()) {
                    if y > 0.0 {
                        style.aspect_ratio = Some(x / y);
                    }
                }
            } else if let Ok(r) = v.parse::<f32>() {
                style.aspect_ratio = Some(r);
            }
        }
        "flex-direction" => {
            style.flex_dir = match v {
                "column" => FlexDir::Column,
                "row-reverse" => FlexDir::RowReverse,
                "column-reverse" => FlexDir::ColumnReverse,
                _ => FlexDir::Row,
            };
        }
        "flex-wrap" => {
            style.flex_wrap = if v.starts_with("wrap") {
                FlexWrapMode::Wrap
            } else {
                FlexWrapMode::NoWrap
            };
        }
        "flex" => {
            let parts: Vec<&str> = v.split_whitespace().collect();
            if parts.len() == 1 {
                if parts[0] == "none" {
                    style.flex_grow = 0.0;
                    style.flex_shrink = 0.0;
                } else if parts[0] == "auto" {
                    style.flex_grow = 1.0;
                    style.flex_shrink = 1.0;
                } else if let Ok(g) = parts[0].parse::<f32>() {
                    style.flex_grow = g;
                    style.flex_shrink = 1.0;
                    style.flex_basis = LengthVal::Px(0.0);
                }
            } else {
                if let Some(g) = parts.first().and_then(|s| s.parse::<f32>().ok()) {
                    style.flex_grow = g;
                }
                if let Some(s) = parts.get(1).and_then(|s| s.parse::<f32>().ok()) {
                    style.flex_shrink = s;
                }
                if let Some(b) = parts.get(2) {
                    style.flex_basis = parse_length(b, vw, vh);
                }
            }
        }
        "flex-grow" => {
            if let Ok(g) = v.parse::<f32>() {
                style.flex_grow = g;
            }
        }
        "flex-shrink" => {
            if let Ok(s) = v.parse::<f32>() {
                style.flex_shrink = s;
            }
        }
        "flex-basis" => style.flex_basis = parse_length(v, vw, vh),
        "align-items" => style.align_items = parse_align(v),
        "align-self" => style.align_self = Some(parse_align(v)),
        "justify-content" => style.justify_content = parse_justify(v),
        "grid-template-columns" => {
            style.grid_cols = expand_grid_tracks(v);
        }
        "grid-template-rows" => {
            style.grid_rows = expand_grid_tracks(v);
        }
        "gap" => {
            let p: Vec<f32> = v.split_whitespace().map(|s| parse_px(s, vw, vh)).collect();
            if p.len() == 1 {
                style.gap = [p[0], p[0]];
            } else if p.len() >= 2 {
                style.gap = [p[0], p[1]];
            }
        }
        "row-gap" => style.gap[0] = parse_px(v, vw, vh),
        "column-gap" => style.gap[1] = parse_px(v, vw, vh),
        "padding" => {
            let b = parse_box_lengths(v, vw, vh);
            style.padding = [
                b[0].resolve(vw, vw, vh),
                b[1].resolve(vw, vw, vh),
                b[2].resolve(vw, vw, vh),
                b[3].resolve(vw, vw, vh),
            ];
        }
        "padding-top" => style.padding[0] = parse_px(v, vw, vh),
        "padding-right" => style.padding[1] = parse_px(v, vw, vh),
        "padding-bottom" => style.padding[2] = parse_px(v, vw, vh),
        "padding-left" => style.padding[3] = parse_px(v, vw, vh),
        "margin" => style.margin = parse_box_lengths(v, vw, vh),
        "margin-top" => style.margin[0] = parse_length(v, vw, vh),
        "margin-right" => style.margin[1] = parse_length(v, vw, vh),
        "margin-bottom" => style.margin[2] = parse_length(v, vw, vh),
        "margin-left" => style.margin[3] = parse_length(v, vw, vh),
        "overflow" => {
            let m = parse_overflow(v);
            style.overflow_x = m;
            style.overflow_y = m;
        }
        "overflow-x" => style.overflow_x = parse_overflow(v),
        "overflow-y" => style.overflow_y = parse_overflow(v),
        "z-index" => {
            if let Ok(z) = v.parse::<i32>() {
                style.z_index = z;
            }
        }
        "box-sizing" => style.box_sizing_border = v != "content-box",
        "background-color" => {
            if let Some(c) = parse_color(v) {
                style.bg_color = c;
            }
        }
        "background" | "background-image" => {
            if let Some(grad) = parse_gradient(v) {
                style.bg_image = grad;
            } else if let Some(url) = extract_url(v) {
                style.bg_image = BackgroundImage::Url(url);
            } else if let Some(c) = parse_color(v) {
                style.bg_color = c;
                if prop == "background" {
                    style.bg_image = BackgroundImage::None;
                }
            }
        }
        "border" => {
            if v == "none" || v == "0" {
                style.border = [
                    BorderSide::default(),
                    BorderSide::default(),
                    BorderSide::default(),
                    BorderSide::default(),
                ];
            } else {
                let side = parse_border_side(v, vw, vh);
                style.border = [side.clone(), side.clone(), side.clone(), side];
            }
        }
        "border-top" => style.border[0] = parse_border_side(v, vw, vh),
        "border-right" => style.border[1] = parse_border_side(v, vw, vh),
        "border-bottom" => style.border[2] = parse_border_side(v, vw, vh),
        "border-left" => style.border[3] = parse_border_side(v, vw, vh),
        "border-color" => {
            if let Some(c) = parse_color(v) {
                for b in &mut style.border {
                    b.color = c;
                }
            }
        }
        "border-width" => {
            let w = parse_px(v, vw, vh);
            for b in &mut style.border {
                b.width = w;
            }
        }
        "border-radius" => {
            let b = parse_box_lengths(v, vw, vh);
            style.border_radius = [
                b[0].resolve(100.0, vw, vh),
                b[1].resolve(100.0, vw, vh),
                b[2].resolve(100.0, vw, vh),
                b[3].resolve(100.0, vw, vh),
            ];
        }
        "border-top-left-radius" => style.border_radius[0] = parse_px(v, vw, vh),
        "border-top-right-radius" => style.border_radius[1] = parse_px(v, vw, vh),
        "border-bottom-right-radius" => style.border_radius[2] = parse_px(v, vw, vh),
        "border-bottom-left-radius" => style.border_radius[3] = parse_px(v, vw, vh),
        "box-shadow" => {
            style.box_shadows = if v == "none" {
                Vec::new()
            } else {
                parse_box_shadows(v, vw, vh)
            };
        }
        "opacity" => {
            if let Ok(o) = v.parse::<f32>() {
                style.opacity = o.clamp(0.0, 1.0);
            }
        }
        "backdrop-filter" | "-webkit-backdrop-filter" => {
            style.backdrop = parse_backdrop_filter(v);
        }
        "--frosted-noise" => {
            if let Ok(n) = v.parse::<f32>() {
                style.frosted_noise = n.clamp(0.0, 0.25);
            }
        }
        "transform" => style.transform = parse_transform(v),
        "pointer-events" => style.pointer_events_none = v == "none",
        "cursor" => style.cursor_pointer = v == "pointer",
        "visibility" => style.visibility_hidden = v == "hidden",
        "color" => {
            if let Some(c) = parse_color(v) {
                style.color = c;
            }
        }
        "font-family" => {
            if let Some(first) = v.split(',').next() {
                style.font_family = first.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
            }
        }
        "font-size" => {
            let px = parse_px(v, vw, vh);
            if px > 0.0 {
                style.font_size = px;
            }
        }
        "font-weight" => style.font_weight = parse_font_weight(v),
        "line-height" => {
            if v == "normal" {
                style.line_height_explicit = false;
            } else if v.ends_with("px") {
                style.line_height = parse_px(v, vw, vh);
                style.line_height_explicit = true;
            } else if let Some(p) = v.strip_suffix('%') {
                if let Ok(n) = p.parse::<f32>() {
                    style.line_height = style.font_size * (n / 100.0);
                    style.line_height_explicit = true;
                }
            } else if let Ok(mult) = v.parse::<f32>() {
                style.line_height = style.font_size * mult;
                style.line_height_explicit = true;
            }
        }
        "letter-spacing" => style.letter_spacing = parse_px(v, vw, vh),
        "text-align" => {
            style.text_align = match v {
                "center" => TextAlignMode::Center,
                "right" | "end" => TextAlignMode::Right,
                _ => TextAlignMode::Left,
            };
        }
        "white-space" => {
            style.white_space = match v {
                "nowrap" => WhiteSpaceMode::NoWrap,
                "pre" | "pre-wrap" => WhiteSpaceMode::PreWrap,
                _ => WhiteSpaceMode::Normal,
            };
        }
        "text-overflow" => style.text_overflow_ellipsis = v == "ellipsis",
        "text-transform" => style.text_uppercase = v == "uppercase",
        "transition" => style.transition = parse_transition(v),
        "animation" => parse_animation(v, style),
        "animation-name" => style.animation_name = if v == "none" { None } else { Some(v.to_string()) },
        "animation-duration" => style.animation_duration_ms = parse_time_ms(v),
        "animation-iteration-count" => style.animation_infinite = v.trim() == "infinite",
        _ => {}
    }
}

fn parse_align(v: &str) -> AlignMode {
    match v {
        "center" => AlignMode::Center,
        "flex-start" | "start" => AlignMode::FlexStart,
        "flex-end" | "end" => AlignMode::FlexEnd,
        "baseline" => AlignMode::Baseline,
        _ => AlignMode::Stretch,
    }
}

fn parse_justify(v: &str) -> JustifyMode {
    match v {
        "center" => JustifyMode::Center,
        "flex-end" | "end" => JustifyMode::FlexEnd,
        "space-between" => JustifyMode::SpaceBetween,
        "space-around" => JustifyMode::SpaceAround,
        "space-evenly" => JustifyMode::SpaceEvenly,
        _ => JustifyMode::FlexStart,
    }
}

fn parse_overflow(v: &str) -> OverflowMode {
    match v {
        "hidden" | "clip" => OverflowMode::Hidden,
        "auto" => OverflowMode::Auto,
        "scroll" => OverflowMode::Scroll,
        _ => OverflowMode::Visible,
    }
}

fn parse_font_weight(v: &str) -> u16 {
    match v {
        "normal" => 400,
        "medium" => 500,
        "semibold" => 600,
        "bold" => 700,
        _ => v.parse::<u16>().unwrap_or(400).clamp(100, 900),
    }
}

pub fn parse_length(v: &str, vw: f32, vh: f32) -> LengthVal {
    let s = v.trim();
    if s == "auto" || s == "none" || s == "fit-content" {
        return LengthVal::Auto;
    }
    if let Some(inner) = s.strip_prefix("calc(").and_then(|x| x.strip_suffix(')')) {
        return parse_calc(inner, vw, vh);
    }
    if let Some(n) = s.strip_suffix("px") {
        return LengthVal::Px(n.trim().parse().unwrap_or(0.0));
    }
    if let Some(n) = s.strip_suffix("rem") {
        return LengthVal::Px(n.trim().parse::<f32>().unwrap_or(0.0) * 16.0);
    }
    if let Some(n) = s.strip_suffix("em") {
        return LengthVal::Px(n.trim().parse::<f32>().unwrap_or(0.0) * 14.0);
    }
    if let Some(n) = s.strip_suffix('%') {
        return LengthVal::Percent(n.trim().parse().unwrap_or(0.0));
    }
    if let Some(n) = s.strip_suffix("vw") {
        return LengthVal::Vw(n.trim().parse().unwrap_or(0.0));
    }
    if let Some(n) = s.strip_suffix("vh") {
        return LengthVal::Vh(n.trim().parse().unwrap_or(0.0));
    }
    if let Ok(n) = s.parse::<f32>() {
        return LengthVal::Px(n);
    }
    LengthVal::Auto
}

fn parse_calc(expr: &str, vw: f32, vh: f32) -> LengthVal {
    // Simple additive calc() evaluator (supports px, rem, vw, vh)
    let mut total = 0.0f32;
    let mut sign = 1.0f32;
    for tok in expr.split_whitespace() {
        if tok == "+" {
            sign = 1.0;
        } else if tok == "-" {
            sign = -1.0;
        } else {
            let lv = parse_length(tok, vw, vh);
            total += sign * lv.resolve(0.0, vw, vh);
        }
    }
    LengthVal::Px(total)
}

fn parse_px(v: &str, vw: f32, vh: f32) -> f32 {
    parse_length(v, vw, vh).resolve(100.0, vw, vh)
}

fn parse_box_lengths(v: &str, vw: f32, vh: f32) -> [LengthVal; 4] {
    let p: Vec<LengthVal> = v.split_whitespace().map(|s| parse_length(s, vw, vh)).collect();
    match p.len() {
        1 => [p[0], p[0], p[0], p[0]],
        2 => [p[0], p[1], p[0], p[1]],
        3 => [p[0], p[1], p[2], p[1]],
        4.. => [p[0], p[1], p[2], p[3]],
        _ => [LengthVal::Px(0.0); 4],
    }
}

fn expand_grid_tracks(v: &str) -> Vec<String> {
    if let Some(inner) = v.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
        if let Some((cnt_s, track)) = inner.split_once(',') {
            if let Ok(cnt) = cnt_s.trim().parse::<usize>() {
                return vec![track.trim().to_string(); cnt.min(24)];
            }
        }
    }
    v.split_whitespace().map(|s| s.to_string()).collect()
}

pub fn parse_color(v: &str) -> Option<Color> {
    let s = v.trim().to_ascii_lowercase();
    if s == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    if s == "white" {
        return Some(Color::WHITE);
    }
    if s == "black" {
        return Some(Color::BLACK);
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let normalized = inner.replace('/', " ");
        let nums: Vec<&str> = normalized
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .collect();
        if nums.len() >= 3 {
            let r = parse_color_chan(nums[0], 255.0)?;
            let g = parse_color_chan(nums[1], 255.0)?;
            let b = parse_color_chan(nums[2], 255.0)?;
            let a = nums
                .get(3)
                .and_then(|x| parse_color_chan(x, 1.0))
                .unwrap_or(1.0);
            return Some(Color { r, g, b, a });
        }
    }
    if let Some(inner) = s
        .strip_prefix("hsla(")
        .or_else(|| s.strip_prefix("hsl("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let normalized = inner.replace('/', " ");
        let nums: Vec<&str> = normalized
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .collect();
        if nums.len() >= 3 {
            let h = nums[0].trim_end_matches("deg").parse::<f32>().ok()? / 360.0;
            let sat = nums[1].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
            let lit = nums[2].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
            let a = nums
                .get(3)
                .and_then(|x| parse_color_chan(x, 1.0))
                .unwrap_or(1.0);
            let (r, g, b) = hsl_to_rgb(h.rem_euclid(1.0), sat.clamp(0.0, 1.0), lit.clamp(0.0, 1.0));
            return Some(Color { r, g, b, a });
        }
    }
    None
}

fn parse_color_chan(s: &str, scale: f32) -> Option<f32> {
    if let Some(p) = s.strip_suffix('%') {
        Some((p.parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some((s.parse::<f32>().ok()? / scale).clamp(0.0, 1.0))
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f32| {
        if t < 0.0 { t += 1.0; }
        if t > 1.0 { t -= 1.0; }
        if t < 1.0 / 6.0 { return p + (q - p) * 6.0 * t; }
        if t < 0.5 { return q; }
        if t < 2.0 / 3.0 { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
        p
    };
    (hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0))
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let h = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f32 / 255.0);
    match hex.len() {
        3 => {
            let b = hex.as_bytes();
            let dup = |c: u8| {
                let s = [c, c];
                std::str::from_utf8(&s).ok().and_then(h)
            };
            Some(Color { r: dup(b[0])?, g: dup(b[1])?, b: dup(b[2])?, a: 1.0 })
        }
        4 => {
            let b = hex.as_bytes();
            let dup = |c: u8| {
                let s = [c, c];
                std::str::from_utf8(&s).ok().and_then(h)
            };
            Some(Color { r: dup(b[0])?, g: dup(b[1])?, b: dup(b[2])?, a: dup(b[3])? })
        }
        6 => Some(Color { r: h(&hex[0..2])?, g: h(&hex[2..4])?, b: h(&hex[4..6])?, a: 1.0 }),
        8 => Some(Color { r: h(&hex[0..2])?, g: h(&hex[2..4])?, b: h(&hex[4..6])?, a: h(&hex[6..8])? }),
        _ => None,
    }
}

fn parse_gradient(v: &str) -> Option<BackgroundImage> {
    if let Some(idx) = v.find("linear-gradient(") {
        let inner = extract_paren_body(&v[idx + 16..])?;
        let parts = split_top_level(inner, ',');
        if parts.len() < 2 {
            return None;
        }
        let mut angle = 180.0f32;
        let mut start_idx = 0;
        let first = parts[0].trim();
        if let Some(deg) = first.strip_suffix("deg") {
            if let Ok(a) = deg.trim().parse::<f32>() {
                angle = a;
                start_idx = 1;
            }
        } else if first.starts_with("to ") {
            angle = match first {
                "to right" => 90.0,
                "to left" => 270.0,
                "to top" => 0.0,
                "to bottom right" | "to right bottom" => 135.0,
                "to top right" | "to right top" => 45.0,
                _ => 180.0,
            };
            start_idx = 1;
        }
        let stops = parse_gradient_stops(&parts[start_idx..]);
        if !stops.is_empty() {
            return Some(BackgroundImage::LinearGradient { angle_deg: angle, stops });
        }
    }
    if let Some(idx) = v.find("radial-gradient(") {
        let inner = extract_paren_body(&v[idx + 16..])?;
        let parts = split_top_level(inner, ',');
        let start_idx = if parts.first().is_some_and(|p| parse_color(p.split_whitespace().next().unwrap_or("")).is_none()) {
            1
        } else {
            0
        };
        let stops = parse_gradient_stops(&parts[start_idx..]);
        if !stops.is_empty() {
            return Some(BackgroundImage::RadialGradient { stops });
        }
    }
    None
}

fn parse_gradient_stops(parts: &[&str]) -> Vec<GradientStop> {
    let mut stops = Vec::new();
    let total = parts.len();
    for (i, p) in parts.iter().enumerate() {
        let t = p.trim();
        // Color may contain parens (rgba(...))
        let (col_str, pos_opt) = if let Some(last_sp) = t.rfind(' ') {
            let tail = &t[last_sp + 1..];
            if tail.ends_with('%') && !tail.contains(')') {
                (&t[..last_sp], tail.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()).map(|x| x / 100.0))
            } else {
                (t, None)
            }
        } else {
            (t, None)
        };
        if let Some(c) = parse_color(col_str) {
            let pos = pos_opt.unwrap_or_else(|| if total <= 1 { 0.0 } else { i as f32 / (total - 1) as f32 });
            stops.push(GradientStop { color: c, pos: pos.clamp(0.0, 1.0) });
        }
    }
    stops
}

fn extract_paren_body(s: &str) -> Option<&str> {
    let mut depth = 1i32;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[..i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_url(v: &str) -> Option<String> {
    let idx = v.find("url(")?;
    let inner = extract_paren_body(&v[idx + 4..])?;
    Some(inner.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
}

fn parse_border_side(v: &str, vw: f32, vh: f32) -> BorderSide {
    let mut side = BorderSide::default();
    for tok in split_ws_paren(v) {
        if tok == "solid" || tok == "dashed" || tok == "dotted" || tok == "none" {
            continue;
        }
        if let Some(c) = parse_color(tok) {
            side.color = c;
        } else {
            let w = parse_px(tok, vw, vh);
            if w > 0.0 {
                side.width = w;
            }
        }
    }
    side
}

fn split_ws_paren(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut p = 0i32;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => {
                if start.is_none() { start = Some(i); }
                p += 1;
            }
            ')' => p = (p - 1).max(0),
            c if c.is_whitespace() && p == 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
            }
            _ => {
                if start.is_none() { start = Some(i); }
            }
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

fn parse_box_shadows(v: &str, vw: f32, vh: f32) -> Vec<BoxShadow> {
    let mut out = Vec::new();
    for item in split_top_level(v, ',') {
        let mut sh = BoxShadow {
            x: 0.0,
            y: 0.0,
            blur: 0.0,
            spread: 0.0,
            color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.35 },
            inset: false,
        };
        let mut nums = Vec::new();
        for tok in split_ws_paren(item.trim()) {
            if tok == "inset" {
                sh.inset = true;
            } else if let Some(c) = parse_color(tok) {
                sh.color = c;
            } else {
                nums.push(parse_px(tok, vw, vh));
            }
        }
        if let Some(&x) = nums.first() { sh.x = x; }
        if let Some(&y) = nums.get(1) { sh.y = y; }
        if let Some(&b) = nums.get(2) { sh.blur = b.max(0.0); }
        if let Some(&sp) = nums.get(3) { sh.spread = sp; }
        out.push(sh);
    }
    out
}

fn parse_backdrop_filter(v: &str) -> Option<BackdropFilter> {
    if v == "none" {
        return None;
    }
    let mut bf = BackdropFilter { blur_px: 0.0, saturate: 1.0, brightness: 1.0 };
    if let Some(idx) = v.find("blur(") {
        if let Some(inner) = extract_paren_body(&v[idx + 5..]) {
            bf.blur_px = parse_px(inner.trim(), 1920.0, 1080.0).max(0.0);
        }
    }
    if let Some(idx) = v.find("saturate(") {
        if let Some(inner) = extract_paren_body(&v[idx + 9..]) {
            let s = inner.trim();
            bf.saturate = if let Some(p) = s.strip_suffix('%') {
                p.parse::<f32>().unwrap_or(100.0) / 100.0
            } else {
                s.parse::<f32>().unwrap_or(1.0)
            };
        }
    }
    if let Some(idx) = v.find("brightness(") {
        if let Some(inner) = extract_paren_body(&v[idx + 11..]) {
            let s = inner.trim();
            bf.brightness = if let Some(p) = s.strip_suffix('%') {
                p.parse::<f32>().unwrap_or(100.0) / 100.0
            } else {
                s.parse::<f32>().unwrap_or(1.0)
            };
        }
    }
    if bf.blur_px > 0.0 {
        Some(bf)
    } else {
        None
    }
}

fn parse_transform(v: &str) -> Transform2D {
    let mut t = Transform2D::default();
    if v == "none" {
        return t;
    }
    if let Some(idx) = v.find("translateX(") {
        if let Some(i) = extract_paren_body(&v[idx + 11..]) {
            t.translate_x = parse_px(i.trim(), 1920.0, 1080.0);
        }
    }
    if let Some(idx) = v.find("translateY(") {
        if let Some(i) = extract_paren_body(&v[idx + 11..]) {
            t.translate_y = parse_px(i.trim(), 1920.0, 1080.0);
        }
    }
    if let Some(idx) = v.find("translate(") {
        if let Some(i) = extract_paren_body(&v[idx + 10..]) {
            let p = split_top_level(i, ',');
            if let Some(x) = p.first() { t.translate_x = parse_px(x.trim(), 1920.0, 1080.0); }
            if let Some(y) = p.get(1) { t.translate_y = parse_px(y.trim(), 1920.0, 1080.0); }
        }
    }
    if let Some(idx) = v.find("scale(") {
        if let Some(i) = extract_paren_body(&v[idx + 6..]) {
            let p = split_top_level(i, ',');
            if let Some(sx) = p.first().and_then(|s| s.trim().parse::<f32>().ok()) {
                t.scale_x = sx;
                t.scale_y = p.get(1).and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(sx);
            }
        }
    }
    if let Some(idx) = v.find("rotate(") {
        if let Some(i) = extract_paren_body(&v[idx + 7..]) {
            t.rotate_deg = i.trim().trim_end_matches("deg").parse().unwrap_or(0.0);
        }
    }
    t
}

fn parse_time_ms(v: &str) -> f32 {
    let s = v.trim();
    if let Some(ms) = s.strip_suffix("ms") {
        ms.trim().parse().unwrap_or(0.0)
    } else if let Some(sec) = s.strip_suffix('s') {
        sec.trim().parse::<f32>().unwrap_or(0.0) * 1000.0
    } else {
        0.0
    }
}

fn parse_transition(v: &str) -> Option<TransitionSpec> {
    if v == "none" {
        return None;
    }
    let first = split_top_level(v, ',')[0].trim();
    let mut dur = 180.0f32;
    let mut delay = 0.0f32;
    let mut spring_s = None;
    let mut spring_d = None;
    let mut bezier = [0.22, 1.0, 0.36, 1.0];
    let mut times_seen = 0;

    for tok in split_ws_paren(first) {
        if tok.ends_with("ms") || (tok.ends_with('s') && tok.as_bytes()[0].is_ascii_digit()) {
            let t = parse_time_ms(tok);
            if times_seen == 0 { dur = t; } else { delay = t; }
            times_seen += 1;
        } else if let Some(inner) = tok.strip_prefix("spring(").and_then(|x| x.strip_suffix(')')) {
            let p = split_top_level(inner, ',');
            spring_s = p.first().and_then(|x| x.trim().parse().ok());
            spring_d = p.get(1).and_then(|x| x.trim().parse().ok());
        } else if let Some(inner) = tok.strip_prefix("cubic-bezier(").and_then(|x| x.strip_suffix(')')) {
            let p: Vec<f32> = split_top_level(inner, ',').iter().filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() == 4 {
                bezier = [p[0], p[1], p[2], p[3]];
            }
        }
    }
    Some(TransitionSpec {
        duration_ms: dur,
        delay_ms: delay,
        spring_stiffness: spring_s,
        spring_damping: spring_d,
        bezier,
    })
}

fn parse_animation(v: &str, style: &mut ComputedStyle) {
    if v == "none" {
        style.animation_name = None;
        return;
    }
    for tok in split_ws_paren(v) {
        if tok.ends_with("ms") || (tok.ends_with('s') && tok.as_bytes()[0].is_ascii_digit()) {
            if style.animation_duration_ms == 0.0 {
                style.animation_duration_ms = parse_time_ms(tok);
            }
        } else if tok == "infinite" {
            style.animation_infinite = true;
        } else if matches!(tok, "ease" | "ease-in" | "ease-out" | "ease-in-out" | "linear" | "forwards" | "backwards" | "both" | "alternate")
            || tok.starts_with("cubic-bezier(")
            || tok.starts_with("spring(")
        {
            continue;
        } else {
            style.animation_name = Some(tok.to_string());
        }
    }
}
