//! Vector PDF export for notebooks, including typeset formulas and plots.
//!
//! The export is built as a small display list and paginated before writing, so it runs
//! identically in the desktop app and in WebAssembly without a browser print engine.

use craft::math::math::to_linear;
use craft::math::math_latex::parse_latex;
use craft::math::math::{ColJc, FracKind, LimLoc, ScriptKind};
use craft::math::{Arg, MNode};
use craft::pdf::write::{self, Metadata, Writer, backend as krilla};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect as PdfRect};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font as KrillaFont, TextDirection};
use mathcraft_cas::plot::{Plot2DData, Plot3DData, PlotSpec};

use crate::notebook::{Cell, CellKind, Notebook, StoredOutput};

const FONT_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans-Bold.ttf");

const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const MARGIN_X: f32 = 46.0;
const MARGIN_TOP: f32 = 48.0;
const MARGIN_BOTTOM: f32 = 48.0;

type Rgb = [u8; 3];

const C_TEXT: Rgb = [26, 30, 38];
const C_MUTED: Rgb = [98, 106, 118];
const C_FAINT: Rgb = [148, 154, 164];
const C_ACCENT: Rgb = [37, 99, 235];
const C_BORDER: Rgb = [205, 210, 220];
const C_DIVIDER: Rgb = [226, 230, 237];
const C_PANEL: Rgb = [247, 248, 251];
const C_SUNKEN: Rgb = [240, 242, 247];
const C_GRID: Rgb = [224, 228, 235];
const C_AXIS: Rgb = [140, 146, 156];
const C_RED: Rgb = [190, 45, 45];
const C_WHITE: Rgb = [255, 255, 255];

const SERIES: [Rgb; 8] = [
    [37, 99, 235],
    [16, 150, 120],
    [220, 72, 60],
    [217, 142, 24],
    [126, 84, 220],
    [12, 128, 104],
    [204, 62, 140],
    [190, 45, 45],
];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

fn shade(c: Rgb, factor: f32) -> Rgb {
    let f = factor.clamp(0.0, 2.0);
    [
        (c[0] as f32 * f).round().clamp(0.0, 255.0) as u8,
        (c[1] as f32 * f).round().clamp(0.0, 255.0) as u8,
        (c[2] as f32 * f).round().clamp(0.0, 255.0) as u8,
    ]
}

#[derive(Clone)]
enum Op {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    Polygon {
        points: Vec<(f32, f32)>,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgb,
        width: f32,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        size: f32,
        color: Rgb,
        bold: bool,
    },
}

struct FontFace {
    krilla: KrillaFont,
    face: ttf_parser::Face<'static>,
    units: f32,
}

impl FontFace {
    fn load(bytes: &'static [u8]) -> Result<Self, String> {
        let font = write::font(bytes, 0, None).map_err(|e| e.to_string())?;
        let face =
            ttf_parser::Face::parse(bytes, 0).map_err(|e| format!("PDF font error: {e}"))?;
        let units = face.units_per_em() as f32;
        Ok(FontFace {
            krilla: font,
            face,
            units,
        })
    }

    fn measure(&self, text: &str, size: f32) -> f32 {
        let fallback = self.face.glyph_index('?');
        let mut width = 0.0;
        for ch in text.chars() {
            if ch == '\t' {
                width += size * 2.0;
                continue;
            }
            let Some(glyph) = self.face.glyph_index(ch).or(fallback) else {
                continue;
            };
            let advance = self.face.glyph_hor_advance(glyph).unwrap_or(0) as f32;
            width += advance / self.units * size;
        }
        width
    }
}

struct PdfFonts {
    regular: FontFace,
    bold: FontFace,
}

impl PdfFonts {
    fn load() -> Result<Self, String> {
        Ok(PdfFonts {
            regular: FontFace::load(FONT_REGULAR)?,
            bold: FontFace::load(FONT_BOLD)?,
        })
    }
}

fn fill_for(color: Rgb) -> Fill {
    Fill {
        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }
}

fn stroke_for(color: Rgb, width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
        width,
        ..Default::default()
    }
}

fn paint_path(surface: &mut Surface<'_>, path: &krilla::geom::Path, fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
    if fill.is_none() && stroke.is_none() {
        return;
    }
    surface.set_fill(fill.map(fill_for));
    surface.set_stroke(stroke.map(|(color, width)| stroke_for(color, width)));
    surface.draw_path(path);
}

fn render_op(surface: &mut Surface<'_>, fonts: &PdfFonts, op: &Op) {
    match op {
        Op::Rect { x, y, w, h, fill, stroke } => {
            if *w <= 0.0 || *h <= 0.0 {
                return;
            }
            let Some(rect) = PdfRect::from_xywh(*x, *y, *w, *h) else {
                return;
            };
            let mut builder = PathBuilder::new();
            builder.push_rect(rect);
            if let Some(path) = builder.finish() {
                paint_path(surface, &path, *fill, *stroke);
            }
        }
        Op::Polygon { points, fill, stroke } => {
            if points.len() < 2 {
                return;
            }
            let mut builder = PathBuilder::new();
            builder.move_to(points[0].0, points[0].1);
            for &(x, y) in &points[1..] {
                builder.line_to(x, y);
            }
            if fill.is_some() {
                builder.close();
            }
            if let Some(path) = builder.finish() {
                paint_path(surface, &path, *fill, *stroke);
            }
        }
        Op::Line { x1, y1, x2, y2, color, width } => {
            let mut builder = PathBuilder::new();
            builder.move_to(*x1, *y1);
            builder.line_to(*x2, *y2);
            if let Some(path) = builder.finish() {
                paint_path(surface, &path, None, Some((*color, *width)));
            }
        }
        Op::Text { x, y, text, size, color, bold } => {
            if text.is_empty() {
                return;
            }
            let face = if *bold { &fonts.bold } else { &fonts.regular };
            surface.set_fill(Some(fill_for(*color)));
            surface.set_stroke(None);
            surface.draw_text(
                Point::from_xy(*x, *y),
                face.krilla.clone(),
                *size,
                text,
                false,
                TextDirection::LeftToRight,
            );
        }
    }
}

fn wrap_text(face: &FontFace, text: &str, size: f32, max_width: f32) -> Vec<String> {
    let max_width = max_width.max(24.0);
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if face.measure(&candidate, size) <= max_width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if face.measure(word, size) <= max_width {
                current = word.to_string();
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    let test = format!("{chunk}{ch}");
                    if !chunk.is_empty() && face.measure(&test, size) > max_width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                current = chunk;
            }
        }
        if !current.trim().is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn linearize(latex: &str) -> String {
    let nodes = parse_latex(latex);
    if nodes.is_empty() {
        latex.to_string()
    } else {
        to_linear(&nodes)
    }
}

