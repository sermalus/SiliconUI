use crate::css::StylesheetSet;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub severity: &'static str, // "warning" | "error"
    pub code: &'static str,
    pub message: String,
}

const SUPPORTED_PROPS: &[&str] = &[
    "display", "position", "top", "right", "bottom", "left", "inset",
    "width", "height", "min-width", "min-height", "max-width", "max-height",
    "aspect-ratio", "flex", "flex-direction", "flex-wrap", "flex-grow", "flex-shrink",
    "flex-basis", "align-items", "align-self", "justify-content",
    "grid-template-columns", "grid-template-rows", "gap", "row-gap", "column-gap",
    "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
    "margin", "margin-top", "margin-right", "margin-bottom", "margin-left",
    "overflow", "overflow-x", "overflow-y", "z-index", "box-sizing",
    "background", "background-color", "background-image",
    "border", "border-top", "border-right", "border-bottom", "border-left",
    "border-color", "border-width", "border-style",
    "border-radius", "border-top-left-radius", "border-top-right-radius",
    "border-bottom-right-radius", "border-bottom-left-radius",
    "box-shadow", "opacity", "backdrop-filter", "-webkit-backdrop-filter",
    "transform", "pointer-events", "cursor", "visibility",
    "color", "font-family", "font-size", "font-weight", "line-height",
    "letter-spacing", "text-align", "white-space", "text-overflow", "text-transform",
    "transition", "animation", "animation-name", "animation-duration",
    "user-select", "-webkit-user-select", "outline", "resize",
    "scrollbar-width", "scrollbar-color",
];

pub fn validate_stylesheet(sheet: &StylesheetSet) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for rule in &sheet.rules {
        for d in &rule.declarations {
            if d.prop.starts_with("--") {
                continue;
            }
            if !SUPPORTED_PROPS.contains(&d.prop.as_str()) && seen.insert(d.prop.clone()) {
                diags.push(Diagnostic {
                    severity: "warning",
                    code: "unsupported-css-prop",
                    message: format!("CSS property '{}' is ignored by SiliconUI", d.prop),
                });
            }
            if d.value.contains("http://") || d.value.contains("https://") {
                if seen.insert(format!("ext:{}", d.value)) {
                    diags.push(Diagnostic {
                        severity: "error",
                        code: "external-url",
                        message: format!(
                            "External URL '{}' will not load inside GMod; use local fonts/assets",
                            d.value
                        ),
                    });
                }
            }
        }
    }
    diags
}
