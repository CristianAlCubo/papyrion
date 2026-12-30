//! Pure-Rust static SVG renderer for native Excalidraw JSON boards.
//!
//! Supports `rectangle`, `ellipse`, `diamond`, `line`, `arrow`, `freedraw`,
//! and `text` elements, preserving stroke/background colors, opacity, rough
//! styling hints, and computing a tight `viewBox` with padding.

use papyrion_core::DomainError;
use serde::Deserialize;
use serde_json::Value;

fn default_stroke_color() -> String {
    "#1e1e1e".to_string()
}

fn default_background_color() -> String {
    "transparent".to_string()
}

fn default_stroke_width() -> f64 {
    2.0
}

fn default_stroke_style() -> String {
    "solid".to_string()
}

fn default_roughness() -> f64 {
    1.0
}

fn default_opacity() -> f64 {
    100.0
}

fn default_font_size() -> f64 {
    20.0
}

fn default_font_family() -> u8 {
    1
}

fn default_text_align() -> String {
    "left".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawElement {
    #[serde(rename = "type")]
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    angle: f64,
    stroke_color: String,
    background_color: String,
    stroke_width: f64,
    stroke_style: String,
    roughness: f64,
    opacity: f64,
    is_deleted: bool,
    #[serde(default)]
    points: Vec<Value>,
    #[serde(default)]
    text: String,
    font_size: f64,
    #[serde(default)]
    font_family: u8,
    text_align: String,
    #[serde(default)]
    roundness: Option<Value>,
}

impl Default for RawElement {
    fn default() -> Self {
        Self {
            kind: String::new(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            angle: 0.0,
            stroke_color: default_stroke_color(),
            background_color: default_background_color(),
            stroke_width: default_stroke_width(),
            stroke_style: default_stroke_style(),
            roughness: default_roughness(),
            opacity: default_opacity(),
            is_deleted: false,
            points: Vec::new(),
            text: String::new(),
            font_size: default_font_size(),
            font_family: default_font_family(),
            text_align: default_text_align(),
            roundness: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RawAppState {
    view_background_color: String,
}

impl Default for RawAppState {
    fn default() -> Self {
        Self {
            view_background_color: "#FAF7F0".to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawBoard {
    elements: Vec<RawElement>,
    #[serde(rename = "appState")]
    app_state: RawAppState,
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    if v.fract().abs() < 1e-6 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn parsed_points(element: &RawElement) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for value in &element.points {
        if let Some(arr) = value.as_array() {
            let x = arr.first().and_then(Value::as_f64);
            let y = arr.get(1).and_then(Value::as_f64);
            if let (Some(x), Some(y)) = (x, y) {
                points.push((x, y));
            }
        } else if let Some(obj) = value.as_object() {
            let x = obj.get("x").and_then(Value::as_f64);
            let y = obj.get("y").and_then(Value::as_f64);
            if let (Some(x), Some(y)) = (x, y) {
                points.push((x, y));
            }
        }
    }
    points
}

fn element_bounds(element: &RawElement) -> (f64, f64, f64, f64) {
    let kind = element.kind.as_str();
    if matches!(kind, "line" | "arrow" | "freedraw") {
        let points = parsed_points(element);
        if !points.is_empty() {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for (px, py) in points {
                let ax = element.x + px;
                let ay = element.y + py;
                min_x = min_x.min(ax);
                min_y = min_y.min(ay);
                max_x = max_x.max(ax);
                max_y = max_y.max(ay);
            }
            let stroke_pad = element.stroke_width.max(1.0) / 2.0;
            return (
                min_x - stroke_pad,
                min_y - stroke_pad,
                max_x + stroke_pad,
                max_y + stroke_pad,
            );
        }
    }
    let (w, h) = if kind == "text" {
        let est_w = element
            .text
            .lines()
            .map(|l| l.chars().count() as f64)
            .fold(0.0, f64::max)
            * element.font_size.max(1.0)
            * 0.6;
        let est_h = element.text.lines().count().max(1) as f64 * element.font_size.max(1.0) * 1.2;
        (
            if element.width > 0.0 {
                element.width
            } else {
                est_w
            },
            if element.height > 0.0 {
                element.height
            } else {
                est_h
            },
        )
    } else {
        (element.width, element.height)
    };
    (
        element.x.min(element.x + w),
        element.y.min(element.y + h),
        element.x.max(element.x + w),
        element.y.max(element.y + h),
    )
}

fn opacity_value(element: &RawElement) -> f64 {
    let raw = element.opacity;
    let value = if raw > 1.0 { raw / 100.0 } else { raw };
    value.clamp(0.0, 1.0)
}

fn dash_array(stroke_style: &str, stroke_width: f64) -> Option<String> {
    let w = stroke_width.max(1.0);
    match stroke_style {
        "dashed" => Some(format!("{} {}", num(w * 4.0), num(w * 2.0))),
        "dotted" => Some(format!("{} {}", num(w), num(w * 2.0))),
        _ => None,
    }
}

fn stroke_attrs(element: &RawElement) -> String {
    let mut attrs = String::new();
    attrs.push_str(&format!(
        " stroke=\"{}\" stroke-width=\"{}\"",
        xml_escape(&element.stroke_color),
        num(element.stroke_width.max(0.0))
    ));
    if let Some(dash) = dash_array(&element.stroke_style, element.stroke_width) {
        attrs.push_str(&format!(" stroke-dasharray=\"{dash}\""));
    }
    if element.roughness > 0.0 {
        attrs.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
    } else {
        attrs.push_str(" stroke-linejoin=\"miter\"");
    }
    attrs
}

fn fill_attr(element: &RawElement) -> String {
    let bg = element.background_color.trim();
    if bg.is_empty() || bg.eq_ignore_ascii_case("transparent") {
        return " fill=\"none\"".to_string();
    }
    let fill_opacity = match element.stroke_style.as_str() {
        _ if element.roughness > 0.0 && bg.starts_with('#') => {
            // Basic approximation of hachure fills: translucent tint.
            " fill-opacity=\"0.35\""
        }
        _ => "",
    };
    format!(" fill=\"{}\"{fill_opacity}", xml_escape(bg))
}

fn render_line_like(element: &RawElement, out: &mut String, index: usize) -> bool {
    let points = parsed_points(element);
    if points.is_empty() {
        return false;
    }
    let absolute: Vec<(f64, f64)> = points
        .iter()
        .map(|(px, py)| (element.x + px, element.y + py))
        .collect();
    let marker_id = format!("papyrion-arrow-{index}");
    let stroke_color = xml_escape(&element.stroke_color);
    if element.kind == "arrow" && absolute.len() >= 2 {
        out.push_str(&format!(
            "<defs><marker id=\"{marker_id}\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"6\" markerHeight=\"6\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"{stroke_color}\"/></marker></defs>"
        ));
    }
    if element.kind == "freedraw" {
        let mut d = String::new();
        for (i, (x, y)) in absolute.iter().enumerate() {
            if i == 0 {
                d.push_str(&format!("M {} {}", num(*x), num(*y)));
            } else {
                d.push_str(&format!(" L {} {}", num(*x), num(*y)));
            }
        }
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\"{} />",
            stroke_attrs(element)
        ));
    } else {
        let mut points_attr = String::new();
        for (i, (x, y)) in absolute.iter().enumerate() {
            if i > 0 {
                points_attr.push(' ');
            }
            points_attr.push_str(&format!("{},{}", num(*x), num(*y)));
        }
        let mut extra = String::new();
        if element.kind == "arrow" {
            extra.push_str(&format!(" marker-end=\"url(#{marker_id})\""));
        }
        out.push_str(&format!(
            "<polyline points=\"{points_attr}\" fill=\"none\"{}{extra} />",
            stroke_attrs(element)
        ));
    }
    true
}

fn render_text(element: &RawElement, out: &mut String) {
    let font_size = element.font_size.max(1.0);
    let anchor = match element.text_align.as_str() {
        "center" => "middle",
        "right" => "end",
        _ => "start",
    };
    let anchor_x = match element.text_align.as_str() {
        "center" => element.x + element.width / 2.0,
        "right" => element.x + element.width,
        _ => element.x,
    };
    let font_family = match element.font_family {
        2 => "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        3 => "Georgia, 'Times New Roman', serif",
        _ => "'Segoe UI', Helvetica, Arial, sans-serif",
    };
    let lines: Vec<&str> = if element.text.is_empty() {
        vec![""]
    } else {
        element.text.split('\n').collect()
    };
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" fill=\"{}\" font-size=\"{}\" font-family=\"{}\" text-anchor=\"{}\" dominant-baseline=\"hanging\" xml:space=\"preserve\">",
        num(anchor_x),
        num(element.y),
        xml_escape(&element.stroke_color),
        num(font_size),
        xml_escape(font_family),
        anchor
    ));
    for (i, line) in lines.iter().enumerate() {
        let dy = if i == 0 { 0.0 } else { font_size * 1.2 };
        out.push_str(&format!(
            "<tspan x=\"{}\" dy=\"{}\">{}</tspan>",
            num(anchor_x),
            num(dy),
            xml_escape(line)
        ));
    }
    out.push_str("</text>");
}

fn render_element(element: &RawElement, out: &mut String, index: usize) {
    let opacity = opacity_value(element);
    out.push_str(&format!(
        "<g opacity=\"{}\"",
        num((opacity * 1000.0).round() / 1000.0)
    ));
    if element.angle.abs() > 1e-6 {
        let cx = element.x + element.width / 2.0;
        let cy = element.y + element.height / 2.0;
        let deg = element.angle.to_degrees();
        out.push_str(&format!(
            " transform=\"rotate({} {} {})\"",
            num(deg),
            num(cx),
            num(cy)
        ));
    }
    out.push('>');

    match element.kind.as_str() {
        "rectangle" => {
            let radius = element
                .roundness
                .as_ref()
                .map(|_| (element.width.abs().min(element.height.abs()) * 0.15).max(0.0))
                .unwrap_or(0.0);
            let paint = format!("{}{}", stroke_attrs(element), fill_attr(element));
            out.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"{paint} />",
                num(element.x),
                num(element.y),
                num(element.width.abs()),
                num(element.height.abs()),
                num(radius)
            ));
        }
        "ellipse" => {
            let paint = format!("{}{}", stroke_attrs(element), fill_attr(element));
            out.push_str(&format!(
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{paint} />",
                num(element.x + element.width / 2.0),
                num(element.y + element.height / 2.0),
                num((element.width / 2.0).abs()),
                num((element.height / 2.0).abs())
            ));
        }
        "diamond" => {
            let x = element.x;
            let y = element.y;
            let w = element.width;
            let h = element.height;
            let points = format!(
                "{},{} {},{} {},{} {},{}",
                num(x + w / 2.0),
                num(y),
                num(x + w),
                num(y + h / 2.0),
                num(x + w / 2.0),
                num(y + h),
                num(x),
                num(y + h / 2.0)
            );
            out.push_str(&format!(
                "<polygon points=\"{points}\"{}{} />",
                stroke_attrs(element),
                fill_attr(element)
            ));
        }
        "line" | "arrow" | "freedraw" => {
            if !render_line_like(element, out, index) {
                // Degenerate line: render a small dot so it's not silently lost.
                out.push_str(&format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{} />",
                    num(element.x),
                    num(element.y),
                    num((element.stroke_width / 2.0).max(1.0)),
                    stroke_attrs(element)
                ));
            }
        }
        "text" => render_text(element, out),
        _ => {}
    }

    out.push_str("</g>");
}

/// Renders native Excalidraw JSON into an inline static SVG document.
pub fn render_excalidraw_svg(json: &str) -> Result<String, DomainError> {
    let value: Value = serde_json::from_str(json)
        .map_err(|e| DomainError::Export(format!("invalid Excalidraw JSON: {e}")))?;
    let Some(obj) = value.as_object() else {
        return Err(DomainError::Export(
            "invalid Excalidraw JSON: root must be an object".to_string(),
        ));
    };
    if let Some(elements) = obj.get("elements") {
        if !elements.is_array() {
            return Err(DomainError::Export(
                "invalid Excalidraw JSON: 'elements' must be an array".to_string(),
            ));
        }
    } else {
        return Err(DomainError::Export(
            "invalid Excalidraw JSON: missing 'elements'".to_string(),
        ));
    }
    let board: RawBoard = serde_json::from_value(value)
        .map_err(|e| DomainError::Export(format!("invalid Excalidraw board: {e}")))?;

    let visible: Vec<&RawElement> = board
        .elements
        .iter()
        .filter(|el| !el.is_deleted && !el.kind.is_empty())
        .collect();

    let (min_x, min_y, max_x, max_y) = if visible.is_empty() {
        (0.0, 0.0, 800.0, 600.0)
    } else {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for el in &visible {
            let (x0, y0, x1, y1) = element_bounds(el);
            min_x = min_x.min(x0);
            min_y = min_y.min(y0);
            max_x = max_x.max(x1);
            max_y = max_y.max(y1);
        }
        (min_x, min_y, max_x, max_y)
    };
    let padding = 24.0;
    let vb_x = min_x - padding;
    let vb_y = min_y - padding;
    let vb_w = ((max_x - min_x) + padding * 2.0).max(1.0);
    let vb_h = ((max_y - min_y) + padding * 2.0).max(1.0);

    let background = board.app_state.view_background_color.trim();
    let background = if background.is_empty() {
        "#FAF7F0"
    } else {
        background
    };

    let mut svg = String::with_capacity(json.len() / 2 + 512);
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"papyrion-excalidraw-svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\" role=\"img\" aria-label=\"Excalidraw board\" preserveAspectRatio=\"xMidYMid meet\">",
        num(vb_x),
        num(vb_y),
        num(vb_w),
        num(vb_h),
        num(vb_w),
        num(vb_h)
    ));
    if !background.eq_ignore_ascii_case("transparent") {
        svg.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" />",
            num(vb_x),
            num(vb_y),
            num(vb_w),
            num(vb_h),
            xml_escape(background)
        ));
    }
    for (index, element) in visible.iter().enumerate() {
        render_element(element, &mut svg, index);
    }
    svg.push_str("</svg>");
    Ok(svg)
}

