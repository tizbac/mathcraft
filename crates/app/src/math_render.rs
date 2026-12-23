//! A compact, KaTeX-inspired math typesetter for egui.
//!
//! Formulas are parsed with storytold's `craft-math` LaTeX reader into its OMML-style tree and
//! then laid out here: fractions get rules, radicals grow over their body, scripts are raised and
//! lowered, matrices get aligned columns, and delimiters stretch to their contents.

use std::sync::Arc;

use craft::egui::text::{LayoutJob, TextFormat};
use craft::egui::{
    Color32, FontFamily, FontId, Galley, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2,
    vec2,
};
use craft::math::math::{ColJc, FracKind, LimLoc, ScriptKind};
use craft::math::{Arg, MNode, math_latex};

#[derive(Clone)]
struct MBox {
    width: f32,
    ascent: f32,
    descent: f32,
    kind: MBoxKind,
}

#[derive(Clone)]
enum MBoxKind {
    Empty,
    Space,
    Text(Arc<Galley>),
    Row(Vec<MBox>),
    Frac {
        num: Box<MBox>,
        den: Box<MBox>,
        bar: bool,
    },
    Script {
        base: Box<MBox>,
        sub: Option<Box<MBox>>,
        sup: Option<Box<MBox>>,
        shift_up: f32,
        shift_down: f32,
        pre: bool,
    },
    Radical {
        body: Box<MBox>,
        deg: Option<Box<MBox>>,
        radical_width: f32,
        top: f32,
    },
    Delim {
        open: Option<GlyphBox>,
        close: Option<GlyphBox>,
        elems: Vec<MBox>,
    },
    Nary {
        op: Box<MBox>,
        sub: Option<Box<MBox>>,
        sup: Option<Box<MBox>>,
        body: Box<MBox>,
        limits_below: bool,
        shift_up: f32,
        shift_down: f32,
    },
    Decor {
        body: Box<MBox>,
        over: Option<Box<MBox>>,
        under: Option<Box<MBox>>,
        gap: f32,
    },
    Bar {
        body: Box<MBox>,
        top: bool,
        thickness: f32,
        gap: f32,
    },
    Boxed {
        body: Box<MBox>,
        pad: f32,
    },
    Matrix {
        rows: Vec<Vec<MBox>>,
        col_widths: Vec<f32>,
        row_heights: Vec<f32>,
        row_ascents: Vec<f32>,
        col_jc: Vec<ColJc>,
        col_gap: f32,
        row_gap: f32,
    },
    Stack {
        rows: Vec<MBox>,
        gap: f32,
        align_center: bool,
        uniform: bool,
    },
}

#[derive(Clone)]
struct GlyphBox {
    galley: Arc<Galley>,
    width: f32,
    ascent: f32,
    descent: f32,
    shift: f32,
}

impl MBox {
    fn empty() -> Self {
        MBox {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            kind: MBoxKind::Empty,
        }
    }

    fn space(width: f32) -> Self {
        MBox {
            width,
            ascent: 0.0,
            descent: 0.0,
            kind: MBoxKind::Space,
        }
    }

    fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    fn paint(&self, painter: &Painter, x: f32, baseline: f32, color: Color32) {
        match &self.kind {
            MBoxKind::Empty | MBoxKind::Space => {}
            MBoxKind::Text(galley) => {
                painter.galley(pos2(x, baseline - self.ascent), galley.clone(), color);
            }
            MBoxKind::Row(items) => {
                let mut cx = x;
                for item in items {
                    item.paint(painter, cx, baseline, color);
                    cx += item.width;
                }
            }
            MBoxKind::Frac { num, den, bar } => {
                let width = self.width.max(num.width).max(den.width);
                let axis = baseline - self.axis_offset();
                let num_baseline = axis - self.gap() - num.descent;
                let den_baseline = axis + self.gap() + den.ascent;
                num.paint(painter, x + (width - num.width) * 0.5, num_baseline, color);
                den.paint(painter, x + (width - den.width) * 0.5, den_baseline, color);
                if *bar {
                    let stroke = Stroke::new(self.thickness(), color);
                    let y = axis;
                    let x0 = x + self.side_pad();
                    let x1 = x + width - self.side_pad();
                    painter.line_segment([pos2(x0, y), pos2(x1, y)], stroke);
                } else {
                    let stroke = Stroke::new(self.thickness(), color);
                    painter.line_segment(
                        [pos2(x, axis), pos2(x + width, axis)],
                        Stroke::new(0.0, Color32::TRANSPARENT),
                    );
                    let _ = stroke;
                }
            }
            MBoxKind::Script {
                base,
                sub,
                sup,
                shift_up,
                shift_down,
                pre,
            } => {
                let (base_x, script_x) = if *pre {
                    let script_w = sub
                        .as_ref()
                        .map(|b| b.width)
                        .unwrap_or(0.0)
                        .max(sup.as_ref().map(|b| b.width).unwrap_or(0.0));
                    (x + script_w + self.script_gap(), x)
                } else {
                    (x, x + base.width + self.script_gap() * 0.5)
                };
                base.paint(painter, base_x, baseline, color);
                if let Some(sub) = sub {
                    sub.paint(painter, script_x, baseline + shift_down, color);
                }
                if let Some(sup) = sup {
                    sup.paint(painter, script_x, baseline - shift_up, color);
                }
            }
            MBoxKind::Radical {
                body,
                deg,
                radical_width,
                top,
            } => {
                let b_top = baseline - self.ascent;
                let b_bottom = baseline + self.descent;
                let stroke = Stroke::new((self.font_size_hint() * 0.055).max(1.0), color);
                let left = x + 0.02 * self.font_size_hint();
                let bottom_y = baseline + body.descent * 0.35;
                let tick = x + radical_width * 0.22;
                let elbow = x + radical_width * 0.48;
                let top_y = baseline - body.ascent - *top;
                let points = vec![
                    pos2(left, baseline - self.font_size_hint() * 0.08),
                    pos2(tick, bottom_y),
                    pos2(elbow, top_y),
                    pos2(x + radical_width, top_y),
                    pos2(x + self.width, top_y),
                ];
                painter.add(Shape::line(points, stroke));
                let _ = (b_top, b_bottom);
                body.paint(painter, x + radical_width, baseline, color);
                if let Some(deg) = deg {
                    deg.paint(
                        painter,
                        x + radical_width * 0.15,
                        baseline - self.font_size_hint() * 0.52,
                        color,
                    );
                }
            }
            MBoxKind::Delim { open, close, elems } => {
                let mut cx = x;
                let gap = self.gap();
                if let Some(glyph) = open {
                    glyph.paint(painter, cx, baseline, color);
                    cx += glyph.width + gap;
                }
                for (i, elem) in elems.iter().enumerate() {
                    elem.paint(painter, cx, baseline, color);
                    cx += elem.width;
                    if i + 1 < elems.len() {
                        cx += gap * 0.8;
                    }
                }
                if let Some(glyph) = close {
                    glyph.paint(painter, cx + gap, baseline, color);
                }
            }
            MBoxKind::Nary {
                op,
                sub,
                sup,
                body,
                limits_below,
                shift_up,
                shift_down,
            } => {
                if *limits_below {
                    let width = self.width.max(op.width);
                    op.paint(painter, x + (width - op.width) * 0.5, baseline, color);
                    if let Some(sup) = sup {
                        let y = baseline - op.ascent - sup.descent - *shift_up * 0.2;
                        sup.paint(painter, x + (width - sup.width) * 0.5, y, color);
                    }
                    if let Some(sub) = sub {
                        let y = baseline + op.descent + sub.ascent + *shift_down * 0.2;
                        sub.paint(painter, x + (width - sub.width) * 0.5, y, color);
                    }
                    body.paint(painter, x + width + self.gap(), baseline, color);
                } else {
                    op.paint(painter, x, baseline, color);
                    let script_x = x + op.width + self.script_gap() * 0.3;
                    if let Some(sup) = sup {
                        sup.paint(painter, script_x, baseline - *shift_up, color);
                    }
                    if let Some(sub) = sub {
                        sub.paint(painter, script_x, baseline + *shift_down, color);
                    }
                    body.paint(
                        painter,
                        script_x + self.script_width().max(0.0) + self.gap() * 0.5,
                        baseline,
                        color,
                    );
                }
            }
            MBoxKind::Decor {
                body,
                over,
                under,
                gap,
            } => {
                let width = self.width;
                body.paint(painter, x + (width - body.width) * 0.5, baseline, color);
                if let Some(over) = over {
                    let over_baseline = baseline - body.ascent - *gap - over.descent;
                    over.paint(
                        painter,
                        x + (width - over.width) * 0.5,
                        over_baseline,
                        color,
                    );
                }
                if let Some(under) = under {
                    let under_baseline = baseline + body.descent + *gap + under.ascent;
                    under.paint(
                        painter,
                        x + (width - under.width) * 0.5,
                        under_baseline,
                        color,
                    );
                }
            }
            MBoxKind::Bar {
                body,
                top,
                thickness,
                gap,
            } => {
                body.paint(painter, x, baseline, color);
                let y = if *top {
                    baseline - body.ascent - *gap
                } else {
                    baseline + body.descent + *gap
                };
                painter.line_segment(
                    [pos2(x, y), pos2(x + body.width, y)],
                    Stroke::new(*thickness, color),
                );
            }
            MBoxKind::Boxed { body, pad } => {
                let rect = Rect::from_min_max(
                    pos2(x, baseline - self.ascent),
                    pos2(x + self.width, baseline + self.descent),
                );
                painter.rect_stroke(
                    rect,
                    1.0,
                    Stroke::new(1.0, color),
                    craft::egui::StrokeKind::Inside,
                );
                body.paint(painter, x + *pad, baseline, color);
            }
            MBoxKind::Matrix {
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
                        cell.paint(painter, cx + dx, row_baseline, color);
                        cx += cw + *col_gap;
                    }
                    y_top += row_heights.get(r).copied().unwrap_or(row_ascent) + *row_gap;
                }
            }
            MBoxKind::Stack {
                rows,
                gap,
                align_center,
                uniform,
            } => {
                let mut y_top = baseline - self.ascent;
                for (_i, row) in rows.iter().enumerate() {
                    let (ascent, _) = if *uniform {
                        let h = self.height() / rows.len().max(1) as f32;
                        (h - *gap, 0.0)
                    } else {
                        (row.ascent, row.descent)
                    };
                    let row_width = if *uniform {
                        self.width
                    } else {
                        rows.iter().map(|r| r.width).fold(0.0, f32::max)
                    };
                    let _ = row_width;
                    let xoff = if *align_center {
                        (self.width - row.width) * 0.5
                    } else {
                        0.0
                    };
                    row.paint(painter, x + xoff.max(0.0), y_top + ascent, color);
                    y_top += row.height() + *gap;
                }
            }
        }
    }

    // Small helpers that recover layout parameters without threading the font size through every
    // paint call.
    fn font_size_hint(&self) -> f32 {
        match &self.kind {
            MBoxKind::Text(galley) => galley
                .job
                .sections
                .first()
                .map(|s| s.format.font_id.size)
                .unwrap_or(16.0),
            MBoxKind::Radical { body, .. } => body.font_size_hint(),
            MBoxKind::Frac { num, den, .. } => num.font_size_hint().max(den.font_size_hint()),
            MBoxKind::Script { base, .. } => base.font_size_hint(),
            MBoxKind::Delim { elems, .. } => {
                elems.first().map(|e| e.font_size_hint()).unwrap_or(16.0)
            }
            MBoxKind::Decor { body, .. } => body.font_size_hint(),
            MBoxKind::Bar { body, .. } => body.font_size_hint(),
            MBoxKind::Boxed { body, .. } => body.font_size_hint(),
            MBoxKind::Row(items) => items.first().map(|i| i.font_size_hint()).unwrap_or(16.0),
            MBoxKind::Nary { op, .. } => op.font_size_hint(),
            MBoxKind::Matrix { rows, .. } => rows
                .first()
                .and_then(|r| r.first())
                .map(|c| c.font_size_hint())
                .unwrap_or(16.0),
            MBoxKind::Stack { rows, .. } => {
                rows.first().map(|c| c.font_size_hint()).unwrap_or(16.0)
            }
            MBoxKind::Empty | MBoxKind::Space => 16.0,
        }
    }

    fn axis_offset(&self) -> f32 {
        (self.font_size_hint() * 0.25).max(2.0)
    }

    fn gap(&self) -> f32 {
        (self.font_size_hint() * 0.12).max(1.0)
    }

    fn side_pad(&self) -> f32 {
        (self.font_size_hint() * 0.14).max(1.0)
    }

    fn thickness(&self) -> f32 {
        (self.font_size_hint() * 0.045).max(1.0)
    }

    fn script_gap(&self) -> f32 {
        (self.font_size_hint() * 0.05).max(0.5)
    }

    fn script_width(&self) -> f32 {
        match &self.kind {
            MBoxKind::Nary { sub, sup, .. } => sub
                .as_ref()
                .map(|b| b.width)
                .unwrap_or(0.0)
                .max(sup.as_ref().map(|b| b.width).unwrap_or(0.0)),
            _ => 0.0,
        }
    }
}