fn inline_text(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '$' {
            if i + 1 < chars.len() && chars[i + 1] == '$' {
                out.push_str("$$");
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '$' {
                j += 1;
            }
            if j < chars.len() {
                let latex: String = chars[i + 1..j].iter().collect();
                out.push_str(&linearize(&latex));
                i = j + 1;
                continue;
            }
        }
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn nice_step(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let exponent = raw.log10().floor();
    let base = 10f32.powf(exponent);
    let fraction = raw / base;
    let nice = if fraction < 1.5 {
        1.0
    } else if fraction < 3.0 {
        2.0
    } else if fraction < 7.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

fn ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if !min.is_finite() || !max.is_finite() || max <= min || count == 0 {
        return Vec::new();
    }
    let step = nice_step(((max - min) / count as f64).max(1e-12) as f32) as f64;
    let start = (min / step).ceil() * step;
    let mut out = Vec::new();
    let mut value = start;
    let mut guard = 0;
    while value <= max + step * 1e-6 && guard < 200 {
        out.push(if value.abs() < step * 1e-9 { 0.0 } else { value });
        value += step;
        guard += 1;
    }
    out
}

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    let abs = value.abs();
    if abs > 0.0 && (abs < 1e-3 || abs >= 1e5) {
        format!("{:.1e}", value)
    } else {
        let mut text = format!("{:.3}", value);
        while text.contains('.') && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        if text == "-0" {
            text = "0".to_string();
        }
        text
    }
}

fn draw_circle(ops: &mut Vec<Op>, cx: f32, cy: f32, radius: f32, fill: Rgb, stroke: Option<(Rgb, f32)>) {
    let mut points = Vec::with_capacity(14);
    for i in 0..14 {
        let angle = i as f32 / 14.0 * std::f32::consts::TAU;
        points.push((cx + angle.cos() * radius, cy + angle.sin() * radius));
    }
    ops.push(Op::Polygon {
        points,
        fill: Some(fill),
        stroke,
    });
}

fn truncate(face: &FontFace, text: &str, size: f32, max_width: f32) -> String {
    if face.measure(text, size) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let test = format!("{out}{ch}…");
        if face.measure(&test, size) > max_width && !out.is_empty() {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn draw_legend(
    fonts: &PdfFonts,
    ops: &mut Vec<Op>,
    entries: &[(Rgb, String)],
    right: f32,
    top: f32,
) {
    let entries: Vec<(Rgb, String)> = entries
        .iter()
        .filter(|(_, label)| !label.trim().is_empty())
        .take(10)
        .cloned()
        .collect();
    if entries.is_empty() {
        return;
    }
    let size = 7.2;
    let row_h = 10.5;
    let text_w = entries
        .iter()
        .map(|(_, label)| fonts.regular.measure(label, size))
        .fold(0.0f32, f32::max)
        .min(150.0);
    let box_w = text_w + 27.0;
    let box_h = entries.len() as f32 * row_h + 8.0;
    let x = right - box_w - 6.0;
    let y = top + 4.0;
    ops.push(Op::Rect {
        x,
        y,
        w: box_w,
        h: box_h,
        fill: Some(C_WHITE),
        stroke: Some((C_BORDER, 0.5)),
    });
    for (index, (color, label)) in entries.iter().enumerate() {
        let row_y = y + 5.0 + index as f32 * row_h + row_h * 0.5;
        ops.push(Op::Line {
            x1: x + 5.0,
            y1: row_y,
            x2: x + 16.0,
            y2: row_y,
            color: *color,
            width: 1.6,
        });
        let clipped = truncate(&fonts.regular, label, size, 150.0);
        ops.push(Op::Text {
            x: x + 20.0,
            y: row_y + 2.5,
            text: clipped,
            size,
            color: C_TEXT,
            bold: false,
        });
    }
}

fn draw_plot_2d(
    fonts: &PdfFonts,
    ops: &mut Vec<Op>,
    data: &Plot2DData,
    x0: f32,
    y0: f32,
    width: f32,
    height: f32,
) {
    ops.push(Op::Rect {
        x: x0,
        y: y0,
        w: width,
        h: height,
        fill: Some(C_PANEL),
        stroke: Some((C_BORDER, 0.7)),
    });
    let title = truncate(&fonts.bold, &data.title, 9.8, width - 20.0);
    ops.push(Op::Text {
        x: x0 + 10.0,
        y: y0 + 17.0,
        text: title,
        size: 9.8,
        color: C_TEXT,
        bold: true,
    });

    let left = x0 + 44.0;
    let top = y0 + 31.0;
    let right = x0 + width - 12.0;
    let bottom = y0 + height - 25.0;
    let pw = (right - left).max(10.0);
    let ph = (bottom - top).max(10.0);
    ops.push(Op::Rect {
        x: left,
        y: top,
        w: pw,
        h: ph,
        fill: Some(C_WHITE),
        stroke: Some((C_BORDER, 0.6)),
    });

    let x_min = data.x_min.min(data.x_max);
    let x_max = data.x_min.max(data.x_max);
    let y_min = data.y_min.min(data.y_max);
    let y_max = data.y_min.max(data.y_max);
    let sx = |x: f64| -> f32 { left + ((x - x_min) / (x_max - x_min).max(1e-12)) as f32 * pw };
    let sy = |y: f64| -> f32 { bottom - ((y - y_min) / (y_max - y_min).max(1e-12)) as f32 * ph };

    if let Some(density) = &data.density {
        if density.width > 0
            && density.height > 0
            && density.rgba.len() == density.width * density.height * 4
        {
            let cols = 48usize.min(density.width);
            let rows = 32usize.min(density.height);
            let cell_w = pw / cols as f32;
            let cell_h = ph / rows as f32;
            for row in 0..rows {
                for col in 0..cols {
                    let src_x = (col * density.width / cols).min(density.width - 1);
                    let src_y = (row * density.height / rows).min(density.height - 1);
                    let idx = (src_y * density.width + src_x) * 4;
                    let color = [
                        density.rgba[idx],
                        density.rgba[idx + 1],
                        density.rgba[idx + 2],
                    ];
                    ops.push(Op::Rect {
                        x: left + col as f32 * cell_w,
                        y: top + row as f32 * cell_h,
                        w: cell_w + 0.2,
                        h: cell_h + 0.2,
                        fill: Some(color),
                        stroke: None,
                    });
                }
            }
        }
    }

    for tick in ticks(x_min, x_max, 8) {
        let x = sx(tick);
        if x < left - 0.5 || x > right + 0.5 {
            continue;
        }
        let zero = tick.abs() < (x_max - x_min) * 1e-9;
        ops.push(Op::Line {
            x1: x,
            y1: top,
            x2: x,
            y2: bottom,
            color: if zero { C_AXIS } else { C_GRID },
            width: if zero { 0.9 } else { 0.5 },
        });
        ops.push(Op::Text {
            x: x - 1.0,
            y: bottom + 11.0,
            text: fmt_num(tick),
            size: 6.5,
            color: C_MUTED,
            bold: false,
        });
    }
    for tick in ticks(y_min, y_max, 6) {
        let y = sy(tick);
        if y < top - 0.5 || y > bottom + 0.5 {
            continue;
        }
        let zero = tick.abs() < (y_max - y_min) * 1e-9;
        ops.push(Op::Line {
            x1: left,
            y1: y,
            x2: right,
            y2: y,
            color: if zero { C_AXIS } else { C_GRID },
            width: if zero { 0.9 } else { 0.5 },
        });
        ops.push(Op::Text {
            x: left - 6.0 - fonts.regular.measure(&fmt_num(tick), 6.5),
            y: y + 2.2,
            text: fmt_num(tick),
            size: 6.5,
            color: C_MUTED,
            bold: false,
        });
    }

    if !data.contours.is_empty() {
        let (lmin, lmax) = data
            .contours
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| {
                (lo.min(c.level), hi.max(c.level))
            });
        let single = (lmax - lmin).abs() < 1e-12;
        for segment in &data.contours {
            let color = if single {
                SERIES[0]
            } else {
                mix(SERIES[0], SERIES[3], ((segment.level - lmin) / (lmax - lmin)) as f32)
            };
            let ax = sx(segment.x1);
            let ay = sy(segment.y1);
            let bx = sx(segment.x2);
            let by = sy(segment.y2);
            ops.push(Op::Line {
                x1: ax,
                y1: ay,
                x2: bx,
                y2: by,
                color,
                width: 1.15,
            });
        }
    }

    let mut legend_entries = Vec::new();
    for (index, curve) in data.curves.iter().enumerate() {
        let color = SERIES[index % SERIES.len()];
        legend_entries.push((color, curve.label.clone()));
        for segment in &curve.segments {
            if segment.len() < 2 {
                continue;
            }
            let points: Vec<(f32, f32)> = segment
                .iter()
                .map(|point| (sx(point[0]), sy(point[1])))
                .collect();
            ops.push(Op::Polygon {
                points,
                fill: None,
                stroke: Some((color, 1.45)),
            });
        }
    }
    for (index, point) in data.points.iter().enumerate() {
        let color = SERIES[(data.curves.len() + index) % SERIES.len()];
        let px = sx(point.x);
        let py = sy(point.y);
        draw_circle(ops, px, py, 3.4, color, Some((C_TEXT, 0.6)));
        if !point.label.is_empty() {
            ops.push(Op::Text {
                x: px + 5.0,
                y: py - 4.0,
                text: point.label.clone(),
                size: 6.8,
                color: C_TEXT,
                bold: false,
            });
        }
    }
    draw_legend(fonts, ops, &legend_entries, right - 2.0, top + 2.0);
}

fn draw_plot_3d(
    fonts: &PdfFonts,
    ops: &mut Vec<Op>,
    data: &Plot3DData,
    x0: f32,
    y0: f32,
    width: f32,
    height: f32,
) {
    ops.push(Op::Rect {
        x: x0,
        y: y0,
        w: width,
        h: height,
        fill: Some(C_PANEL),
        stroke: Some((C_BORDER, 0.7)),
    });
    let title = truncate(&fonts.bold, &data.title, 9.8, width - 20.0);
    ops.push(Op::Text {
        x: x0 + 10.0,
        y: y0 + 17.0,
        text: title,
        size: 9.8,
        color: C_TEXT,
        bold: true,
    });

    let panel_left = x0 + 12.0;
    let panel_top = y0 + 34.0;
    let panel_right = x0 + width - 12.0;
    let panel_bottom = y0 + height - 25.0;
    let center = ((panel_left + panel_right) * 0.5, (panel_top + panel_bottom) * 0.5);

    let cx_world = (data.x_min + data.x_max) * 0.5;
    let cy_world = (data.y_min + data.y_max) * 0.5;
    let cz_world = (data.z_min + data.z_max) * 0.5;
    let radius = ((data.x_max - data.x_min)
        .abs()
        .max((data.y_max - data.y_min).abs())
        .max((data.z_max - data.z_min).abs())
        * 0.5)
        .max(1e-6);
    let scale = (panel_right - panel_left).min(panel_bottom - panel_top) * 0.44;
    let yaw = -0.65f32;
    let pitch = 0.52f32;
    let (syaw, cyaw) = yaw.sin_cos();
    let (spitch, cpitch) = pitch.sin_cos();
    let project = |v: [f64; 3]| -> ((f32, f32), f32) {
        let x = ((v[0] - cx_world) / radius) as f32;
        let y = ((v[1] - cy_world) / radius) as f32;
        let z = ((v[2] - cz_world) / radius) as f32;
        let x1 = x * cyaw - y * syaw;
        let y1 = x * syaw + y * cyaw;
        let up = -y1 * spitch + z * cpitch;
        let depth = y1 * cpitch + z * spitch;
        let perspective = 3.2 / (3.5 + depth * 0.55).max(0.5);
        (
            (
                center.0 + x1 * scale * perspective,
                center.1 - up * scale * perspective,
            ),
            depth,
        )
    };

    for i in 0..=4 {
        let t = i as f64 / 4.0;
        let x = data.x_min + (data.x_max - data.x_min) * t;
        let (a, _) = project([x, data.y_min, data.z_min]);
        let (b, _) = project([x, data.y_max, data.z_min]);
        ops.push(Op::Line {
            x1: a.0,
            y1: a.1,
            x2: b.0,
            y2: b.1,
            color: C_GRID,
            width: 0.5,
        });
        let y = data.y_min + (data.y_max - data.y_min) * t;
        let (a, _) = project([data.x_min, y, data.z_min]);
        let (b, _) = project([data.x_max, y, data.z_min]);
        ops.push(Op::Line {
            x1: a.0,
            y1: a.1,
            x2: b.0,
            y2: b.1,
            color: C_GRID,
            width: 0.5,
        });
    }

    let corners = [
        [data.x_min, data.y_min, data.z_min],
        [data.x_max, data.y_min, data.z_min],
        [data.x_max, data.y_max, data.z_min],
        [data.x_min, data.y_max, data.z_min],
        [data.x_min, data.y_min, data.z_max],
        [data.x_max, data.y_min, data.z_max],
        [data.x_max, data.y_max, data.z_max],
        [data.x_min, data.y_max, data.z_max],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        let (pa, _) = project(corners[a]);
        let (pb, _) = project(corners[b]);
        ops.push(Op::Line {
            x1: pa.0,
            y1: pa.1,
            x2: pb.0,
            y2: pb.1,
            color: mix(C_AXIS, C_WHITE, 0.35),
            width: 0.55,
        });
    }
    let (px, _) = project([data.x_max, data.y_min, data.z_min]);
    let (py, _) = project([data.x_min, data.y_max, data.z_min]);
    let (pz, _) = project([data.x_min, data.y_min, data.z_max]);
    ops.push(Op::Text {
        x: px.0 + 4.0,
        y: px.1 + 6.0,
        text: "x".to_string(),
        size: 8.0,
        color: SERIES[2],
        bold: true,
    });
    ops.push(Op::Text {
        x: py.0 + 4.0,
        y: py.1 + 6.0,
        text: "y".to_string(),
        size: 8.0,
        color: SERIES[1],
        bold: true,
    });
    ops.push(Op::Text {
        x: pz.0 + 2.0,
        y: pz.1 - 4.0,
        text: "z".to_string(),
        size: 8.0,
        color: SERIES[0],
        bold: true,
    });

    let light = [0.35f64, -0.45, 0.82];
    let light_len = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let light = [
        light[0] / light_len,
        light[1] / light_len,
        light[2] / light_len,
    ];
    let z_span = (data.z_max - data.z_min).abs().max(1e-9);
    let mut triangles: Vec<(f32, [(f32, f32); 3], Rgb)> = Vec::new();
    for (mesh_index, mesh) in data.meshes.iter().enumerate() {
        let base = SERIES[mesh_index % SERIES.len()];
        for tri in &mesh.triangles {
            let Some(a) = mesh.vertices.get(tri[0] as usize) else {
                continue;
            };
            let Some(b) = mesh.vertices.get(tri[1] as usize) else {
                continue;
            };
            let Some(c) = mesh.vertices.get(tri[2] as usize) else {
                continue;
            };
            let pa = project(*a);
            let pb = project(*b);
            let pc = project(*c);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
                .sqrt();
            let diffuse = if len > 1e-12 {
                ((normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2]) / len).abs()
            } else {
                0.0
            };
            let brightness = (0.45 + 0.65 * diffuse) as f32;
            let z_avg = (a[2] + b[2] + c[2]) / 3.0;
            let height_t = ((z_avg - data.z_min) / z_span).clamp(0.0, 1.0) as f32;
            let height_color = if data.meshes.len() == 1 {
                mix(SERIES[0], SERIES[3], height_t)
            } else {
                mix(base, C_WHITE, height_t * 0.22)
            };
            let color = shade(height_color, brightness);
            let depth = (pa.1 + pb.1 + pc.1) / 3.0;
            triangles.push((depth, [pa.0, pb.0, pc.0], color));
        }
    }
    triangles.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, points, color) in triangles {
        ops.push(Op::Polygon {
            points: points.to_vec(),
            fill: Some(color),
            stroke: Some((color, 0.2)),
        });
    }

    let mut legend_entries = Vec::new();
    for (index, mesh) in data.meshes.iter().enumerate() {
        legend_entries.push((SERIES[index % SERIES.len()], mesh.label.clone()));
    }
    for (index, curve) in data.curves.iter().enumerate() {
        let color = SERIES[(index + data.meshes.len()) % SERIES.len()];
        legend_entries.push((color, curve.label.clone()));
        if curve.points.len() >= 2 {
            let points: Vec<(f32, f32)> = curve.points.iter().map(|p| project(*p).0).collect();
            ops.push(Op::Polygon {
                points,
                fill: None,
                stroke: Some((color, 1.8)),
            });
        }
    }
    for (index, point) in data.points.iter().enumerate() {
        let color = SERIES[(index + data.meshes.len() + data.curves.len()) % SERIES.len()];
        let (pos, _) = project([point.x, point.y, point.z]);
        draw_circle(ops, pos.0, pos.1, 3.2, color, Some((C_TEXT, 0.6)));
    }
    draw_legend(
        fonts,
        ops,
        &legend_entries,
        panel_right - 2.0,
        panel_top + 2.0,
    );
}

