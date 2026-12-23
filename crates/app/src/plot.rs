//! Interactive 2D and 3D plotting widgets for MathCraft notebook outputs.

use craft::egui::epaint::{Mesh, Vertex};
use craft::egui::{
    Align2, Color32, ColorImage, CornerRadius, FontFamily, FontId, Id, Painter, PointerButton,
    Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureOptions, Ui, Vec2, pos2, vec2,
};
use std::collections::HashMap;

use mathcraft_cas::plot::{Plot2DData, Plot3DData, PlotSpec};

use crate::app::Palette;

#[derive(Clone)]
struct View2D {
    cx: f64,
    cy: f64,
    span_x: f64,
    span_y: f64,
    valid: bool,
    uniform: bool,
    box_zoom: bool,
    box_start: Option<Pos2>,
}

impl Default for View2D {
    fn default() -> Self {
        View2D {
            cx: 0.0,
            cy: 0.0,
            span_x: 2.0,
            span_y: 2.0,
            valid: false,
            uniform: false,
            box_zoom: false,
            box_start: None,
        }
    }
}

impl View2D {
    fn from_data(data: &Plot2DData) -> Self {
        let x0 = data.x_min.min(data.x_max);
        let x1 = data.x_min.max(data.x_max);
        let y0 = data.y_min.min(data.y_max);
        let y1 = data.y_min.max(data.y_max);
        View2D {
            cx: (x0 + x1) * 0.5,
            cy: (y0 + y1) * 0.5,
            span_x: (x1 - x0).abs().max(1e-6),
            span_y: (y1 - y0).abs().max(1e-6),
            valid: true,
            uniform: false,
            box_zoom: false,
            box_start: None,
        }
    }
}

#[derive(Clone)]
struct View3D {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    valid: bool,
}

impl Default for View3D {
    fn default() -> Self {
        View3D {
            yaw: -0.65,
            pitch: 0.52,
            zoom: 1.0,
            valid: false,
        }
    }
}

fn alpha(color: Color32, factor: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * factor.clamp(0.0, 1.0)).round() as u8,
    )
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), 255)
}

fn shade(color: Color32, factor: f32) -> Color32 {
    let f = factor.clamp(0.0, 2.0);
    Color32::from_rgba_unmultiplied(
        (color.r() as f32 * f).round().clamp(0.0, 255.0) as u8,
        (color.g() as f32 * f).round().clamp(0.0, 255.0) as u8,
        (color.b() as f32 * f).round().clamp(0.0, 255.0) as u8,
        255,
    )
}

fn series_colors(palette: &Palette) -> [Color32; 8] {
    [
        palette.accent,
        blend(palette.accent, palette.success, 0.65),
        blend(palette.accent, palette.error, 0.65),
        palette.warn,
        blend(palette.accent, palette.on_accent, 0.55),
        palette.success,
        blend(palette.warn, palette.accent, 0.5),
        palette.error,
    ]
}

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    let abs = value.abs();
    if abs > 0.0 && (abs < 1e-3 || abs >= 1e5) {
        format!("{:.1e}", value)
    } else {
        let mut s = format!("{:.3}", value);
        while s.contains('.') && s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        if s == "-0" {
            s = "0".to_string();
        }
        s
    }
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
        let rounded = if value.abs() < step * 1e-9 { 0.0 } else { value };
        out.push(rounded);
        value += step;
        guard += 1;
    }
    out
}

