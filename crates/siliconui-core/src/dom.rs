use html5ever::parse_document;
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::HashMap;

pub type NodeId = usize;

#[derive(Debug, Clone)]
pub enum NodeKind {
    Document,
    Element {
        tag: String,
        attrs: HashMap<String, String>,
        raw_svg: Option<String>,
    },
    Text(String),
}

#[derive(Debug, Clone)]
pub struct DomNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: NodeKind,
}

impl DomNode {
    pub fn tag(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Element { tag, .. } => Some(tag.as_str()),
            _ => None,
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        match &self.kind {
            NodeKind::Element { attrs, .. } => attrs.get(name).map(|s| s.as_str()),
            _ => None,
        }
    }

    pub fn id_attr(&self) -> Option<&str> {
        self.attr("id")
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class")
            .unwrap_or("")
            .split_whitespace()
    }

    pub fn has_class(&self, cls: &str) -> bool {
        self.classes().any(|c| c == cls)
    }

    pub fn text_content(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Text(t) => Some(t.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub nodes: Vec<DomNode>,
    pub root: NodeId,
    pub body: Option<NodeId>,
    pub stylesheets: Vec<String>,
    pub font_links: Vec<String>,
}

impl ParsedDocument {
    pub fn parse(html: &str) -> Self {
        let dom = parse_document(RcDom::default(), Default::default())
            .from_utf8()
            .read_from(&mut html.as_bytes())
            .unwrap_or_else(|_| RcDom::default());

        let mut out = Self {
            nodes: Vec::new(),
            root: 0,
            body: None,
            stylesheets: Vec::new(),
            font_links: Vec::new(),
        };
        let root_id = out.alloc(None, NodeKind::Document);
        out.root = root_id;
        out.walk_rcdom(&dom.document, root_id, false);
        // Find <body> or fallback to root
        out.body = out.find_first_tag(root_id, "body");
        out
    }

    pub fn alloc(&mut self, parent: Option<NodeId>, kind: NodeKind) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(DomNode {
            id,
            parent,
            children: Vec::new(),
            kind,
        });
        if let Some(p) = parent {
            self.nodes[p].children.push(id);
        }
        id
    }

    pub fn find_first_tag(&self, start: NodeId, tag: &str) -> Option<NodeId> {
        let node = self.nodes.get(start)?;
        if node.tag() == Some(tag) {
            return Some(start);
        }
        for &ch in &node.children {
            if let Some(found) = self.find_first_tag(ch, tag) {
                return Some(found);
            }
        }
        None
    }

    pub fn collect_text(&self, id: NodeId) -> String {
        let mut s = String::new();
        self.collect_text_inner(id, &mut s);
        s
    }

    fn collect_text_inner(&self, id: NodeId, out: &mut String) {
        let Some(n) = self.nodes.get(id) else {
            return;
        };
        match &n.kind {
            NodeKind::Text(t) => out.push_str(t),
            NodeKind::Element { tag, .. } if tag == "style" || tag == "script" || tag == "svg" => {}
            _ => {
                for &c in &n.children {
                    self.collect_text_inner(c, out);
                }
            }
        }
    }

    fn walk_rcdom(&mut self, handle: &Handle, parent_id: NodeId, in_head: bool) {
        for child in handle.children.borrow().iter() {
            match &child.data {
                NodeData::Element { name, attrs, .. } => {
                    let tag = name.local.as_ref().to_ascii_lowercase();
                    let mut attr_map = HashMap::new();
                    for a in attrs.borrow().iter() {
                        attr_map.insert(
                            a.name.local.as_ref().to_ascii_lowercase(),
                            a.value.to_string(),
                        );
                    }

                    // Extract inline <style>
                    if tag == "style" {
                        let css = collect_rcdom_text(child);
                        if !css.trim().is_empty() {
                            self.stylesheets.push(css);
                        }
                        continue;
                    }
                    // Ignore <script> (including <script data-preview>)
                    if tag == "script" {
                        continue;
                    }
                    if tag == "link" {
                        if let Some(href) = attr_map.get("href") {
                            if attr_map.get("rel").map(|s| s.eq_ignore_ascii_case("stylesheet")).unwrap_or(false) {
                                self.font_links.push(href.clone());
                            }
                        }
                        continue;
                    }
                    if tag == "title" || tag == "meta" || tag == "head" {
                        if tag == "head" {
                            self.walk_rcdom(child, parent_id, true);
                        }
                        continue;
                    }
                    if in_head {
                        continue;
                    }

                    // Preserve inline <svg> as raw XML for resvg
                    if tag == "svg" {
                        let raw = serialize_rcdom_element(child, &tag, &attr_map);
                        self.alloc(
                            Some(parent_id),
                            NodeKind::Element {
                                tag,
                                attrs: attr_map,
                                raw_svg: Some(raw),
                            },
                        );
                        continue;
                    }

                    let id = self.alloc(
                        Some(parent_id),
                        NodeKind::Element {
                            tag,
                            attrs: attr_map,
                            raw_svg: None,
                        },
                    );
                    self.walk_rcdom(child, id, false);
                }
                NodeData::Text { contents } => {
                    if in_head {
                        continue;
                    }
                    let text = contents.borrow().to_string();
                    if !text.is_empty() {
                        // Collapse pure inter-element whitespace later during layout
                        self.alloc(Some(parent_id), NodeKind::Text(text));
                    }
                }
                _ => {}
            }
        }
    }
}

fn collect_rcdom_text(handle: &Handle) -> String {
    let mut out = String::new();
    for ch in handle.children.borrow().iter() {
        if let NodeData::Text { contents } = &ch.data {
            out.push_str(&contents.borrow());
        }
    }
    out
}

fn escape_xml_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn svg_attr_name(k: &str) -> &str {
    match k {
        "viewbox" => "viewBox",
        "preserveaspectratio" => "preserveAspectRatio",
        "clippath" => "clipPath",
        "clippathunits" => "clipPathUnits",
        "clip-rule" => "clip-rule",
        "fill-rule" => "fill-rule",
        "strokewidth" => "strokeWidth",
        "strokelinecap" => "strokeLinecap",
        "strokelinejoin" => "strokeLinejoin",
        "gradientunits" => "gradientUnits",
        "gradienttransform" => "gradientTransform",
        "spreadmethod" => "spreadMethod",
        "patternunits" => "patternUnits",
        "patterntransform" => "patternTransform",
        "maskunits" => "maskUnits",
        "textlength" => "textLength",
        "lengthadjust" => "lengthAdjust",
        "stddeviation" => "stdDeviation",
        "basefrequency" => "baseFrequency",
        "numoctaves" => "numOctaves",
        _ => k,
    }
}

fn serialize_rcdom_element(
    handle: &Handle,
    tag: &str,
    attrs: &HashMap<String, String>,
) -> String {
    let mut s = String::new();
    s.push('<');
    s.push_str(tag);
    if tag == "svg" && !attrs.contains_key("xmlns") {
        s.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
    }
    for (k, v) in attrs {
        s.push(' ');
        s.push_str(svg_attr_name(k));
        s.push_str("=\"");
        s.push_str(&escape_xml_attr(v));
        s.push('"');
    }
    let children = handle.children.borrow();
    if children.is_empty() {
        s.push_str("/>");
        return s;
    }
    s.push('>');
    for ch in children.iter() {
        match &ch.data {
            NodeData::Element { name, attrs, .. } => {
                let ctag = name.local.as_ref().to_string();
                let mut cmap = HashMap::new();
                for a in attrs.borrow().iter() {
                    cmap.insert(a.name.local.as_ref().to_string(), a.value.to_string());
                }
                s.push_str(&serialize_rcdom_element(ch, &ctag, &cmap));
            }
            NodeData::Text { contents } => {
                s.push_str(&escape_xml_attr(&contents.borrow()));
            }
            _ => {}
        }
    }
    s.push_str("</");
    s.push_str(tag);
    s.push('>');
    s
}

/// Remove preview-only CSS/HTML helpers or validate tags if needed.
pub fn is_void_tag(tag: &str) -> bool {
    matches!(tag, "input" | "img" | "br" | "hr" | "meta" | "link")
}