impl GlyphBox {
    fn paint(&self, painter: &Painter, x: f32, baseline: f32, color: Color32) {
        painter.galley(
            pos2(x, baseline + self.shift - self.ascent),
            self.galley.clone(),
            color,
        );
    }
}

struct MathLayout<'a> {
    ui: &'a Ui,
    color: Color32,
}

fn text_box(ctx: &MathLayout<'_>, text: &str, size: f32, italics: bool) -> MBox {
    if text.is_empty() {
        return MBox::empty();
    }
    let font = FontId::new(size.max(6.0), FontFamily::Proportional);
    let mut job = LayoutJob::default();
    let format = TextFormat {
        font_id: font,
        color: ctx.color,
        italics,
        ..Default::default()
    };
    job.append(text, 0.0, format);
    let galley = ctx.ui.painter().layout_job(job);
    let ascent = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .map(|glyph| glyph.font_ascent)
        .unwrap_or(size * 0.78);
    let descent = (galley.size().y - ascent).max(size * 0.2);
    let width = galley.size().x.max(0.0);
    MBox {
        width,
        ascent,
        descent,
        kind: MBoxKind::Text(galley),
    }
}

fn space_box(width: f32) -> MBox {
    MBox::space(width)
}

fn row_box(items: Vec<MBox>) -> MBox {
    let mut width = 0.0;
    let mut ascent: f32 = 0.0;
    let mut descent: f32 = 0.0;
    for item in &items {
        width += item.width;
        ascent = ascent.max(item.ascent);
        descent = descent.max(item.descent);
    }
    MBox {
        width,
        ascent,
        descent,
        kind: MBoxKind::Row(items),
    }
}