fn legend(
    ui: &Ui,
    painter: &Painter,
    rect: Rect,
    palette: &Palette,
    entries: &[(Color32, String)],
    font_size: f32,
) {
    if entries.is_empty() {
        return;
    }
    struct LegendItem {
        color: Color32,
        label: String,
        latex: Option<String>,
        size: Vec2,
    }
    let fallback_size = |label: &str| -> Vec2 {
        let clipped: String = label.chars().take(64).collect();
        painter
            .layout_no_wrap(
                clipped,
                FontId::new(font_size, FontFamily::Proportional),
                palette.text,
            )
            .size()
    };
    let items: Vec<LegendItem> = entries
        .iter()
        .map(|(color, label)| {
            let latex = mathcraft_cas::parser::parse_expr(label.trim())
                .ok()
                .map(|expr| mathcraft_cas::format::latex(&expr));
            let size = latex
                .as_ref()
                .map(|latex| crate::math_render::measure_formula(ui, latex, font_size))
                .filter(|size| size.x > 0.0 && size.y > 0.0)
                .unwrap_or_else(|| fallback_size(label));
            LegendItem {
                color: *color,
                label: label.clone(),
                latex,
                size,
            }
        })
        .collect();
    let swatch_width = 16.0;
    let gap = 8.0;
    let padding = 8.0;
    let label_width = items
        .iter()
        .map(|item| item.size.x)
        .fold(0.0f32, f32::max);
    let row_height = items
        .iter()
        .map(|item| item.size.y)
        .fold(font_size + 2.0, f32::max)
        + 6.0;
    let box_width = (swatch_width + gap + label_width + padding * 2.0)
        .clamp(60.0, (rect.width() - 16.0).max(60.0));
    let height = items.len() as f32 * row_height + 10.0;
    let box_rect = Rect::from_min_size(
        pos2(rect.right() - box_width - 8.0, rect.top() + 8.0),
        vec2(box_width, height),
    );
    painter.rect_filled(box_rect, CornerRadius::same(5), alpha(palette.panel, 0.88));
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(5),
        Stroke::new(1.0, palette.divider),
        StrokeKind::Inside,
    );
    let legend_painter = painter.with_clip_rect(box_rect);
    for (index, item) in items.iter().enumerate() {
        let row_center =
            box_rect.top() + 5.0 + index as f32 * row_height + row_height * 0.5;
        let swatch_left = box_rect.left() + padding;
        legend_painter.line_segment(
            [
                pos2(swatch_left, row_center),
                pos2(swatch_left + swatch_width, row_center),
            ],
            Stroke::new(2.2, item.color),
        );
        let label_pos = pos2(swatch_left + swatch_width + gap, row_center);
        let rendered = item.latex.as_ref().is_some_and(|latex| {
            crate::math_render::paint_formula(
                &legend_painter,
                ui,
                latex,
                pos2(label_pos.x, row_center - item.size.y * 0.5),
                font_size,
                palette.text,
            )
            .x
                > 0.0
        });
        if !rendered {
            let clipped: String = item.label.chars().take(64).collect();
            legend_painter.text(
                label_pos,
                Align2::LEFT_CENTER,
                clipped,
                FontId::new(font_size, FontFamily::Proportional),
                palette.text,
            );
        }
    }
}

pub(crate) fn show(ui: &mut Ui, spec: &PlotSpec, id_salt: &str, palette: &Palette) {
    match spec {
        PlotSpec::Plot2D(data) => show_2d(ui, data, id_salt, palette),
        PlotSpec::Plot3D(data) => show_3d(ui, data, id_salt, palette),
    }
}

fn apply_uniform_2d(view: &mut View2D, plot_rect: Rect) {
    let width = plot_rect.width().max(1.0) as f64;
    let height = plot_rect.height().max(1.0) as f64;
    let scale = (view.span_x / width).max(view.span_y / height);
    view.span_x = (scale * width).clamp(1e-9, 1e12);
    view.span_y = (scale * height).clamp(1e-9, 1e12);
}

fn reset_view_2d(view: &mut View2D, data: &Plot2DData, plot_rect: Rect) {
    let uniform = view.uniform;
    let box_zoom = view.box_zoom;
    *view = View2D::from_data(data);
    view.uniform = uniform;
    view.box_zoom = box_zoom;
    if uniform {
        apply_uniform_2d(view, plot_rect);
    }
}

fn apply_box_zoom_2d(view: &mut View2D, plot_rect: Rect, start: Pos2, end: Pos2) {
    let selection = Rect::from_two_pos(start, end).intersect(plot_rect);
    if selection.width() <= 4.0 || selection.height() <= 4.0 {
        return;
    }
    let x0 = view.cx - view.span_x * 0.5;
    let x1 = view.cx + view.span_x * 0.5;
    let y0 = view.cy - view.span_y * 0.5;
    let y1 = view.cy + view.span_y * 0.5;
    let nx0 = x0
        + ((selection.left() - plot_rect.left()) / plot_rect.width()) as f64 * (x1 - x0);
    let nx1 = x0
        + ((selection.right() - plot_rect.left()) / plot_rect.width()) as f64 * (x1 - x0);
    let ny1 = y0
        + ((plot_rect.bottom() - selection.top()) / plot_rect.height()) as f64 * (y1 - y0);
    let ny0 = y0
        + ((plot_rect.bottom() - selection.bottom()) / plot_rect.height()) as f64 * (y1 - y0);
    view.cx = (nx0 + nx1) * 0.5;
    view.cy = (ny0 + ny1) * 0.5;
    view.span_x = (nx1 - nx0).abs().clamp(1e-9, 1e12);
    view.span_y = (ny1 - ny0).abs().clamp(1e-9, 1e12);
    if view.uniform {
        apply_uniform_2d(view, plot_rect);
    }
}