// ---------------------------------------------------------------------------
// Math typesetting for PDF

#[derive(Clone)]
struct MB {
    width: f32,
    ascent: f32,
    descent: f32,
    kind: MBKind,
}

#[derive(Clone)]
struct DelimGlyph {
    body: Box<MB>,
    shift: f32,
}

#[derive(Clone)]
enum MBKind {
    Empty,
    Space,
    Text {
        text: String,
        size: f32,
    },
    Row(Vec<MB>),
    Frac {
        num: Box<MB>,
        den: Box<MB>,
        bar: bool,
    },
    Script {
        base: Box<MB>,
        sub: Option<Box<MB>>,
        sup: Option<Box<MB>>,
        shift_up: f32,
        shift_down: f32,
        pre: bool,
    },
    Radical {
        body: Box<MB>,
        deg: Option<Box<MB>>,
        radical_width: f32,
        top: f32,
    },
    Delim {
        open: Option<DelimGlyph>,
        close: Option<DelimGlyph>,
        inner: Box<MB>,
        gap: f32,
    },
    Nary {
        op: Box<MB>,
        sub: Option<Box<MB>>,
        sup: Option<Box<MB>>,
        body: Box<MB>,
        limits_below: bool,
        shift_up: f32,
        shift_down: f32,
        gap: f32,
        script_width: f32,
    },
    Decor {
        body: Box<MB>,
        over: Option<Box<MB>>,
        under: Option<Box<MB>>,
        gap: f32,
    },
    Bar {
        body: Box<MB>,
        top: bool,
        thickness: f32,
        gap: f32,
    },
    Boxed {
        body: Box<MB>,
        pad: f32,
    },
    Matrix {
        rows: Vec<Vec<MB>>,
        col_widths: Vec<f32>,
        row_heights: Vec<f32>,
        row_ascents: Vec<f32>,
        col_jc: Vec<ColJc>,
        col_gap: f32,
        row_gap: f32,
    },
    Stack {
        rows: Vec<MB>,
        gap: f32,
        align_center: bool,
    },
}