/// Convenience helper used by tests and callers that only need the visible
/// element count (returns `None` when JSON is malformed).
pub fn count_excalidraw_elements(json: &str) -> Option<usize> {
    let value: Value = serde_json::from_str(json).ok()?;
    let elements = value.get("elements")?.as_array()?;
    Some(
        elements
            .iter()
            .filter(|el| el.get("isDeleted").and_then(Value::as_bool) != Some(true))
            .filter(|el| {
                el.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.is_empty())
            })
            .count(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
      "type": "excalidraw",
      "version": 2,
      "elements": [
        {"type":"rectangle","x":10,"y":20,"width":120,"height":80,"strokeColor":"#1e1e1e","backgroundColor":"#a5d8ff","strokeWidth":2,"opacity":100,"seed":11},
        {"type":"ellipse","x":160,"y":20,"width":100,"height":60,"strokeColor":"#e03131","backgroundColor":"transparent","roughness":1},
        {"type":"diamond","x":10,"y":130,"width":90,"height":70,"backgroundColor":"#b2f2bb"},
        {"type":"line","x":120,"y":140,"points":[[0,0],[80,20],[140,0]],"strokeColor":"#2f9e44"},
        {"type":"arrow","x":200,"y":180,"points":[[0,0],[90,30]],"strokeColor":"#1971c2"},
        {"type":"freedraw","x":300,"y":100,"points":[[0,0],[10,12],[25,8]],"strokeColor":"#f08c00"},
        {"type":"text","x":20,"y":240,"width":160,"height":24,"text":"Hello <Board> & Co","fontSize":20,"strokeColor":"#1e1e1e"},
        {"type":"rectangle","x":0,"y":0,"width":50,"height":50,"isDeleted":true}
      ],
      "appState": {"viewBackgroundColor":"#FAF7F0"}
    }"##;

    #[test]
    fn renders_all_supported_element_types() {
        let svg = render_excalidraw_svg(SAMPLE).unwrap();
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("class=\"papyrion-excalidraw-svg\""));
        assert!(svg.contains("<rect "));
        assert!(svg.contains("<ellipse "));
        assert!(svg.contains("<polygon "));
        assert!(svg.contains("<polyline "));
        assert!(svg.contains("<path "));
        assert!(svg.contains("<text "));
        assert!(svg.contains("Hello &lt;Board&gt; &amp; Co"));
        assert!(svg.contains("viewBox=\""));
        assert!(!svg.contains("stroke=\"#e03131\" fill=\"none\""));
        assert_eq!(count_excalidraw_elements(SAMPLE), Some(7));
    }

    #[test]
    fn rejects_malformed_boards() {
        assert!(render_excalidraw_svg("not json").is_err());
        assert!(render_excalidraw_svg("{}").is_err());
        assert!(render_excalidraw_svg("{\"elements\": {}}").is_err());
        assert!(render_excalidraw_svg("[]").is_err());
    }

    #[test]
    fn renders_empty_board() {
        let svg = render_excalidraw_svg("{\"elements\":[]}").unwrap();
        assert!(svg.contains("viewBox=\"0 0 800 600\"") || svg.contains("viewBox=\"-24 -24"));
    }
}