fn button_rect(x: f32, y: f32, label: &str) -> Rect {
    let width = label.chars().count() as f32 * 6.1 + 16.0;
    Rect::from_min_size(pos2(x, y), vec2(width, 20.0))
}

fn paint_plot_button(
    painter: &Painter,
    rect: Rect,
    label: &str,
    active: bool,
    hovered: bool,
    palette: &Palette,
) {
    let fill = if active {
        palette.accent
    } else if hovered {
        palette.raised
    } else {
        alpha(palette.panel, 0.92)
    };
    let text_color = if active { palette.on_accent } else { palette.text };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, if active { palette.accent } else { palette.border }),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(10.0, FontFamily::Proportional),
        text_color,
    );
}

fn consume_shift_scroll(ui: &Ui, response: &Response) -> f32 {
    if !response.hovered() || !ui.input(|i| i.modifiers.shift) {
        return 0.0;
    }
    ui.input_mut(|i| {
        // egui turns Shift+vertical wheel into horizontal scroll, so read both axes.
        let delta = i.smooth_scroll_delta.x + i.smooth_scroll_delta.y;
        if delta != 0.0 {
            i.smooth_scroll_delta = Vec2::ZERO;
        }
        delta
    })
}

fn show_2d(ui: &mut Ui, data: &Plot2DData, id_salt: &str, palette: &Palette) {
    let width = ui.available_width().max(260.0);
    let height = (width * 0.56).clamp(280.0, 430.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(rect);
    let colors = series_colors(palette);
    painter.rect_filled(rect, CornerRadius::same(8), palette.panel);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );

    let plot_rect = Rect::from_min_max(
        pos2(rect.left() + 58.0, rect.top() + 36.0),
        pos2(rect.right() - 16.0, rect.bottom() - 34.0),
    );
    let id = Id::unique(("mathcraft-plot2d", id_salt));
    let mut view = ui.ctx().data_mut(|d| {
        let state = d.get_temp_mut_or_default::<View2D>(id);
        if !state.valid {
            *state = View2D::from_data(data);
        }
        state.clone()
    });

    let btn_y = plot_rect.top() + 8.0;
    let reset_rect = button_rect(plot_rect.left() + 8.0, btn_y, "Reset");
    let box_rect = button_rect(reset_rect.right() + 4.0, btn_y, "Box zoom");
    let uniform_rect = button_rect(box_rect.right() + 4.0, btn_y, "Uniform");
    let reset_resp = ui.interact(
        reset_rect,
        Id::unique(("mathcraft-plot2d-reset", id_salt)),
        Sense::click(),
    );
    let box_resp = ui.interact(
        box_rect,
        Id::unique(("mathcraft-plot2d-box", id_salt)),
        Sense::click(),
    );
    let uniform_resp = ui.interact(
        uniform_rect,
        Id::unique(("mathcraft-plot2d-uniform", id_salt)),
        Sense::click(),
    );
    if reset_resp.clicked() {
        reset_view_2d(&mut view, data, plot_rect);
    }
    if box_resp.clicked() {
        view.box_zoom = !view.box_zoom;
        view.box_start = None;
    }
    if uniform_resp.clicked() {
        view.uniform = !view.uniform;
        if view.uniform {
            apply_uniform_2d(&mut view, plot_rect);
        }
    }
    let over_controls = response
        .interact_pointer_pos()
        .is_some_and(|p| reset_rect.contains(p) || box_rect.contains(p) || uniform_rect.contains(p));

    if response.double_clicked() && !over_controls {
        reset_view_2d(&mut view, data, plot_rect);
    }
    if view.box_zoom {
        if response.is_pointer_button_down_on() {
            if view.box_start.is_none() {
                let pressed = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| response.interact_pointer_pos());
                if let Some(pos) = pressed {
                    if plot_rect.contains(pos) {
                        view.box_start = Some(pos);
                    }
                }
            }
        } else if let Some(start) = view.box_start.take() {
            let end = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.latest_pos()));
            if let Some(end) = end {
                apply_box_zoom_2d(&mut view, plot_rect, start, end);
            }
        }
    } else if response.dragged_by(PointerButton::Primary) && !over_controls {
        let delta = response.drag_delta();
        view.cx -= delta.x as f64 / plot_rect.width().max(1.0) as f64 * view.span_x;
        view.cy += delta.y as f64 / plot_rect.height().max(1.0) as f64 * view.span_y;
    }
    let scroll = consume_shift_scroll(ui, &response);
    if scroll != 0.0 {
        let factor = (-scroll as f64 * 0.0015).exp();
        view.span_x = (view.span_x * factor).clamp(1e-9, 1e12);
        if view.uniform {
            let aspect = plot_rect.height().max(1.0) as f64 / plot_rect.width().max(1.0) as f64;
            view.span_y = (view.span_x * aspect).clamp(1e-9, 1e12);
        } else {
            view.span_y = (view.span_y * factor).clamp(1e-9, 1e12);
        }
    }
    ui.ctx()
        .data_mut(|d| *d.get_temp_mut_or_default::<View2D>(id) = view.clone());

    let x0 = view.cx - view.span_x * 0.5;
    let x1 = view.cx + view.span_x * 0.5;
    let y0 = view.cy - view.span_y * 0.5;
    let y1 = view.cy + view.span_y * 0.5;
    let map_x = |x: f64| -> f32 {
        plot_rect.left()
            + (((x - x0) / (x1 - x0)) as f32 * plot_rect.width()).clamp(-10_000.0, 10_000.0)
    };
    let map_y = |y: f64| -> f32 {
        plot_rect.bottom()
            - (((y - y0) / (y1 - y0)) as f32 * plot_rect.height()).clamp(-10_000.0, 10_000.0)
    };

    // Background inside the plotting frame.
    painter.rect_filled(plot_rect, CornerRadius::ZERO, palette.sunken);
    if let Some(density) = &data.density {
        if density.width > 0
            && density.height > 0
            && density.rgba.len() == density.width * density.height * 4
        {
            let image = ColorImage::from_rgba_unmultiplied(
                [density.width, density.height],
                &density.rgba,
            );
            let texture = ui.ctx().load_texture_cached(
                format!("mathcraft-density-{id_salt}"),
                Id::unique(("mathcraft-density", id_salt)),
                image,
                TextureOptions::LINEAR,
            );
            let data_x0 = data.x_min.min(data.x_max);
            let data_x1 = data.x_min.max(data.x_max);
            let data_y0 = data.y_min.min(data.y_max);
            let data_y1 = data.y_min.max(data.y_max);
            let image_rect = Rect::from_min_max(
                pos2(map_x(data_x0), map_y(data_y1)),
                pos2(map_x(data_x1), map_y(data_y0)),
            );
            let density_painter = painter.with_clip_rect(plot_rect);
            density_painter.image(
                texture.id(),
                image_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
    let grid_stroke = Stroke::new(1.0, alpha(palette.faint, 0.28));
    let axis_stroke = Stroke::new(1.3, alpha(palette.muted, 0.75));
    for tick in ticks(x0, x1, 8) {
        let px = map_x(tick);
        if px >= plot_rect.left() && px <= plot_rect.right() {
            let stroke = if tick.abs() < 1e-12 {
                axis_stroke
            } else {
                grid_stroke
            };
            painter.line_segment([pos2(px, plot_rect.top()), pos2(px, plot_rect.bottom())], stroke);
            painter.text(
                pos2(px, plot_rect.bottom() + 6.0),
                Align2::CENTER_TOP,
                fmt_num(tick),
                FontId::new(10.5, FontFamily::Proportional),
                palette.muted,
            );
        }
    }
    for tick in ticks(y0, y1, 6) {
        let py = map_y(tick);
        if py >= plot_rect.top() && py <= plot_rect.bottom() {
            let stroke = if tick.abs() < 1e-12 {
                axis_stroke
            } else {
                grid_stroke
            };
            painter.line_segment([pos2(plot_rect.left(), py), pos2(plot_rect.right(), py)], stroke);
            painter.text(
                pos2(plot_rect.left() - 7.0, py),
                Align2::RIGHT_CENTER,
                fmt_num(tick),
                FontId::new(10.5, FontFamily::Proportional),
                palette.muted,
            );
        }
    }
    painter.rect_stroke(
        plot_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );

    // Contour lines.
    if !data.contours.is_empty() {
        let mut series_bounds: HashMap<usize, (f64, f64)> = HashMap::new();
        for contour in &data.contours {
            let bounds = series_bounds
                .entry(contour.series)
                .or_insert((contour.level, contour.level));
            bounds.0 = bounds.0.min(contour.level);
            bounds.1 = bounds.1.max(contour.level);
        }
        for contour in &data.contours {
            let (lmin, lmax) = series_bounds[&contour.series];
            let series_color = colors[contour.series % colors.len()];
            let color = if (lmax - lmin).abs() < 1e-12 {
                series_color
            } else {
                let t = ((contour.level - lmin) / (lmax - lmin)) as f32;
                blend(
                    series_color,
                    colors[(contour.series + 3) % colors.len()],
                    t,
                )
            };
            let a = pos2(map_x(contour.x1), map_y(contour.y1));
            let b = pos2(map_x(contour.x2), map_y(contour.y2));
            if plot_rect.expand(4.0).contains(a) || plot_rect.expand(4.0).contains(b) {
                painter.line_segment([a, b], Stroke::new(1.6, color));
            }
        }
    }

    // Explicit curves.
    let mut legend_entries: Vec<(Color32, String)> = Vec::new();
    for (index, curve) in data.curves.iter().enumerate() {
        let color = colors[index % colors.len()];
        legend_entries.push((color, curve.label.clone()));
        for segment in &curve.segments {
            if segment.len() < 2 {
                continue;
            }
            let points: Vec<Pos2> = segment
                .iter()
                .map(|p| pos2(map_x(p[0]), map_y(p[1])))
                .collect();
            painter.add(Shape::line(points, Stroke::new(2.0, color)));
        }
    }

    // Solution / point markers.
    for (index, point) in data.points.iter().enumerate() {
        let center = pos2(map_x(point.x), map_y(point.y));
        let color = colors[(data.curves.len() + index) % colors.len()];
        painter.circle_filled(center, 6.0, alpha(palette.panel, 0.95));
        painter.circle_filled(center, 4.2, color);
        painter.circle_stroke(center, 4.2, Stroke::new(1.2, palette.text));
        if !point.label.is_empty() {
            painter.text(
                center + vec2(8.0, -8.0),
                Align2::LEFT_BOTTOM,
                point.label.clone(),
                FontId::new(10.0, FontFamily::Proportional),
                palette.text,
            );
        }
    }

    // Title and legend.
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        data.title.clone(),
        FontId::new(12.5, FontFamily::Proportional),
        palette.text,
    );
    legend(ui, &painter, plot_rect, palette, &legend_entries, 10.5);

    // Hover coordinate readout.
    if let Some(pos) = response.hover_pos() {
        if plot_rect.contains(pos) {
            let dx = x0 + ((pos.x - plot_rect.left()) / plot_rect.width()).clamp(0.0, 1.0) as f64 * (x1 - x0);
            let dy = y0 + ((plot_rect.bottom() - pos.y) / plot_rect.height()).clamp(0.0, 1.0) as f64 * (y1 - y0);
            let cross = Stroke::new(1.0, alpha(palette.accent, 0.55));
            painter.line_segment([pos2(pos.x, plot_rect.top()), pos2(pos.x, plot_rect.bottom())], cross);
            painter.line_segment([pos2(plot_rect.left(), pos.y), pos2(plot_rect.right(), pos.y)], cross);
            let text = format!("x = {}   y = {}", fmt_num(dx), fmt_num(dy));
            let label_pos = pos2(plot_rect.left() + 8.0, plot_rect.bottom() - 20.0);
            painter.text(
                label_pos,
                Align2::LEFT_CENTER,
                text,
                FontId::new(10.5, FontFamily::Monospace),
                palette.text,
            );
        }
    }
    if view.box_zoom {
        if let (Some(start), Some(end)) = (
            view.box_start,
            response.interact_pointer_pos().or_else(|| response.hover_pos()),
        ) {
            let selection = Rect::from_two_pos(start, end).intersect(plot_rect);
            if selection.width() > 1.0 && selection.height() > 1.0 {
                painter.rect_filled(selection, CornerRadius::ZERO, alpha(palette.accent, 0.16));
                painter.rect_stroke(
                    selection,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, palette.accent),
                    StrokeKind::Inside,
                );
            }
        }
    }
    paint_plot_button(
        &painter,
        reset_rect,
        "Reset",
        false,
        reset_resp.hovered(),
        palette,
    );
    paint_plot_button(
        &painter,
        box_rect,
        "Box zoom",
        view.box_zoom,
        box_resp.hovered(),
        palette,
    );
    paint_plot_button(
        &painter,
        uniform_rect,
        "Uniform",
        view.uniform,
        uniform_resp.hovered(),
        palette,
    );
    let hint = if view.box_zoom {
        "drag to select zoom box · Shift+scroll to zoom · double-click to reset"
    } else {
        "drag to pan · Shift+scroll to zoom · double-click to reset"
    };
    painter.text(
        pos2(rect.right() - 12.0, rect.bottom() - 10.0),
        Align2::RIGHT_CENTER,
        hint,
        FontId::new(9.5, FontFamily::Proportional),
        palette.faint,
    );
    let _ = response;
}