impl MB {
    fn empty() -> Self {
        MB {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            kind: MBKind::Empty,
        }
    }

    fn space(width: f32) -> Self {
        MB {
            width,
            ascent: 0.0,
            descent: 0.0,
            kind: MBKind::Space,
        }
    }

    fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    fn size_hint(&self) -> f32 {
        match &self.kind {
            MBKind::Text { size, .. } => *size,
            MBKind::Radical { body, .. } => body.size_hint(),
            MBKind::Frac { num, den, .. } => num.size_hint().max(den.size_hint()),
            MBKind::Script { base, .. } => base.size_hint(),
            MBKind::Delim { inner, .. } => inner.size_hint(),
            MBKind::Decor { body, .. } => body.size_hint(),
            MBKind::Bar { body, .. } => body.size_hint(),
            MBKind::Boxed { body, .. } => body.size_hint(),
            MBKind::Row(items) => items.first().map(|item| item.size_hint()).unwrap_or(16.0),
            MBKind::Nary { op, .. } => op.size_hint(),
            MBKind::Matrix { rows, .. } => rows
                .first()
                .and_then(|row| row.first())
                .map(|cell| cell.size_hint())
                .unwrap_or(16.0),
            MBKind::Stack { rows, .. } => rows.first().map(|row| row.size_hint()).unwrap_or(16.0),
            MBKind::Empty | MBKind::Space => 16.0,
        }
    }

    fn gap(&self) -> f32 {
        (self.size_hint() * 0.12).max(1.0)
    }

    fn axis_offset(&self) -> f32 {
        (self.size_hint() * 0.25).max(1.5)
    }

    fn thickness(&self) -> f32 {
        (self.size_hint() * 0.045).max(0.7)
    }

    fn emit(&self, ops: &mut Vec<Op>, x: f32, baseline: f32, color: Rgb) {
        match &self.kind {
            MBKind::Empty | MBKind::Space => {}
            MBKind::Text { text, size } => ops.push(Op::Text {
                x,
                y: baseline,
                text: text.clone(),
                size: *size,
                color,
                bold: false,
            }),
            MBKind::Row(items) => {
                let mut cx = x;
                for item in items {
                    item.emit(ops, cx, baseline, color);
                    cx += item.width;
                }
            }
            MBKind::Frac { num, den, bar } => {
                let width = self.width.max(num.width).max(den.width);
                let axis = baseline - self.axis_offset();
                let num_baseline = axis - self.gap() - num.descent;
                let den_baseline = axis + self.gap() + den.ascent;
                num.emit(ops, x + (width - num.width) * 0.5, num_baseline, color);
                den.emit(ops, x + (width - den.width) * 0.5, den_baseline, color);
                if *bar {
                    ops.push(Op::Line {
                        x1: x + self.size_hint() * 0.08,
                        y1: axis,
                        x2: x + width - self.size_hint() * 0.08,
                        y2: axis,
                        color,
                        width: self.thickness(),
                    });
                }
            }
            MBKind::Script {
                base,
                sub,
                sup,
                shift_up,
                shift_down,
                pre,
            } => {
                let script_width = sub
                    .as_ref()
                    .map(|b| b.width)
                    .unwrap_or(0.0)
                    .max(sup.as_ref().map(|b| b.width).unwrap_or(0.0));
                let gap = self.size_hint() * 0.04;
                let (base_x, script_x) = if *pre {
                    (x + script_width + gap, x)
                } else {
                    (x, x + base.width + gap)
                };
                base.emit(ops, base_x, baseline, color);
                if let Some(sub) = sub {
                    sub.emit(ops, script_x, baseline + shift_down, color);
                }
                if let Some(sup) = sup {
                    sup.emit(ops, script_x, baseline - shift_up, color);
                }
            }
            MBKind::Radical {
                body,
                deg,
                radical_width,
                top,
            } => {
                let size = self.size_hint();
                let left = x + 0.02 * size;
                let bottom_y = baseline + body.descent * 0.35;
                let tick = x + radical_width * 0.22;
                let elbow = x + radical_width * 0.48;
                let top_y = baseline - body.ascent - *top;
                let points = vec![
                    (left, baseline - size * 0.08),
                    (tick, bottom_y),
                    (elbow, top_y),
                    (x + radical_width, top_y),
                    (x + self.width, top_y),
                ];
                ops.push(Op::Polygon {
                    points,
                    fill: None,
                    stroke: Some((color, (size * 0.055).max(0.7))),
                });
                body.emit(ops, x + radical_width, baseline, color);
                if let Some(deg) = deg {
                    deg.emit(ops, x + radical_width * 0.15, baseline - size * 0.5, color);
                }
            }
            MBKind::Delim {
                open,
                close,
                inner,
                gap,
            } => {
                let mut cx = x;
                if let Some(glyph) = open {
                    glyph
                        .body
                        .emit(ops, cx, baseline + glyph.shift, color);
                    cx += glyph.body.width + *gap;
                }
                inner.emit(ops, cx, baseline, color);
                cx += inner.width;
                if let Some(glyph) = close {
                    glyph
                        .body
                        .emit(ops, cx + *gap, baseline + glyph.shift, color);
                }
            }
            MBKind::Nary {
                op,
                sub,
                sup,
                body,
                limits_below,
                shift_up,
                shift_down,
                gap,
                script_width,
            } => {
                if *limits_below {
                    let width = self.width.max(op.width);
                    op.emit(ops, x + (width - op.width) * 0.5, baseline, color);
                    if let Some(sup) = sup {
                        let y = baseline - op.ascent - sup.descent - *shift_up * 0.2;
                        sup.emit(ops, x + (width - sup.width) * 0.5, y, color);
                    }
                    if let Some(sub) = sub {
                        let y = baseline + op.descent + sub.ascent + *shift_down * 0.2;
                        sub.emit(ops, x + (width - sub.width) * 0.5, y, color);
                    }
                    body.emit(ops, x + width + *gap, baseline, color);
                } else {
                    op.emit(ops, x, baseline, color);
                    let script_x = x + op.width + self.size_hint() * 0.03;
                    if let Some(sup) = sup {
                        sup.emit(ops, script_x, baseline - *shift_up, color);
                    }
                    if let Some(sub) = sub {
                        sub.emit(ops, script_x, baseline + *shift_down, color);
                    }
                    body.emit(
                        ops,
                        script_x + *script_width + *gap * 0.5,
                        baseline,
                        color,
                    );
                }
            }
            MBKind::Decor {
                body,
                over,
                under,
                gap,
            } => {
                let width = self.width;
                body.emit(ops, x + (width - body.width) * 0.5, baseline, color);
                if let Some(over) = over {
                    let over_baseline = baseline - body.ascent - *gap - over.descent;
                    over.emit(ops, x + (width - over.width) * 0.5, over_baseline, color);
                }
                if let Some(under) = under {
                    let under_baseline = baseline + body.descent + *gap + under.ascent;
                    under.emit(ops, x + (width - under.width) * 0.5, under_baseline, color);
                }
            }
            MBKind::Bar {
                body,
                top,
                thickness,
                gap,
            } => {
                body.emit(ops, x, baseline, color);
                let y = if *top {
                    baseline - body.ascent - *gap
                } else {
                    baseline + body.descent + *gap
                };
                ops.push(Op::Line {
                    x1: x,
                    y1: y,
                    x2: x + body.width,
                    y2: y,
                    color,
                    width: *thickness,
                });
            }
            MBKind::Boxed { body, pad } => {
                ops.push(Op::Rect {
                    x,
                    y: baseline - self.ascent,
                    w: self.width,
                    h: self.height(),
                    fill: None,
                    stroke: Some((color, 0.7)),
                });
                body.emit(ops, x + *pad, baseline, color);
            }
            MBKind::Matrix {
                rows,
                col_widths,
                row_heights,
                row_ascents,
                col_jc,
                col_gap,
                row_gap,
            } => {
                let mut y_top = baseline - self.ascent;
                for (r, row) in rows.iter().enumerate() {
                    let row_ascent = row_ascents.get(r).copied().unwrap_or(0.0);
                    let row_baseline = y_top + row_ascent;
                    let mut cx = x;
                    for (c, cell) in row.iter().enumerate() {
                        let cw = col_widths.get(c).copied().unwrap_or(cell.width);
                        let align = col_jc.get(c).copied().unwrap_or_default();
                        let dx = match align {
                            ColJc::Left => 0.0,
                            ColJc::Right => (cw - cell.width).max(0.0),
                            ColJc::Center => (cw - cell.width) * 0.5,
                        };
                        cell.emit(ops, cx + dx, row_baseline, color);
                        cx += cw + *col_gap;
                    }
                    y_top += row_heights.get(r).copied().unwrap_or(row_ascent) + *row_gap;
                }
            }
            MBKind::Stack {
                rows,
                gap,
                align_center,
            } => {
                let mut y_top = baseline - self.ascent;
                for row in rows {
                    let xoff = if *align_center {
                        (self.width - row.width) * 0.5
                    } else {
                        0.0
                    };
                    row.emit(ops, x + xoff.max(0.0), y_top + row.ascent, color);
                    y_top += row.height() + *gap;
                }
            }
        }
    }
}