fn is_binary_op(c: char) -> bool {
    matches!(
        c,
        '+' | '-'
            | '='
            | '<'
            | '>'
            | '±'
            | '∓'
            | '≤'
            | '≥'
            | '≠'
            | '≈'
            | '≡'
            | '→'
            | '←'
            | '⇒'
            | '⇔'
    )
}

fn run_text_box(ctx: &MathLayout<'_>, text: &str, size: f32, italics: bool) -> MBox {
    // Insert thin operator spacing around binary operators, as a math typesetter does.
    let mut parts: Vec<MBox> = Vec::new();
    let mut current = String::new();
    let mut prev_significant: Option<char> = None;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let is_binary = is_binary_op(c)
            && !matches!(c, '+' | '-' if prev_significant.is_none() || prev_significant.is_some_and(|p| is_binary_op(p) || p == '(' || p == '[' || p == ',' || p == '^' || p == '_'));
        if is_binary || c == ',' {
            if !current.is_empty() {
                parts.push(text_box(ctx, &current, size, italics));
                current.clear();
            }
            let op = text_box(ctx, &c.to_string(), size, false);
            if is_binary {
                parts.push(space_box(size * 0.16));
            }
            parts.push(op);
            parts.push(space_box(if c == ',' { size * 0.1 } else { size * 0.16 }));
            prev_significant = Some(c);
        } else {
            current.push(c);
            if !c.is_whitespace() {
                prev_significant = Some(c);
            }
        }
        let _ = i;
    }
    if !current.is_empty() {
        parts.push(text_box(ctx, &current, size, italics));
    }
    if parts.is_empty() {
        text_box(ctx, text, size, italics)
    } else if parts.len() == 1 {
        parts.remove(0)
    } else {
        row_box(parts)
    }
}