fn show_3d(ui: &mut Ui, data: &Plot3DData, id_salt: &str, palette: &Palette) {
    let width = ui.available_width().max(260.0);
    let height = (width * 0.62).clamp(320.0, 480.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(rect);
    let colors = series_colors(palette);
    painter.rect_filled(rect, CornerRadius::same(8), palette.panel);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
    let plot_rect = Rect::from_min_max(
        pos2(rect.left() + 12.0, rect.top() + 34.0),
        pos2(rect.right() - 12.0, rect.bottom() - 26.0),
    );

    let id = Id::unique(("mathcraft-plot3d", id_salt));
    let mut view = ui.ctx().data_mut(|d| {
        let state = d.get_temp_mut_or_default::<View3D>(id);
        if !state.valid {
            *state = View3D {
                valid: true,
                ..View3D::default()
            };
        }
        state.clone()
    });
    let reset_rect = button_rect(plot_rect.left() + 6.0, plot_rect.top() + 6.0, "Reset");
    let reset_resp = ui.interact(
        reset_rect,
        Id::unique(("mathcraft-plot3d-reset", id_salt)),
        Sense::click(),
    );
    if reset_resp.clicked()
        || (response.double_clicked()
            && !response
                .interact_pointer_pos()
                .is_some_and(|pos| reset_rect.contains(pos)))
    {
        view = View3D {
            valid: true,
            ..View3D::default()
        };
    }
    if response.dragged_by(PointerButton::Primary)
        && !response
            .interact_pointer_pos()
            .is_some_and(|pos| reset_rect.contains(pos))
    {
        let delta = response.drag_delta();
        view.yaw += delta.x * 0.012;
        view.pitch = (view.pitch + delta.y * 0.012).clamp(-1.45, 1.45);
    }
    let scroll = consume_shift_scroll(ui, &response);
    if scroll != 0.0 {
        view.zoom = (view.zoom * (-scroll * 0.0015).exp()).clamp(0.35, 5.0);
    }
    ui.ctx()
        .data_mut(|d| *d.get_temp_mut_or_default::<View3D>(id) = view.clone());

    let cx_world = (data.x_min + data.x_max) * 0.5;
    let cy_world = (data.y_min + data.y_max) * 0.5;
    let cz_world = (data.z_min + data.z_max) * 0.5;
    let radius = ((data.x_max - data.x_min)
        .abs()
        .max((data.y_max - data.y_min).abs())
        .max((data.z_max - data.z_min).abs())
        * 0.5)
        .max(1e-6);
    let scale = plot_rect.width().min(plot_rect.height()) * 0.44 * view.zoom;
    let center_screen = plot_rect.center();
    let (syaw, cyaw) = view.yaw.sin_cos();
    let (spitch, cpitch) = view.pitch.sin_cos();

    let project = |v: [f64; 3]| -> (Pos2, f64) {
        let x = ((v[0] - cx_world) / radius) as f32;
        let y = ((v[1] - cy_world) / radius) as f32;
        let z = ((v[2] - cz_world) / radius) as f32;
        let x1 = x * cyaw - y * syaw;
        let y1 = x * syaw + y * cyaw;
        let z1 = z;
        let up = -y1 * spitch + z1 * cpitch;
        let depth = y1 * cpitch + z1 * spitch;
        let perspective = 3.2 / (3.5 + depth * 0.55).max(0.5);
        let pos = pos2(
            center_screen.x + x1 * scale * perspective,
            center_screen.y - up * scale * perspective,
        );
        (pos, depth as f64)
    };

    // Soft ground grid at z_min.
    let grid_stroke = Stroke::new(1.0, alpha(palette.faint, 0.22));
    for i in 0..=4 {
        let t = i as f64 / 4.0;
        let x = data.x_min + (data.x_max - data.x_min) * t;
        let (a, _) = project([x, data.y_min, data.z_min]);
        let (b, _) = project([x, data.y_max, data.z_min]);
        painter.line_segment([a, b], grid_stroke);
        let y = data.y_min + (data.y_max - data.y_min) * t;
        let (a, _) = project([data.x_min, y, data.z_min]);
        let (b, _) = project([data.x_max, y, data.z_min]);
        painter.line_segment([a, b], grid_stroke);
    }

    // Bounding box wires.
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
        (0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let box_stroke = Stroke::new(1.0, alpha(palette.muted, 0.32));
    for (a, b) in edges {
        let (pa, _) = project(corners[a]);
        let (pb, _) = project(corners[b]);
        painter.line_segment([pa, pb], box_stroke);
    }
    // Axis labels at the maximum ends.
    let axis_font = FontId::new(11.0, FontFamily::Proportional);
    let (px, _) = project([data.x_max, data.y_min, data.z_min]);
    let (py, _) = project([data.x_min, data.y_max, data.z_min]);
    let (pz, _) = project([data.x_min, data.y_min, data.z_max]);
    painter.text(px + vec2(6.0, 4.0), Align2::LEFT_TOP, "x", axis_font.clone(), colors[2]);
    painter.text(py + vec2(6.0, 4.0), Align2::LEFT_TOP, "y", axis_font.clone(), colors[1]);
    painter.text(pz + vec2(4.0, -6.0), Align2::LEFT_BOTTOM, "z", axis_font, colors[0]);

    // Surface meshes, shaded and height-coloured.
    let mut mesh = Mesh::default();
    let light = {
        let l = [0.35f64, -0.45, 0.82];
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / n, l[1] / n, l[2] / n]
    };
    let z_span = (data.z_max - data.z_min).abs().max(1e-9);
    for (mesh_index, surface) in data.meshes.iter().enumerate() {
        let base = colors[mesh_index % colors.len()];
        for tri in &surface.triangles {
            let Some(a) = surface.vertices.get(tri[0] as usize) else { continue };
            let Some(b) = surface.vertices.get(tri[1] as usize) else { continue };
            let Some(c) = surface.vertices.get(tri[2] as usize) else { continue };
            let pa = project(*a);
            let pb = project(*b);
            let pc = project(*c);
            if !plot_rect.expand(40.0).contains(pa.0)
                && !plot_rect.expand(40.0).contains(pb.0)
                && !plot_rect.expand(40.0).contains(pc.0)
            {
                continue;
            }
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let nlen = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            let (nx, ny, nz) = if nlen > 1e-12 {
                (normal[0] / nlen, normal[1] / nlen, normal[2] / nlen)
            } else {
                (0.0, 0.0, 1.0)
            };
            let diffuse = (nx * light[0] + ny * light[1] + nz * light[2]).abs();
            let brightness = 0.42 + 0.68 * diffuse;
            let z_avg = (a[2] + b[2] + c[2]) / 3.0;
            let height_t = ((z_avg - data.z_min) / z_span).clamp(0.0, 1.0) as f32;
            let height_color = if data.meshes.len() == 1 {
                blend(colors[0], colors[3], height_t)
            } else {
                blend(base, palette.on_accent, height_t * 0.22)
            };
            let color = shade(height_color, brightness as f32);
            let start = mesh.vertices.len() as u32;
            mesh.vertices.push(Vertex::untextured(pa.0, color));
            mesh.vertices.push(Vertex::untextured(pb.0, color));
            mesh.vertices.push(Vertex::untextured(pc.0, color));
            mesh.indices.extend_from_slice(&[start, start + 1, start + 2]);
        }
    }
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }

    // 3D parametric curves.
    let mut legend_entries: Vec<(Color32, String)> = Vec::new();
    for (index, surface) in data.meshes.iter().enumerate() {
        legend_entries.push((colors[index % colors.len()], surface.label.clone()));
    }
    for (index, curve) in data.curves.iter().enumerate() {
        let color = colors[(index + data.meshes.len()) % colors.len()];
        if !curve.label.is_empty() {
            legend_entries.push((color, curve.label.clone()));
        }
        if curve.points.len() >= 2 {
            let points: Vec<Pos2> = curve.points.iter().map(|p| project(*p).0).collect();
            painter.add(Shape::line(points, Stroke::new(2.5, color)));
        }
    }
    for (index, point) in data.points.iter().enumerate() {
        let color = colors[(index + data.meshes.len() + data.curves.len()) % colors.len()];
        let (pos, _) = project([point.x, point.y, point.z]);
        painter.circle_filled(pos, 4.5, color);
        painter.circle_stroke(pos, 4.5, Stroke::new(1.0, palette.text));
    }

    legend(ui, &painter, plot_rect, palette, &legend_entries, 10.5);
    painter.text(
        pos2(rect.left() + 12.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        data.title.clone(),
        FontId::new(12.5, FontFamily::Proportional),
        palette.text,
    );
    paint_plot_button(
        &painter,
        reset_rect,
        "Reset",
        false,
        reset_resp.hovered(),
        palette,
    );
    painter.text(
        pos2(rect.right() - 12.0, rect.bottom() - 10.0),
        Align2::RIGHT_CENTER,
        "drag to rotate · Shift+scroll to zoom · double-click to reset",
        FontId::new(9.5, FontFamily::Proportional),
        palette.faint,
    );
    let _ = response;
}

#[allow(dead_code)]
fn _plot_response_type(_: Response) {}

#[cfg(test)]
mod tests {
    use super::*;
    use mathcraft_cas::plot::Plot2DData;

    fn sample_plot() -> Plot2DData {
        Plot2DData {
            title: String::new(),
            x_min: -6.0,
            x_max: 6.0,
            y_min: -2.0,
            y_max: 2.0,
            curves: Vec::new(),
            contours: Vec::new(),
            points: Vec::new(),
            density: None,
        }
    }

    #[test]
    fn uniform_scale_matches_pixel_aspect() {
        let plot = sample_plot();
        let mut view = View2D::from_data(&plot);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(700.0, 328.0));
        view.uniform = true;
        apply_uniform_2d(&mut view, rect);
        let sx = view.span_x / rect.width() as f64;
        let sy = view.span_y / rect.height() as f64;
        assert!((sx - sy).abs() < 1e-12, "sx={sx} sy={sy}");
    }

    #[test]
    fn box_zoom_maps_selection_to_world_coordinates() {
        let plot = sample_plot();
        let mut view = View2D::from_data(&plot);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
        apply_box_zoom_2d(&mut view, rect, pos2(150.0, 100.0), pos2(450.0, 300.0));
        assert!((view.span_x - 6.0).abs() < 1e-9, "span_x={}", view.span_x);
        assert!((view.span_y - 2.0).abs() < 1e-9, "span_y={}", view.span_y);
        assert!(view.cx.abs() < 1e-9 && view.cy.abs() < 1e-9);
    }

    #[test]
    fn reset_restores_original_bounds_but_keeps_modes() {
        let plot = sample_plot();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
        let mut view = View2D::from_data(&plot);
        view.uniform = true;
        view.box_zoom = true;
        apply_box_zoom_2d(&mut view, rect, pos2(150.0, 100.0), pos2(450.0, 300.0));
        reset_view_2d(&mut view, &plot, rect);
        assert!(view.uniform && view.box_zoom);
        let sx = view.span_x / rect.width() as f64;
        let sy = view.span_y / rect.height() as f64;
        assert!((sx - sy).abs() < 1e-12);
    }
}