struct MathCtx<'a> {
    fonts: &'a PdfFonts,
}

fn text_box(ctx: &MathCtx<'_>, text: &str, size: f32) -> MB {
    if text.is_empty() {
        return MB::empty();
    }
    MB {
        width: ctx.fonts.regular.measure(text, size.max(5.0)),
        ascent: size * 0.8,
        descent: size * 0.22,
        kind: MBKind::Text {
            text: text.to_string(),
            size: size.max(5.0),
        },
    }
}

fn row_box(items: Vec<MB>) -> MB {
    let mut width = 0.0;
    let mut ascent: f32 = 0.0;
    let mut descent: f32 = 0.0;
    for item in &items {
        width += item.width;
        ascent = ascent.max(item.ascent);
        descent = descent.max(item.descent);
    }
    MB {
        width,
        ascent,
        descent,
        kind: MBKind::Row(items),
    }
}

fn is_binary_op(c: char) -> bool {
    matches!(
        c,
        '+' | '-' | '=' | '<' | '>' | '±' | '∓' | '≤' | '≥' | '≠' | '≈' | '≡' | '→' | '←'
            | '⇒' | '⇔'
    )
}

fn operator_spacing(node: &MNode) -> Option<f32> {
    if let MNode::Run(run) = node {
        let text = run.text.trim();
        if text.chars().count() == 1 {
            let c = text.chars().next().unwrap_or(' ');
            if is_binary_op(c) {
                return Some(0.15);
            }
            if c == ',' {
                return Some(0.08);
            }
        }
    }
    None
}

fn layout_arg(ctx: &MathCtx<'_>, nodes: &Arg, size: f32, upright: bool) -> MB {
    let mut items = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let spacing = operator_spacing(node);
        if spacing.is_some() && index > 0 {
            items.push(MB::space(size * spacing.unwrap_or(0.0)));
        }
        let boxed = layout_node(ctx, node, size, upright);
        if boxed.width > 0.0 || boxed.height() > 0.0 {
            items.push(boxed);
        }
        if let Some(amount) = spacing {
            if index + 1 < nodes.len() {
                items.push(MB::space(size * amount));
            }
        }
    }
    if items.is_empty() {
        MB::empty()
    } else if items.len() == 1 {
        items.remove(0)
    } else {
        row_box(items)
    }
}

fn layout_stack(rows: Vec<MB>, gap: f32, align_center: bool) -> MB {
    let width = rows.iter().map(|row| row.width).fold(0.0f32, f32::max);
    let total = rows.iter().map(|row| row.height()).sum::<f32>()
        + gap * rows.len().saturating_sub(1) as f32;
    let last_descent = rows.last().map(|row| row.descent).unwrap_or(0.0);
    MB {
        width,
        ascent: total - last_descent,
        descent: last_descent.max(0.0),
        kind: MBKind::Stack {
            rows,
            gap,
            align_center,
        },
    }
}