fn operator_spacing(node: &MNode) -> Option<f32> {
    if let MNode::Run(run) = node {
        let t = run.text.trim();
        if t.len() == 1 {
            let c = t.chars().next().unwrap_or(' ');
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

fn layout_arg(ctx: &MathLayout<'_>, nodes: &Arg, size: f32, upright: bool) -> MBox {
    let mut items: Vec<MBox> = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let spacing = operator_spacing(node);
        if spacing.is_some() && i > 0 {
            items.push(space_box(size * spacing.unwrap_or(0.0)));
        }
        let b = layout_node(ctx, node, size, upright);
        if b.width > 0.0 || b.height() > 0.0 {
            items.push(b);
        }
        if let Some(amount) = spacing {
            if i + 1 < nodes.len() {
                items.push(space_box(size * amount));
            }
        }
    }
    if items.is_empty() {
        MBox::empty()
    } else if items.len() == 1 {
        items.remove(0)
    } else {
        row_box(items)
    }
}

fn layout_node(ctx: &MathLayout<'_>, node: &MNode, size: f32, upright: bool) -> MBox {
    match node {
        MNode::Run(run) => {
            let italic = !upright
                && !run.nor
                && run.sty.is_none()
                && !run.text.is_empty()
                && run.text.chars().all(|c| c.is_alphabetic())
                && run.text.chars().count() <= 4;
            let run_size = run.size.unwrap_or(size);
            run_text_box(ctx, &run.text, run_size, italic)
        }
        MNode::Frac { kind, num, den } => {
            let frac_size = size * 0.92;
            let num_box = layout_arg(ctx, num, frac_size, false);
            let den_box = layout_arg(ctx, den, frac_size, false);
            if matches!(kind, FracKind::Linear) {
                let slash = text_box(ctx, "/", size, false);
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
            let ascent = ascent.max(axis + gap + num_box.height() * 0.5 + size * 0.1);
            let descent = descent.max(size * 0.25);
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Frac {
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
            let script_size = (size * 0.68).max(7.0);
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
            let script_w = sub_box
                .as_ref()
                .map(|b| b.width)
                .unwrap_or(0.0)
                .max(sup_box.as_ref().map(|b| b.width).unwrap_or(0.0));
            let pre = matches!(kind, ScriptKind::Pre);
            let gap = size * 0.04;
            let width = base_box.width + script_w + gap;
            let ascent = base_box
                .ascent
                .max(sup_box.as_ref().map(|b| shift_up + b.ascent).unwrap_or(0.0));
            let descent = base_box.descent.max(
                sub_box
                    .as_ref()
                    .map(|b| shift_down + b.descent)
                    .unwrap_or(0.0),
            );
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Script {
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
            deg, deg_hide, e, ..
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
            let width = radical_width + horizontal + if deg_w > 0.0 { deg_w * 0.35 } else { 0.0 };
            let ascent = body.ascent + top + size * 0.06;
            let descent = body.descent;
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Radical {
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
            let elems_boxes: Vec<MBox> = elems
                .iter()
                .map(|e| layout_arg(ctx, e, size, false))
                .collect();
            let content_ascent = elems_boxes.iter().map(|b| b.ascent).fold(0.0, f32::max);
            let content_descent = elems_boxes.iter().map(|b| b.descent).fold(0.0, f32::max);
            let content_height = content_ascent + content_descent;
            let sep_char = *sep;
            let mut content = Vec::new();
            for (i, item) in elems_boxes.into_iter().enumerate() {
                content.push(item);
                if i + 1 < elems.len() {
                    if let Some(sep) = sep_char {
                        content.push(text_box(ctx, &sep.to_string(), size, false));
                    }
                }
            }
            // If the parser kept the separators inside a single run, there is nothing extra to add.
            let inner = if content.len() == 1 {
                content.remove(0)
            } else {
                row_box(content)
            };
            let glyph_size =
                (size * (1.0 + (content_height / (size * 1.5)).max(0.0))).min(size * 3.2);
            let make_glyph = |c: char| -> GlyphBox {
                let font = FontId::new(glyph_size.max(size), FontFamily::Proportional);
                let mut job = LayoutJob::default();
                job.append(
                    &c.to_string(),
                    0.0,
                    TextFormat {
                        font_id: font,
                        color: ctx.color,
                        ..Default::default()
                    },
                );
                let galley = ctx.ui.painter().layout_job(job);
                let ascent = galley
                    .rows
                    .first()
                    .and_then(|r| r.glyphs.first())
                    .map(|g| g.font_ascent)
                    .unwrap_or(glyph_size * 0.78);
                let descent = (galley.size().y - ascent).max(glyph_size * 0.2);
                let width = galley.size().x.max(0.0);
                let content_center = (content_descent - content_ascent) * 0.5;
                let glyph_center = (descent - ascent) * 0.5;
                let shift = content_center - glyph_center;
                GlyphBox {
                    galley,
                    width,
                    ascent,
                    descent,
                    shift,
                }
            };
            let open = beg.map(|c| make_glyph(c));
            let close = end.map(|c| make_glyph(c));
            let open_w = open.as_ref().map(|g| g.width).unwrap_or(0.0);
            let close_w = close.as_ref().map(|g| g.width).unwrap_or(0.0);
            let mut box_ascent = content_ascent;
            let mut box_descent = content_descent;
            if let Some(g) = &open {
                box_ascent = box_ascent.max(g.ascent - g.shift);
                box_descent = box_descent.max(g.descent + g.shift);
            }
            if let Some(g) = &close {
                box_ascent = box_ascent.max(g.ascent - g.shift);
                box_descent = box_descent.max(g.descent + g.shift);
            }
            let gap = size * 0.07;
            let width = open_w + inner.width + close_w + gap * 2.0;
            MBox {
                width,
                ascent: box_ascent.max(size * 0.6),
                descent: box_descent.max(size * 0.2),
                kind: MBoxKind::Delim {
                    open,
                    close,
                    elems: vec![inner],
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
            let op = text_box(ctx, &chr.to_string(), op_size, false);
            let script_size = (size * 0.66).max(7.0);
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
            let script_w = sub_box
                .as_ref()
                .map(|b| b.width)
                .unwrap_or(0.0)
                .max(sup_box.as_ref().map(|b| b.width).unwrap_or(0.0));
            let gap = size * 0.1;
            let width = if limits_below {
                op_width.max(script_w) + gap + body.width
            } else {
                op_width + script_w + gap + body.width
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
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Nary {
                    op: Box::new(op),
                    sub: sub_box,
                    sup: sup_box,
                    body: Box::new(body),
                    limits_below,
                    shift_up,
                    shift_down,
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
                items.push(space_box(gap));
            }
            items.push(arg_box);
            row_box(items)
        }
        MNode::Lim { upper, e, lim } => {
            let body = layout_arg(ctx, e, size, upright);
            let limit = layout_arg(ctx, lim, size * 0.68, false);
            let gap = size * 0.1;
            let width = body.width.max(limit.width);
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
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Decor {
                    body: Box::new(body),
                    over,
                    under,
                    gap,
                },
            }
        }
        MNode::Acc { chr, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let accent = text_box(ctx, &chr.to_string(), size * 0.9, false);
            let gap = size * 0.05;
            let width = body.width.max(accent.width);
            MBox {
                width,
                ascent: body.ascent + gap + accent.height() * 0.6,
                descent: body.descent,
                kind: MBoxKind::Decor {
                    body: Box::new(body),
                    over: Some(Box::new(accent)),
                    under: None,
                    gap,
                },
            }
        }
        MNode::Bar { top, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let thickness = (size * 0.055).max(1.0);
            let gap = size * 0.1;
            let ascent = if *top {
                body.ascent + gap + thickness
            } else {
                body.ascent
            };
            let descent = if *top {
                body.descent
            } else {
                body.descent + gap + thickness
            };
            MBox {
                width: body.width,
                ascent,
                descent,
                kind: MBoxKind::Bar {
                    body: Box::new(body),
                    top: *top,
                    thickness,
                    gap,
                },
            }
        }
        MNode::BorderBox { e, strike, .. } => {
            let body = layout_arg(ctx, e, size, upright);
            let pad = size * 0.2;
            let extra = if strike.iter().any(|s| *s) {
                size * 0.06
            } else {
                0.0
            };
            let _ = strike;
            MBox {
                width: body.width + pad * 2.0,
                ascent: body.ascent + pad + extra,
                descent: body.descent + pad + extra,
                kind: MBoxKind::Boxed {
                    body: Box::new(body),
                    pad,
                },
            }
        }
        MNode::Boxed { e } => {
            let body = layout_arg(ctx, e, size, upright);
            let pad = size * 0.2;
            MBox {
                width: body.width + pad * 2.0,
                ascent: body.ascent + pad,
                descent: body.descent + pad,
                kind: MBoxKind::Boxed {
                    body: Box::new(body),
                    pad,
                },
            }
        }
        MNode::GroupChr { chr, top, e } => {
            let body = layout_arg(ctx, e, size, upright);
            let glyph = text_box(ctx, &chr.to_string(), size * 1.2, false);
            let gap = size * 0.08;
            let width = body.width.max(glyph.width);
            let ascent = if *top {
                body.ascent + gap + glyph.height()
            } else {
                body.ascent
            };
            let descent = if *top {
                body.descent
            } else {
                body.descent + gap + glyph.height()
            };
            let (over, under) = if *top {
                (Some(Box::new(glyph)), None)
            } else {
                (None, Some(Box::new(glyph)))
            };
            MBox {
                width,
                ascent,
                descent,
                kind: MBoxKind::Decor {
                    body: Box::new(body),
                    over,
                    under,
                    gap,
                },
            }
        }
        MNode::EqArr { rows } => {
            let boxes: Vec<MBox> = rows
                .iter()
                .map(|r| layout_arg(ctx, r, size, false))
                .collect();
            layout_stack(ctx, boxes, size * 0.45, false, false)
        }
        MNode::Matrix { rows, col_jc } => {
            let cell_size = size * 0.95;
            let grid: Vec<Vec<MBox>> = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| layout_arg(ctx, cell, cell_size, false))
                        .collect()
                })
                .collect();
            let cols = grid.iter().map(|r| r.len()).max().unwrap_or(0);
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
                let ascent = row.iter().map(|c| c.ascent).fold(0.0, f32::max);
                let descent = row.iter().map(|c| c.descent).fold(0.0, f32::max);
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
            MBox {
                width,
                ascent: height * 0.62,
                descent: height * 0.38,
                kind: MBoxKind::Matrix {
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
                return MBox::empty();
            }
            let mut b = layout_arg(ctx, e, size, upright);
            if *zero_wid {
                b.width = 0.0;
            }
            if *zero_asc {
                b.ascent = 0.0;
            }
            if *zero_desc {
                b.descent = 0.0;
            }
            b
        }
    }
}

fn layout_stack(
    _ctx: &MathLayout<'_>,
    rows: Vec<MBox>,
    gap: f32,
    align_center: bool,
    uniform: bool,
) -> MBox {
    let width = if uniform {
        rows.iter().map(|r| r.width).fold(0.0, f32::max).max(1.0)
    } else {
        rows.iter().map(|r| r.width).fold(0.0, f32::max)
    };
    if uniform {
        let n = rows.len().max(1);
        let row_h = rows.iter().map(|r| r.height()).fold(0.0, f32::max).max(8.0);
        let total = row_h * n as f32 + gap * (n.saturating_sub(1)) as f32;
        MBox {
            width,
            ascent: total * 0.65,
            descent: total * 0.35,
            kind: MBoxKind::Stack {
                rows,
                gap,
                align_center: true,
                uniform: true,
            },
        }
    } else {
        let ascent = rows.first().map(|r| r.ascent).unwrap_or(0.0)
            + rows.iter().skip(1).map(|r| r.height() + gap).sum::<f32>();
        let last_descent = rows.last().map(|r| r.descent).unwrap_or(0.0);
        let total = rows.iter().map(|r| r.height()).sum::<f32>()
            + gap * rows.len().saturating_sub(1) as f32;
        let _ = ascent;
        MBox {
            width,
            ascent: total - last_descent,
            descent: last_descent,
            kind: MBoxKind::Stack {
                rows,
                gap,
                align_center,
                uniform: false,
            },
        }
    }
}

fn parse_nodes(latex: &str) -> Arg {
    math_latex::parse_latex(latex)
}

/// Measure an inline formula for layouts that position math themselves, such as plot legends.
pub fn measure_formula(ui: &Ui, latex: &str, base_size: f32) -> Vec2 {
    let nodes = parse_nodes(latex);
    if nodes.is_empty() {
        return Vec2::ZERO;
    }
    let layout = MathLayout {
        ui,
        color: Color32::WHITE,
    };
    let bbox = layout_arg(&layout, &nodes, base_size * 1.06, false);
    vec2(bbox.width, bbox.height())
}

/// Paint an inline formula at `top_left` into a painter that is already clipped by the caller.
pub fn paint_formula(
    painter: &Painter,
    ui: &Ui,
    latex: &str,
    top_left: Pos2,
    base_size: f32,
    color: Color32,
) -> Vec2 {
    let nodes = parse_nodes(latex);
    if nodes.is_empty() {
        return Vec2::ZERO;
    }
    let layout = MathLayout { ui, color };
    let bbox = layout_arg(&layout, &nodes, base_size * 1.06, false);
    bbox.paint(painter, top_left.x, top_left.y + bbox.ascent, color);
    vec2(bbox.width, bbox.height())
}

/// Render a display formula. The returned response covers the formula's row.
pub fn formula(
    ui: &mut Ui,
    latex: &str,
    fallback: &str,
    base_size: f32,
    color: Color32,
    display: bool,
) -> craft::egui::Response {
    let nodes = parse_nodes(latex);
    let available = ui.available_width();
    if nodes.is_empty() {
        return ui.label(
            craft::egui::RichText::new(if fallback.is_empty() { latex } else { fallback })
                .size(base_size)
                .color(color),
        );
    }
    let layout = MathLayout { ui, color };
    let size = if display { base_size * 1.28 } else { base_size };
    let mut bbox = layout_arg(&layout, &nodes, size, false);
    if bbox.width > available.max(24.0) && available.is_finite() && bbox.width > 0.0 {
        let factor = (available.max(24.0) / bbox.width).min(1.0);
        bbox = layout_arg(&layout, &nodes, (size * factor).max(8.0), false);
    }
    if display {
        // Display formulas get a comfortable block around them.
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(available.max(bbox.width + 8.0), bbox.height() + 18.0),
            Sense::hover(),
        );
        let x = rect.left() + ((rect.width() - bbox.width) * 0.5).max(0.0);
        let baseline = rect.top() + 9.0 + bbox.ascent + ((bbox.height() * 0.0).max(0.0));
        let painter = ui.painter().with_clip_rect(rect);
        bbox.paint(&painter, x, baseline, color);
        response
    } else {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(bbox.width.max(1.0), bbox.height()),
            Sense::hover(),
        );
        let painter = ui.painter().with_clip_rect(rect);
        bbox.paint(&painter, rect.left(), rect.top() + bbox.ascent, color);
        response
    }
}

/// Render an inline formula that occupies only its own width, suitable for `horizontal_wrapped`.
pub fn inline_formula(
    ui: &mut Ui,
    latex: &str,
    base_size: f32,
    color: Color32,
) -> craft::egui::Response {
    let nodes = parse_nodes(latex);
    if nodes.is_empty() {
        return ui.label(
            craft::egui::RichText::new(latex)
                .size(base_size)
                .color(color),
        );
    }
    let layout = MathLayout { ui, color };
    let bbox = layout_arg(&layout, &nodes, base_size * 1.06, false);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(bbox.width.max(1.0), bbox.height()),
        Sense::hover(),
    );
    let painter = ui.painter().with_clip_rect(rect);
    bbox.paint(&painter, rect.left(), rect.top() + bbox.ascent, color);
    response
}

/// Render a Markdown cell, including inline `$...$` and display `$$...$$` formulas.
pub fn markdown(
    ui: &mut Ui,
    source: &str,
    body_size: f32,
    text_color: Color32,
    muted_color: Color32,
    code_bg: Color32,
) {
    let mut lines = source.lines().peekable();
    let mut in_code = false;
    let mut code_lines: Vec<&str> = Vec::new();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                draw_code_block(
                    ui,
                    &code_lines.join("\n"),
                    body_size * 0.92,
                    text_color,
                    code_bg,
                );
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
            ui.add_space(body_size * 0.35);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("$$") {
            let mut formula_text = rest.trim_end_matches("$$").to_string();
            while !formula_text.contains("$$") {
                if let Some(next) = lines.next() {
                    if let Some((left, _)) = next.split_once("$$") {
                        formula_text.push_str(left);
                        break;
                    }
                    formula_text.push('\n');
                    formula_text.push_str(next);
                } else {
                    break;
                }
            }
            formula(
                ui,
                &formula_text,
                &formula_text,
                body_size,
                text_color,
                true,
            );
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            draw_markdown_line(ui, rest, body_size * 1.5, true, text_color, body_size);
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            draw_markdown_line(ui, rest, body_size * 1.28, true, text_color, body_size);
        } else if let Some(rest) = trimmed.strip_prefix("### ") {
            draw_markdown_line(ui, rest, body_size * 1.12, true, text_color, body_size);
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = body_size * 0.25;
                ui.label(
                    craft::egui::RichText::new("•")
                        .size(body_size)
                        .color(muted_color),
                );
                draw_markdown_inline(
                    ui,
                    rest,
                    body_size,
                    false,
                    text_color,
                    muted_color,
                    body_size,
                );
            });
            ui.add_space(body_size * 0.08);
        } else {
            draw_markdown_line(ui, trimmed, body_size, false, text_color, body_size);
        }
    }
    if in_code && !code_lines.is_empty() {
        draw_code_block(
            ui,
            &code_lines.join("\n"),
            body_size * 0.92,
            text_color,
            code_bg,
        );
    }
}

fn draw_markdown_line(
    ui: &mut Ui,
    text: &str,
    size: f32,
    strong: bool,
    color: Color32,
    body_size: f32,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = body_size * 0.16;
        draw_markdown_inline(ui, text, size, strong, color, color, body_size);
    });
    ui.add_space(body_size * 0.22);
}

fn draw_markdown_inline(
    ui: &mut Ui,
    text: &str,
    size: f32,
    strong: bool,
    color: Color32,
    muted_color: Color32,
    body_size: f32,
) {
    // Split into inline math (`$...$`), inline code (`` `...` ``), bold (`**...**`) and plain text.
    let mut idx = 0usize;
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::new();
    let flush = |ui: &mut Ui, plain: &mut String| {
        if !plain.is_empty() {
            let mut rich = craft::egui::RichText::new(plain.trim_end().to_string())
                .size(size)
                .color(color);
            if strong {
                rich = rich.strong();
            }
            ui.label(rich);
            plain.clear();
        }
    };
    while idx < chars.len() {
        let c = chars[idx];
        if c == '$' {
            flush(ui, &mut plain);
            idx += 1;
            let start = idx;
            while idx < chars.len() && chars[idx] != '$' {
                idx += 1;
            }
            let formula_text: String = chars[start..idx].iter().collect();
            if idx < chars.len() {
                idx += 1;
            }
            if !formula_text.is_empty() {
                inline_formula(ui, &formula_text, size, color);
            }
        } else if c == '`' {
            flush(ui, &mut plain);
            idx += 1;
            let start = idx;
            while idx < chars.len() && chars[idx] != '`' {
                idx += 1;
            }
            let code: String = chars[start..idx].iter().collect();
            if idx < chars.len() {
                idx += 1;
            }
            let font = FontId::new(size * 0.93, FontFamily::Monospace);
            ui.label(craft::egui::RichText::new(code).font(font).color(color));
        } else if c == '*' && idx + 1 < chars.len() && chars[idx + 1] == '*' {
            flush(ui, &mut plain);
            idx += 2;
            let start = idx;
            while idx + 1 < chars.len() && !(chars[idx] == '*' && chars[idx + 1] == '*') {
                idx += 1;
            }
            let inner: String = chars[start..idx].iter().collect();
            idx = (idx + 2).min(chars.len());
            ui.label(
                craft::egui::RichText::new(inner)
                    .size(size)
                    .color(color)
                    .strong(),
            );
        } else {
            plain.push(c);
            idx += 1;
        }
    }
    let _ = muted_color;
    let _ = body_size;
    flush(ui, &mut plain);
}

fn draw_code_block(ui: &mut Ui, text: &str, size: f32, color: Color32, bg: Color32) {
    let rect = ui.available_rect_before_wrap();
    let font = FontId::new(size, FontFamily::Monospace);
    let galley = ui
        .painter()
        .layout(text.to_string(), font, color, rect.width().max(64.0) - 16.0);
    let height = galley.size().y + 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(rect.width(), height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, bg);
    painter.galley(rect.left_top() + vec2(8.0, 8.0), galley, color);
    ui.add_space(4.0);
}