fn layout_node(ctx: &MathCtx<'_>, node: &MNode, size: f32, upright: bool) -> MB {
    match node {
        MNode::Run(run) => {
            let run_size = run.size.unwrap_or(size);
            let _ = upright;
            text_box(ctx, &run.text, run_size)
        }
        MNode::Frac { kind, num, den } => {
            let frac_size = size * 0.92;
            let num_box = layout_arg(ctx, num, frac_size, false);
            let den_box = layout_arg(ctx, den, frac_size, false);
            if matches!(kind, FracKind::Linear) {
                let slash = text_box(ctx, "/", size);
                return row_box(vec![
                    layout_arg(ctx, num, size, false),
                    slash,
                    layout_arg(ctx, den, size, false),
                ]);
            }
            let bar = !matches!(kind, FracKind::NoBar);
            let width = num_box.width.max(den_box.width) + size * 0.35;
            let axis = size * 0.25;
            let gap = size * 0.12;
            let ascent = axis + gap + num_box.descent + num_box.ascent;
            let descent = (-axis).max(0.0) + gap + den_box.ascent + den_box.descent;
            MB {
                width,
                ascent: ascent.max(axis + gap + num_box.height() * 0.5 + size * 0.1),
                descent: descent.max(size * 0.25),
                kind: MBKind::Frac {
                    num: Box::new(num_box),
                    den: Box::new(den_box),
                    bar,
                },
            }
        }
        MNode::Script {
            kind,
            base,
            sub,
            sup,
        } => {
            let base_box = layout_arg(ctx, base, size, upright);
            let script_size = (size * 0.68).max(6.0);
            let sub_box = if sub.is_empty() {
                None
            } else {
                Some(Box::new(layout_arg(ctx, sub, script_size, false)))
            };
            let sup_box = if sup.is_empty() {
                None
            } else {
                Some(Box::new(layout_arg(ctx, sup, script_size, false)))
            };
            let shift_up = size * 0.4;
            let shift_down = size * 0.22;
            let script_width = sub_box
                .as_ref()
                .map(|b| b.width)
                .unwrap_or(0.0)
                .max(sup_box.as_ref().map(|b| b.width).unwrap_or(0.0));
            let pre = matches!(kind, ScriptKind::Pre);
            let gap = size * 0.04;
            MB {
                width: base_box.width + script_width + gap,
                ascent: base_box.ascent.max(
                    sup_box
                        .as_ref()
                        .map(|b| shift_up + b.ascent)
                        .unwrap_or(0.0),
                ),
                descent: base_box.descent.max(
                    sub_box
                        .as_ref()
                        .map(|b| shift_down + b.descent)
                        .unwrap_or(0.0),
                ),
                kind: MBKind::Script {
                    base: Box::new(base_box),
                    sub: sub_box,
                    sup: sup_box,
                    shift_up,
                    shift_down,
                    pre,
                },
            }
        }
        MNode::Rad {
            deg,
            deg_hide,
            e,
            ..
        } => {
            let body = layout_arg(ctx, e, size, upright);
            let deg_box = if !deg_hide && !deg.is_empty() {
                Some(Box::new(layout_arg(ctx, deg, size * 0.58, false)))
            } else {
                None
            };
            let radical_width = size * 0.58;
            let deg_w = deg_box.as_ref().map(|d| d.width).unwrap_or(0.0);
            let top = size * 0.12;
            let horizontal = body.width + size * 0.12;
            MB {
                width: radical_width + horizontal + if deg_w > 0.0 { deg_w * 0.35 } else { 0.0 },
                ascent: body.ascent + top + size * 0.06,
                descent: body.descent,
                kind: MBKind::Radical {
                    body: Box::new(body),
                    deg: deg_box,
                    radical_width,
                    top,
                },
            }
        }
        MNode::Delim {
            beg,
            end,
            sep,
            elems,
            ..
        } => {
            let elems_boxes: Vec<MB> = elems
                .iter()
                .map(|elem| layout_arg(ctx, elem, size, false))
                .collect();
            let content_ascent = elems_boxes.iter().map(|b| b.ascent).fold(0.0, f32::max);
            let content_descent = elems_boxes.iter().map(|b| b.descent).fold(0.0, f32::max);
            let content_height = content_ascent + content_descent;
            let mut content = Vec::new();
            for (index, item) in elems_boxes.into_iter().enumerate() {
                content.push(item);
                if index + 1 < elems.len() {
                    if let Some(sep_char) = *sep {
                        content.push(text_box(ctx, &sep_char.to_string(), size));
                    }
                }
            }
            let inner = if content.len() == 1 {
                content.remove(0)
            } else {
                row_box(content)
            };
            let glyph_size =
                (size * (1.0 + (content_height / (size * 1.5)).max(0.0))).min(size * 2.8);
            let make_glyph = |c: char| -> DelimGlyph {
                let body = text_box(ctx, &c.to_string(), glyph_size.max(size));
                let content_center = (content_descent - content_ascent) * 0.5;
                let glyph_center = (body.descent - body.ascent) * 0.5;
                let shift = content_center - glyph_center;
                DelimGlyph {
                    body: Box::new(body),
                    shift,
                }
            };
            let open = beg.map(make_glyph);
            let close = end.map(make_glyph);
            let open_w = open.as_ref().map(|g| g.body.width).unwrap_or(0.0);
            let close_w = close.as_ref().map(|g| g.body.width).unwrap_or(0.0);
            let mut box_ascent = content_ascent;
            let mut box_descent = content_descent;
            if let Some(g) = &open {
                box_ascent = box_ascent.max(g.body.ascent - g.shift);
                box_descent = box_descent.max(g.body.descent + g.shift);
            }
            if let Some(g) = &close {
                box_ascent = box_ascent.max(g.body.ascent - g.shift);
                box_descent = box_descent.max(g.body.descent + g.shift);
            }
            let gap = size * 0.07;
            MB {
                width: open_w + inner.width + close_w + gap * 2.0,
                ascent: box_ascent.max(size * 0.6),
                descent: box_descent.max(size * 0.2),
                kind: MBKind::Delim {
                    open,
                    close,
                    inner: Box::new(inner),
                    gap,
                },
            }
        }
        MNode::Nary {
            chr,
            lim_loc,
            sub,
            sup,
            e,
            ..
        } => {
            let op_size = size * 1.28;
            let op = text_box(ctx, &chr.to_string(), op_size);
            let script_size = (size * 0.66).max(6.0);
            let sub_box = if sub.is_empty() {
                None
            } else {
                Some(Box::new(layout_arg(ctx, sub, script_size, false)))
            };
            let sup_box = if sup.is_empty() {
                None
            } else {
                Some(Box::new(layout_arg(ctx, sup, script_size, false)))
            };
            let body = layout_arg(ctx, e, size, upright);
            let limits_below =
                !craft::math::math::is_integral(*chr) && !matches!(lim_loc, Some(LimLoc::SubSup));
            let shift_up = size * 0.38;
            let shift_down = size * 0.24;
            let op_width = op.width;
            let script_width = sub_box
                .as_ref()
                .map(|b| b.width)
                .unwrap_or(0.0)
                .max(sup_box.as_ref().map(|b| b.width).unwrap_or(0.0));
            let gap = size * 0.1;
            let width = if limits_below {
                op_width.max(script_width) + gap + body.width
            } else {
                op_width + script_width + gap + body.width
            };
            let mut ascent = op.ascent.max(body.ascent);
            let mut descent = op.descent.max(body.descent);
            if limits_below {
                if let Some(sup) = &sup_box {
                    ascent = ascent.max(op.ascent + sup.height() + gap * 0.3);
                }
                if let Some(sub) = &sub_box {
                    descent = descent.max(op.descent + sub.height() + gap * 0.3);
                }
            } else {
                if let Some(sup) = &sup_box {
                    ascent = ascent.max(shift_up + sup.ascent);
                }
                if let Some(sub) = &sub_box {
                    descent = descent.max(shift_down + sub.descent);
                }
            }
            MB {
                width,
                ascent,
                descent,
                kind: MBKind::Nary {
                    op: Box::new(op),
                    sub: sub_box,
                    sup: sup_box,
                    body: Box::new(body),
                    limits_below,
                    shift_up,
                    shift_down,
                    gap,
                    script_width,
                },
            }
        }
        MNode::Func { name, e } => {
            let name_box = layout_arg(ctx, name, size, true);
            let arg_box = layout_arg(ctx, e, size, upright);
            let gap = if name_box.width > 0.0 {
                size * 0.12
            } else {
                0.0
            };
            let mut items = vec![name_box];
            if gap > 0.0 {
                items.push(MB::space(gap));
            }
            items.push(arg_box);
            row_box(items)
        }
        MNode::Lim { upper, e, lim } => {
            let body = layout_arg(ctx, e, size, upright);
            let limit = layout_arg(ctx, lim, size * 0.68, false);
            let gap = size * 0.1;
            let ascent = if *upper {
                body.ascent + gap + limit.height()
            } else {
                body.ascent.max(limit.ascent)
            };
            let descent = if *upper {
                body.descent
            } else {
                body.descent + gap + limit.height()
            };
            let (over, under) = if *upper {
                (Some(Box::new(limit)), None)
            } else {
                (None, Some(Box::new(limit)))
            };
            MB {
                width: body.width.max(limit_width(&over, &under)),
                ascent,
                descent,
                kind: MBKind::Decor {
                    body: Box::new(body),
                    over,
                    under,
                    gap,
                },
            }
        }
        MNode::Acc { chr, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let accent = text_box(ctx, &chr.to_string(), size * 0.9);
            let gap = size * 0.05;
            MB {
                width: body.width.max(accent.width),
                ascent: body.ascent + gap + accent.height() * 0.6,
                descent: body.descent,
                kind: MBKind::Decor {
                    body: Box::new(body),
                    over: Some(Box::new(accent)),
                    under: None,
                    gap,
                },
            }
        }
        MNode::Bar { top, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let thickness = (size * 0.055).max(0.7);
            let gap = size * 0.1;
            MB {
                width: body.width,
                ascent: if *top {
                    body.ascent + gap + thickness
                } else {
                    body.ascent
                },
                descent: if *top {
                    body.descent
                } else {
                    body.descent + gap + thickness
                },
                kind: MBKind::Bar {
                    body: Box::new(body),
                    top: *top,
                    thickness,
                    gap,
                },
            }
        }
        MNode::BorderBox { e, .. } | MNode::Boxed { e } => {
            let body = layout_arg(ctx, e, size, upright);
            let pad = size * 0.2;
            MB {
                width: body.width + pad * 2.0,
                ascent: body.ascent + pad,
                descent: body.descent + pad,
                kind: MBKind::Boxed {
                    body: Box::new(body),
                    pad,
                },
            }
        }
        MNode::GroupChr { chr, top, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let glyph = text_box(ctx, &chr.to_string(), size * 1.2);
            let gap = size * 0.08;
            let (over, under) = if *top {
                (Some(Box::new(glyph)), None)
            } else {
                (None, Some(Box::new(glyph)))
            };
            MB {
                width: body.width.max(limit_width(&over, &under)),
                ascent: if *top {
                    body.ascent + gap + over.as_ref().map(|b| b.height()).unwrap_or(0.0)
                } else {
                    body.ascent
                },
                descent: if *top {
                    body.descent
                } else {
                    body.descent + gap + under.as_ref().map(|b| b.height()).unwrap_or(0.0)
                },
                kind: MBKind::Decor {
                    body: Box::new(body),
                    over,
                    under,
                    gap,
                },
            }
        }
        MNode::EqArr { rows } => {
            let boxes: Vec<MB> = rows
                .iter()
                .map(|row| layout_arg(ctx, row, size, false))
                .collect();
            layout_stack(boxes, size * 0.45, false)
        }
        MNode::Matrix { rows, col_jc } => {
            let cell_size = size * 0.95;
            let grid: Vec<Vec<MB>> = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| layout_arg(ctx, cell, cell_size, false))
                        .collect()
                })
                .collect();
            let cols = grid.iter().map(|row| row.len()).max().unwrap_or(0);
            let mut col_widths = vec![0.0f32; cols];
            for row in &grid {
                for (c, cell) in row.iter().enumerate() {
                    col_widths[c] = col_widths[c].max(cell.width);
                }
            }
            let col_gap = size * 0.65;
            let row_gap = size * 0.35;
            let mut row_heights = Vec::new();
            let mut row_ascents = Vec::new();
            for row in &grid {
                let ascent = row.iter().map(|cell| cell.ascent).fold(0.0, f32::max);
                let descent = row.iter().map(|cell| cell.descent).fold(0.0, f32::max);
                row_ascents.push(ascent);
                row_heights.push((ascent + descent).max(cell_size));
            }
            let width = col_widths.iter().sum::<f32>() + col_gap * cols.saturating_sub(1) as f32;
            let height = row_heights.iter().sum::<f32>()
                + row_gap * row_heights.len().saturating_sub(1) as f32;
            let mut jc = col_jc.clone();
            while jc.len() < cols {
                jc.push(ColJc::Center);
            }
            MB {
                width,
                ascent: height * 0.62,
                descent: height * 0.38,
                kind: MBKind::Matrix {
                    rows: grid,
                    col_widths,
                    row_heights,
                    row_ascents,
                    col_jc: jc,
                    col_gap,
                    row_gap,
                },
            }
        }
        MNode::Phant {
            show,
            zero_wid,
            zero_asc,
            zero_desc,
            e,
        } => {
            if !*show {
                return MB::empty();
            }
            let mut boxed = layout_arg(ctx, e, size, upright);
            if *zero_wid {
                boxed.width = 0.0;
            }
            if *zero_asc {
                boxed.ascent = 0.0;
            }
            if *zero_desc {
                boxed.descent = 0.0;
            }
            boxed
        }
    }
}

fn limit_width(over: &Option<Box<MB>>, under: &Option<Box<MB>>) -> f32 {
    over.as_ref()
        .map(|b| b.width)
        .unwrap_or(0.0)
        .max(under.as_ref().map(|b| b.width).unwrap_or(0.0))
}

struct Layout<'a> {
    fonts: &'a PdfFonts,
    pages: Vec<Vec<Op>>,
    y: f32,
}

impl<'a> Layout<'a> {
    fn new(fonts: &'a PdfFonts, notebook: &Notebook) -> Self {
        let mut layout = Layout {
            fonts,
            pages: vec![Vec::new()],
            y: MARGIN_TOP,
        };
        let title = if notebook.title.trim().is_empty() {
            "Untitled notebook".to_string()
        } else {
            notebook.title.trim().to_string()
        };
        layout.draw_text(MARGIN_X, layout.y + 18.0, &title, 21.0, C_TEXT, true);
        layout.y += 28.0;
        layout.add(Op::Line {
            x1: MARGIN_X,
            y1: layout.y,
            x2: PAGE_W - MARGIN_X,
            y2: layout.y,
            color: C_DIVIDER,
            width: 0.8,
        });
        layout.y += 14.0;
        layout
    }

    fn content_width(&self) -> f32 {
        PAGE_W - 2.0 * MARGIN_X
    }

    fn bottom(&self) -> f32 {
        PAGE_H - MARGIN_BOTTOM
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = MARGIN_TOP;
    }

    fn ensure(&mut self, needed: f32) {
        if self.y + needed > self.bottom() && self.y > MARGIN_TOP + 4.0 {
            self.new_page();
        }
    }

    fn ops(&mut self) -> &mut Vec<Op> {
        self.pages.last_mut().expect("at least one PDF page")
    }

    fn add(&mut self, op: Op) {
        self.ops().push(op);
    }

    fn draw_text(&mut self, x: f32, y: f32, text: &str, size: f32, color: Rgb, bold: bool) {
        self.add(Op::Text {
            x,
            y,
            text: text.to_string(),
            size,
            color,
            bold,
        });
    }

    fn draw_wrapped(
        &mut self,
        text: &str,
        size: f32,
        color: Rgb,
        bold: bool,
        indent: f32,
    ) {
        let face = if bold { &self.fonts.bold } else { &self.fonts.regular };
        let lines = wrap_text(face, text, size, self.content_width() - indent);
        let line_h = size * 1.42;
        let ascent = size * 0.84;
        for line in lines {
            self.ensure(line_h);
            if !line.is_empty() {
                let baseline = self.y + ascent;
                self.draw_text(MARGIN_X + indent, baseline, &line, size, color, bold);
            }
            self.y += line_h;
        }
    }

    fn draw_heading(&mut self, text: &str, level: usize) {
        let (size, before, after) = match level {
            1 => (18.0, 10.0, 6.0),
            2 => (14.5, 9.0, 5.0),
            _ => (12.5, 8.0, 4.0),
        };
        self.y += before;
        self.draw_wrapped(text, size, C_TEXT, true, 0.0);
        self.y += after;
    }

    fn draw_code_block(&mut self, source: &str) {
        let size = 9.0;
        let line_h = size * 1.4;
        let max_width = self.content_width() - 22.0;
        let face = &self.fonts.regular;
        let mut lines: Vec<String> = Vec::new();
        for raw in source.lines() {
            if raw.trim().is_empty() {
                lines.push(String::new());
                continue;
            }
            if face.measure(raw, size) <= max_width {
                lines.push(raw.to_string());
            } else {
                let mut chunk = String::new();
                for ch in raw.chars() {
                    let test = format!("{chunk}{ch}");
                    if !chunk.is_empty() && face.measure(&test, size) > max_width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                if !chunk.is_empty() {
                    lines.push(chunk);
                }
            }
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        let max_lines = ((self.bottom() - MARGIN_TOP - 20.0) / line_h).floor().max(1.0) as usize;
        for chunk in lines.chunks(max_lines) {
            let box_h = chunk.len() as f32 * line_h + 14.0;
            self.ensure(box_h);
            let top = self.y;
            let x = MARGIN_X;
            let width = self.content_width();
            self.add(Op::Rect {
                x,
                y: top,
                w: width,
                h: box_h,
                fill: Some(C_SUNKEN),
                stroke: Some((C_BORDER, 0.6)),
            });
            for (index, line) in chunk.iter().enumerate() {
                if !line.is_empty() {
                    let baseline = top + 7.0 + index as f32 * line_h + size * 0.84;
                    self.draw_text(x + 9.0, baseline, line, size, C_TEXT, false);
                }
            }
            self.y += box_h + 4.0;
        }
    }

    fn draw_code_fence(&mut self, lines: &[&str]) {
        let source = lines.join("\n");
        self.draw_code_block(&source);
    }

    fn draw_formula(&mut self, latex: &str, fallback: &str, size: f32) {
        let nodes = parse_latex(latex);
        if nodes.is_empty() {
            let text = if fallback.is_empty() { latex } else { fallback };
            self.draw_wrapped(text, 10.0, C_TEXT, false, 0.0);
            return;
        }
        let ctx = MathCtx { fonts: self.fonts };
        let mut boxed = layout_arg(&ctx, &nodes, size, false);
        let max_width = self.content_width() - 8.0;
        if boxed.width > max_width && boxed.width > 0.0 {
            let factor = (max_width / boxed.width).clamp(0.35, 1.0);
            boxed = layout_arg(&ctx, &nodes, (size * factor).max(6.0), false);
        }
        let total_h = boxed.height() + 14.0;
        self.ensure(total_h);
        let x = MARGIN_X + ((self.content_width() - boxed.width) * 0.5).max(0.0);
        let baseline = self.y + 7.0 + boxed.ascent;
        let mut ops = Vec::new();
        boxed.emit(&mut ops, x, baseline, C_TEXT);
        self.ops().extend(ops);
        self.y += total_h;
    }

    fn draw_markdown(&mut self, source: &str) {
        let mut lines = source.lines().peekable();
        let mut in_code = false;
        let mut code_lines: Vec<&str> = Vec::new();
        let mut bullet_open = false;
        while let Some(line) = lines.next() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") {
                if in_code {
                    self.draw_code_fence(&code_lines);
                    code_lines.clear();
                    in_code = false;
                } else {
                    in_code = true;
                }
                continue;
            }
            if in_code {
                code_lines.push(line);
                continue;
            }
            if trimmed.is_empty() {
                bullet_open = false;
                self.y += 5.0;
                continue;
            }
            if trimmed.starts_with("$$") {
                let mut formula = trimmed.trim_start_matches("$$").to_string();
                if let Some((left, _)) = formula.split_once("$$") {
                    formula = left.to_string();
                } else {
                    while let Some(next) = lines.next() {
                        if let Some((left, _)) = next.split_once("$$") {
                            formula.push_str(left);
                            break;
                        }
                        formula.push('\n');
                        formula.push_str(next);
                    }
                }
                self.draw_formula(&formula, &formula, 12.0);
                self.y += 4.0;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("### ") {
                bullet_open = false;
                self.draw_heading(&inline_text(rest), 3);
            } else if let Some(rest) = trimmed.strip_prefix("## ") {
                bullet_open = false;
                self.draw_heading(&inline_text(rest), 2);
            } else if let Some(rest) = trimmed.strip_prefix("# ") {
                bullet_open = false;
                self.draw_heading(&inline_text(rest), 1);
            } else if let Some(rest) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                bullet_open = true;
                self.draw_wrapped(&format!("• {}", inline_text(rest)), 10.2, C_TEXT, false, 12.0);
            } else {
                let _ = bullet_open;
                self.draw_wrapped(&inline_text(trimmed), 10.2, C_TEXT, false, 0.0);
            }
        }
        if in_code && !code_lines.is_empty() {
            self.draw_code_fence(&code_lines);
        }
    }

    fn draw_plot(&mut self, spec: &PlotSpec) {
        match spec {
            PlotSpec::Plot2D(data) => {
                let height = 252.0;
                self.ensure(height + 6.0);
                let top = self.y;
                let mut ops = Vec::new();
                draw_plot_2d(
                    self.fonts,
                    &mut ops,
                    data,
                    MARGIN_X,
                    top,
                    self.content_width(),
                    height,
                );
                self.ops().extend(ops);
                self.y += height + 7.0;
            }
            PlotSpec::Plot3D(data) => {
                let height = 292.0;
                self.ensure(height + 6.0);
                let top = self.y;
                let mut ops = Vec::new();
                draw_plot_3d(
                    self.fonts,
                    &mut ops,
                    data,
                    MARGIN_X,
                    top,
                    self.content_width(),
                    height,
                );
                self.ops().extend(ops);
                self.y += height + 7.0;
            }
        }
    }

    fn draw_output(&mut self, out: &StoredOutput) {
        match out.kind.as_str() {
            "status" => {
                self.draw_wrapped(&out.text, 9.2, C_MUTED, false, 0.0);
                self.y += 2.0;
            }
            "plot2d" | "plot3d" => {
                if let Some(spec) = &out.plot {
                    self.draw_plot(spec);
                } else if !out.text.is_empty() {
                    self.draw_wrapped(&out.text, 9.2, C_MUTED, false, 0.0);
                }
            }
            _ => {
                if !out.latex.is_empty() {
                    self.draw_formula(&out.latex, &out.text, 12.0);
                } else if !out.text.is_empty() {
                    self.draw_wrapped(&out.text, 10.0, C_TEXT, false, 0.0);
                }
                self.y += 4.0;
            }
        }
    }

    fn draw_cell(&mut self, index: usize, cell: &Cell) {
        match cell.kind {
            CellKind::Markdown => {
                self.draw_markdown(&cell.source);
                self.y += 6.0;
            }
            CellKind::Input => {
                self.ensure(22.0);
                let label = format!("In [{}]", index + 1);
                self.draw_text(MARGIN_X, self.y + 10.0, &label, 9.0, C_ACCENT, true);
                self.y += 16.0;
                self.draw_code_block(&cell.source);
                self.y += 2.0;
                for out in &cell.outputs {
                    self.draw_output(out);
                }
                if let Some(error) = &cell.error {
                    self.draw_wrapped(&format!("Error: {error}"), 9.2, C_RED, false, 0.0);
                    self.y += 3.0;
                }
                self.y += 8.0;
            }
        }
    }

    fn finish(mut self, fonts: &PdfFonts, title: &str) -> Result<Vec<u8>, String> {
        let page_count = self.pages.len();
        for (index, ops) in self.pages.iter_mut().enumerate() {
            let footer = format!("MathCraft · {} / {}", index + 1, page_count);
            let w = fonts.regular.measure(&footer, 7.5);
            ops.push(Op::Text {
                x: PAGE_W - MARGIN_X - w,
                y: PAGE_H - 24.0,
                text: footer,
                size: 7.5,
                color: C_FAINT,
                bold: false,
            });
        }
        let mut metadata = Metadata::default();
        metadata.creator = "MathCraft".to_string();
        metadata.producer = "MathCraft".to_string();
        metadata.title = Some(title.to_string());
        let settings = krilla::SerializeSettings {
            enable_tagging: false,
            ..Default::default()
        };
        let mut writer = Writer::new(settings, metadata);
        {
            let document = writer.document_mut();
            for ops in &self.pages {
                let settings = PageSettings::from_wh(PAGE_W, PAGE_H)
                    .ok_or_else(|| "invalid PDF page size".to_string())?;
                let mut page = document.start_page_with(settings);
                let mut surface = page.surface();
                for op in ops {
                    render_op(&mut surface, fonts, op);
                }
                surface.finish();
                page.finish();
            }
        }
        writer.finish().map_err(|e| e.to_string())
    }
}

pub(crate) fn series_colors() -> [[u8; 3]; 8] {
    SERIES
}

/// Render a notebook to a multipage A4 PDF with selectable text, vector plots and math.
pub fn notebook_to_pdf(notebook: &Notebook) -> Result<Vec<u8>, String> {
    let fonts = PdfFonts::load()?;
    let mut layout = Layout::new(&fonts, notebook);
    for (index, cell) in notebook.cells.iter().enumerate() {
        layout.draw_cell(index, cell);
    }
    let title = if notebook.title.trim().is_empty() {
        "Untitled notebook".to_string()
    } else {
        notebook.title.trim().to_string()
    };
    layout.finish(&fonts, &title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::welcome_notebook;

    #[test]
    fn pdf_export_contains_notebook_pages_and_plots() {
        let notebook = welcome_notebook();
        let bytes = notebook_to_pdf(&notebook).expect("PDF export");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 5_000);
    }
}
