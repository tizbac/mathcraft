//! Data generation for 2D and 3D plots.
//!
//! Plot commands are evaluated by the session into a `PlotSpec`: sampled curves, contour
//! segments or triangle meshes. The desktop and browser UIs render the same spec with egui.

use std::collections::HashMap;

use crate::ast::Expr;
use crate::simplify::numeric_eval_with;

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum PlotSpec {
    Plot2D(Plot2DData),
    Plot3D(Plot3DData),
}

impl PlotSpec {
    /// Merge another plot into this one when both have the same dimension.
    pub fn merge(&mut self, other: PlotSpec) -> bool {
        match (self, other) {
            (PlotSpec::Plot2D(into), PlotSpec::Plot2D(from)) => {
                into.merge(from);
                true
            }
            (PlotSpec::Plot3D(into), PlotSpec::Plot3D(from)) => {
                into.merge(from);
                true
            }
            _ => false,
        }
    }
}

fn merge_title(into: &mut String, other: &str) {
    let other = other.trim();
    if other.is_empty() {
        return;
    }
    if into.trim().is_empty() {
        *into = other.to_string();
    } else if into.split(", ").all(|part| part != other) {
        into.push_str(", ");
        into.push_str(other);
    }
}

impl Plot2DData {
    pub fn merge(&mut self, mut other: Plot2DData) {
        merge_title(&mut self.title, &other.title);
        self.x_min = self.x_min.min(other.x_min);
        self.x_max = self.x_max.max(other.x_max);
        self.y_min = self.y_min.min(other.y_min);
        self.y_max = self.y_max.max(other.y_max);
        self.curves.extend(other.curves);
        let next_series = self
            .contours
            .iter()
            .map(|c| c.series)
            .max()
            .map_or(0, |max| max + 1);
        for contour in &mut other.contours {
            contour.series = contour.series.saturating_add(next_series);
        }
        self.contours.extend(other.contours);
        self.points.extend(other.points);
        if self.density.is_none() {
            self.density = other.density;
        }
    }
}

impl Plot3DData {
    pub fn merge(&mut self, other: Plot3DData) {
        merge_title(&mut self.title, &other.title);
        self.x_min = self.x_min.min(other.x_min);
        self.x_max = self.x_max.max(other.x_max);
        self.y_min = self.y_min.min(other.y_min);
        self.y_max = self.y_max.max(other.y_max);
        self.z_min = self.z_min.min(other.z_min);
        self.z_max = self.z_max.max(other.z_max);
        self.meshes.extend(other.meshes);
        self.curves.extend(other.curves);
        self.points.extend(other.points);
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plot2DData {
    pub title: String,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub curves: Vec<Curve2D>,
    pub contours: Vec<ContourSegment>,
    pub points: Vec<PlotPoint2D>,
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Option::is_none"))]
    pub density: Option<DensityGrid>,
}

/// A precomputed raster image (domain coloring, fractals) drawn inside a 2D plot frame.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct DensityGrid {
    pub width: usize,
    pub height: usize,
    /// Row-major RGBA pixels, top row first.
    pub rgba: Vec<u8>,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve2D {
    pub label: String,
    pub segments: Vec<Vec<[f64; 2]>>,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct ContourSegment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub level: f64,
    #[cfg_attr(feature = "serde", serde(default))]
    pub series: usize,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct PlotPoint2D {
    pub x: f64,
    pub y: f64,
    pub label: String,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plot3DData {
    pub title: String,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub z_min: f64,
    pub z_max: f64,
    pub meshes: Vec<Mesh3D>,
    pub curves: Vec<Curve3D>,
    pub points: Vec<PlotPoint3D>,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh3D {
    pub label: String,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve3D {
    pub label: String,
    pub points: Vec<[f64; 3]>,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct PlotPoint3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub label: String,
}

/// Keep six significant digits in generated geometry; enough for rendering and
/// keeps notebook JSON small enough for browser storage.
fn r6(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    let mag = v.abs().log10().floor();
    let scale = 10f64.powf(5.0 - mag);
    let rounded = (v * scale).round() / scale;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn r6p2(p: [f64; 2]) -> [f64; 2] {
    [r6(p[0]), r6(p[1])]
}

fn r6p3(p: [f64; 3]) -> [f64; 3] {
    [r6(p[0]), r6(p[1]), r6(p[2])]
}

pub fn sample_scalar_2(f: &Expr, x_var: &str, x: f64, y_var: &str, y: f64) -> Option<f64> {
    eval2(f, x_var, x, y_var, y).filter(|v| v.is_finite() && v.abs() < 1e12)
}

fn eval(f: &Expr, var: &str, value: f64) -> Option<f64> {
    numeric_eval_with(f, &[(var, value)])
}

fn eval2(f: &Expr, xvar: &str, x: f64, yvar: &str, y: f64) -> Option<f64> {
    numeric_eval_with(f, &[(xvar, x), (yvar, y)])
}

fn eval3(f: &Expr, xvar: &str, x: f64, yvar: &str, y: f64, zvar: &str, z: f64) -> Option<f64> {
    numeric_eval_with(f, &[(xvar, x), (yvar, y), (zvar, z)])
}

/// Sample y = f(x) into contiguous segments, splitting at undefined points and large jumps.
pub fn sample_curve_2d(f: &Expr, var: &str, x_min: f64, x_max: f64) -> Vec<Vec<[f64; 2]>> {
    if !x_min.is_finite() || !x_max.is_finite() || x_min == x_max {
        return Vec::new();
    }
    let (a, b) = if x_min < x_max { (x_min, x_max) } else { (x_max, x_min) };
    let samples = 900usize;
    let mut sample_points: Vec<(f64, Option<f64>)> = Vec::with_capacity(samples);
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        let x = a + (b - a) * t;
        let y = eval(f, var, x).filter(|y| y.is_finite() && y.abs() < 1e12);
        sample_points.push((x, y));
    }

    let refine_boundary = |valid_x: f64, invalid_x: f64| -> Option<(f64, f64)> {
        let mut vx = valid_x;
        let mut vy = eval(f, var, valid_x)?;
        if !vy.is_finite() || vy.abs() >= 1e12 {
            return None;
        }
        let mut ix = invalid_x;
        for _ in 0..60 {
            let mid = vx + (ix - vx) * 0.5;
            if mid == vx || mid == ix {
                break;
            }
            match eval(f, var, mid).filter(|y| y.is_finite() && y.abs() < 1e12) {
                Some(y) => {
                    vx = mid;
                    vy = y;
                }
                None => ix = mid,
            }
        }
        Some((vx, vy))
    };

    let mut segments: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut current: Vec<[f64; 2]> = Vec::new();
    let mut prev_y: Option<f64> = None;
    let mut index = 0usize;
    while index < sample_points.len() {
        let Some(_) = sample_points[index].1 else {
            index += 1;
            continue;
        };
        let run_start = index;
        while index < sample_points.len() && sample_points[index].1.is_some() {
            index += 1;
        }
        let run_end = index; // exclusive

        // Refine the domain boundary immediately before a valid run (e.g. sqrt endpoints).
        if run_start > 0 {
            let invalid_x = sample_points[run_start - 1].0;
            let valid_x = sample_points[run_start].0;
            if let Some((bx, by)) = refine_boundary(valid_x, invalid_x) {
                current.push(r6p2([bx, by]));
                prev_y = Some(by);
            }
        }
        for &(x, y) in &sample_points[run_start..run_end] {
            let y = y.expect("run contains finite points");
            if let Some(py) = prev_y {
                if (y - py).abs() > 1e3 {
                    finish_segment(&mut segments, &mut current);
                }
            }
            current.push(r6p2([x, y]));
            prev_y = Some(y);
        }
        // Refine the boundary right after the valid run.
        if run_end < sample_points.len() {
            let valid_x = sample_points[run_end - 1].0;
            let invalid_x = sample_points[run_end].0;
            if let Some((bx, by)) = refine_boundary(valid_x, invalid_x) {
                current.push(r6p2([bx, by]));
                let _ = by;
            }
            finish_segment(&mut segments, &mut current);
            prev_y = None;
        }
    }
    finish_segment(&mut segments, &mut current);
    segments
}

fn finish_segment(segments: &mut Vec<Vec<[f64; 2]>>, current: &mut Vec<[f64; 2]>) {
    if current.len() >= 2 {
        segments.push(std::mem::take(current));
    } else {
        current.clear();
    }
}

pub fn sample_polar_2d(f: &Expr, var: &str, t_min: f64, t_max: f64) -> Vec<Vec<[f64; 2]>> {
    if !t_min.is_finite() || !t_max.is_finite() || t_min == t_max {
        return Vec::new();
    }
    let (a, b) = if t_min < t_max { (t_min, t_max) } else { (t_max, t_min) };
    let samples = 900usize;
    let mut points = Vec::new();
    for i in 0..samples {
        let t = a + (b - a) * i as f64 / (samples - 1) as f64;
        if let Some(r) = eval(f, var, t) {
            if r.is_finite() && r.abs() < 1e9 {
                points.push(r6p2([r * t.cos(), r * t.sin()]));
            }
        }
    }
    if points.len() >= 2 {
        vec![points]
    } else {
        Vec::new()
    }
}

pub fn sample_parametric_2d(
    fx: &Expr,
    fy: &Expr,
    var: &str,
    t_min: f64,
    t_max: f64,
) -> Vec<Vec<[f64; 2]>> {
    if !t_min.is_finite() || !t_max.is_finite() || t_min == t_max {
        return Vec::new();
    }
    let (a, b) = if t_min < t_max { (t_min, t_max) } else { (t_max, t_min) };
    let samples = 900usize;
    let mut points = Vec::new();
    for i in 0..samples {
        let t = a + (b - a) * i as f64 / (samples - 1) as f64;
        if let (Some(x), Some(y)) = (eval(fx, var, t), eval(fy, var, t)) {
            if x.is_finite() && y.is_finite() && x.abs() < 1e9 && y.abs() < 1e9 {
                points.push(r6p2([x, y]));
            }
        }
    }
    if points.len() >= 2 {
        vec![points]
    } else {
        Vec::new()
    }
}

/// Marching-squares contour extraction.
pub fn sample_contours_2d(
    f: &Expr,
    x_var: &str,
    y_var: &str,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    grid: usize,
    levels: Option<&[f64]>,
) -> Vec<ContourSegment> {
    if !x_min.is_finite()
        || !x_max.is_finite()
        || !y_min.is_finite()
        || !y_max.is_finite()
        || x_min == x_max
        || y_min == y_max
    {
        return Vec::new();
    }
    let nx = grid.clamp(12, 180);
    let ny = grid.clamp(12, 180);
    let mut values: Vec<Option<f64>> = Vec::with_capacity(nx * ny);
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for j in 0..ny {
        let y = y_min + (y_max - y_min) * j as f64 / (ny - 1) as f64;
        for i in 0..nx {
            let x = x_min + (x_max - x_min) * i as f64 / (nx - 1) as f64;
            let v = eval2(f, x_var, x, y_var, y).filter(|v| v.is_finite() && v.abs() < 1e12);
            if let Some(v) = v {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
            values.push(v);
        }
    }
    if !min_v.is_finite() || !max_v.is_finite() {
        return Vec::new();
    }
    let owned_levels: Vec<f64>;
    let levels: &[f64] = if let Some(levels) = levels {
        levels
    } else {
        let count = 8usize;
        owned_levels = (1..=count)
            .map(|k| min_v + (max_v - min_v) * k as f64 / (count + 1) as f64)
            .collect();
        &owned_levels
    };
    let mut segments = Vec::new();
    let dx = (x_max - x_min) / (nx - 1) as f64;
    let dy = (y_max - y_min) / (ny - 1) as f64;
    for &level in levels {
        if !level.is_finite() {
            continue;
        }
        for j in 0..ny.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let v00 = values[j * nx + i];
                let v10 = values[j * nx + i + 1];
                let v11 = values[(j + 1) * nx + i + 1];
                let v01 = values[(j + 1) * nx + i];
                let (Some(v00), Some(v10), Some(v11), Some(v01)) = (v00, v10, v11, v01) else {
                    continue;
                };
                let x0 = x_min + dx * i as f64;
                let x1 = x0 + dx;
                let y0 = y_min + dy * j as f64;
                let y1 = y0 + dy;
                let corners = [
                    ([x0, y0], v00),
                    ([x1, y0], v10),
                    ([x1, y1], v11),
                    ([x0, y1], v01),
                ];
                let mut crossings: Vec<[f64; 2]> = Vec::with_capacity(4);
                for edge in 0..4 {
                    let (p0, a) = corners[edge];
                    let (p1, b) = corners[(edge + 1) % 4];
                    let a_in = a < level;
                    let b_in = b < level;
                    if a_in != b_in {
                        let denom = b - a;
                        if denom != 0.0 {
                            let t = ((level - a) / denom).clamp(0.0, 1.0);
                            crossings.push(r6p2([
                                p0[0] + (p1[0] - p0[0]) * t,
                                p0[1] + (p1[1] - p0[1]) * t,
                            ]));
                        }
                    }
                }
                if crossings.len() == 2 {
                    segments.push(ContourSegment {
                        x1: crossings[0][0],
                        y1: crossings[0][1],
                        x2: crossings[1][0],
                        y2: crossings[1][1],
                        level,
                        series: 0,
                    });
                } else if crossings.len() == 4 {
                    segments.push(ContourSegment {
                        x1: crossings[0][0],
                        y1: crossings[0][1],
                        x2: crossings[1][0],
                        y2: crossings[1][1],
                        level,
                        series: 0,
                    });
                    segments.push(ContourSegment {
                        x1: crossings[2][0],
                        y1: crossings[2][1],
                        x2: crossings[3][0],
                        y2: crossings[3][1],
                        level,
                        series: 0,
                    });
                }
            }
        }
    }
    segments
}

/// Sample z = f(x, y) on a grid, returning a triangle mesh.
pub fn sample_surface_3d(
    f: &Expr,
    x_var: &str,
    y_var: &str,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    grid: usize,
) -> Mesh3D {
    if !x_min.is_finite()
        || !x_max.is_finite()
        || !y_min.is_finite()
        || !y_max.is_finite()
        || x_min == x_max
        || y_min == y_max
    {
        return Mesh3D::default();
    }
    let n = grid.clamp(10, 90);
    let xs: Vec<f64> = (0..n)
        .map(|i| x_min + (x_max - x_min) * i as f64 / (n - 1) as f64)
        .collect();
    let ys: Vec<f64> = (0..n)
        .map(|j| y_min + (y_max - y_min) * j as f64 / (n - 1) as f64)
        .collect();
    let mut values: Vec<Option<f64>> = vec![None; n * n];
    for (j, &y) in ys.iter().enumerate() {
        for (i, &x) in xs.iter().enumerate() {
            values[j * n + i] = eval2(f, x_var, x, y_var, y)
                .filter(|z| z.is_finite() && z.abs() < 1e9);
        }
    }

    // Bisect a grid edge between a valid and an undefined point so the mesh reaches
    // a domain boundary (for example the equator of sqrt(0.5 - x^2)).
    let edge_boundary = |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64| -> Option<[f64; 3]> {
        let (mut vx, mut vy, mut vz) = (x0, y0, z0);
        let (mut ix, mut iy) = (x1, y1);
        for _ in 0..48 {
            let mx = (vx + ix) * 0.5;
            let my = (vy + iy) * 0.5;
            if (mx == vx && my == vy) || (mx == ix && my == iy) {
                break;
            }
            match eval2(f, x_var, mx, y_var, my).filter(|z| z.is_finite() && z.abs() < 1e9) {
                Some(z) => {
                    vx = mx;
                    vy = my;
                    vz = z;
                }
                None => {
                    ix = mx;
                    iy = my;
                }
            }
        }
        Some(r6p3([vx, vy, vz]))
    };

    let mut builder = MeshBuilder::new();
    for j in 0..n.saturating_sub(1) {
        for i in 0..n.saturating_sub(1) {
            let positions = [
                [xs[i], ys[j]],
                [xs[i + 1], ys[j]],
                [xs[i + 1], ys[j + 1]],
                [xs[i], ys[j + 1]],
            ];
            let corners = [
                values[j * n + i],
                values[j * n + i + 1],
                values[(j + 1) * n + i + 1],
                values[(j + 1) * n + i],
            ];
            if corners.iter().all(Option::is_none) {
                continue;
            }
            let mut polygon: Vec<[f64; 3]> = Vec::with_capacity(6);
            for edge in 0..4 {
                let a = edge;
                let b = (edge + 1) % 4;
                let [ax, ay] = positions[a];
                let [bx, by] = positions[b];
                match (corners[a], corners[b]) {
                    (Some(_za), Some(zb)) => {
                        polygon.push(r6p3([bx, by, zb]));
                    }
                    (Some(za), None) => {
                        if let Some(point) = edge_boundary(ax, ay, za, bx, by) {
                            polygon.push(point);
                        }
                    }
                    (None, Some(zb)) => {
                        if let Some(point) = edge_boundary(bx, by, zb, ax, ay) {
                            polygon.push(point);
                        }
                        polygon.push(r6p3([bx, by, zb]));
                    }
                    (None, None) => {}
                }
            }
            if polygon.len() >= 3 {
                for k in 1..polygon.len() - 1 {
                    builder.triangle(polygon[0], polygon[k], polygon[k + 1]);
                }
            }
        }
    }
    builder.finish(String::new())
}

struct MeshBuilder {
    vertices: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    lookup: HashMap<(i64, i64, i64), u32>,
}

impl MeshBuilder {
    fn new() -> Self {
        MeshBuilder {
            vertices: Vec::new(),
            triangles: Vec::new(),
            lookup: HashMap::new(),
        }
    }

    fn vertex(&mut self, p: [f64; 3]) -> u32 {
        let p = r6p3(p);
        let key = (
            (p[0] * 1e6).round() as i64,
            (p[1] * 1e6).round() as i64,
            (p[2] * 1e6).round() as i64,
        );
        if let Some(&index) = self.lookup.get(&key) {
            return index;
        }
        let index = self.vertices.len() as u32;
        self.vertices.push(p);
        self.lookup.insert(key, index);
        index
    }

    fn triangle(&mut self, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
        let a = self.vertex(a);
        let b = self.vertex(b);
        let c = self.vertex(c);
        if a != b && b != c && c != a {
            self.triangles.push([a, b, c]);
        }
    }

    fn finish(self, label: String) -> Mesh3D {
        Mesh3D {
            label,
            vertices: self.vertices,
            triangles: self.triangles,
        }
    }
}

fn edge_point(p0: [f64; 3], v0: f64, p1: [f64; 3], v1: f64) -> Option<[f64; 3]> {
    let denom = v1 - v0;
    if denom == 0.0 || !denom.is_finite() {
        return None;
    }
    let t = (-v0 / denom).clamp(0.0, 1.0);
    Some(r6p3([
        p0[0] + (p1[0] - p0[0]) * t,
        p0[1] + (p1[1] - p0[1]) * t,
        p0[2] + (p1[2] - p0[2]) * t,
    ]))
}

/// Extract the zero isosurface of F(x, y, z) with marching tetrahedra.
pub fn sample_implicit_3d(
    f: &Expr,
    x_var: &str,
    y_var: &str,
    z_var: &str,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    z_min: f64,
    z_max: f64,
    grid: usize,
) -> Mesh3D {
    if !x_min.is_finite()
        || !x_max.is_finite()
        || !y_min.is_finite()
        || !y_max.is_finite()
        || !z_min.is_finite()
        || !z_max.is_finite()
        || x_min == x_max
        || y_min == y_max
        || z_min == z_max
    {
        return Mesh3D::default();
    }
    let n = grid.clamp(8, 40);
    let mut values = vec![None; n * n * n];
    for k in 0..n {
        let z = z_min + (z_max - z_min) * k as f64 / (n - 1) as f64;
        for j in 0..n {
            let y = y_min + (y_max - y_min) * j as f64 / (n - 1) as f64;
            for i in 0..n {
                let x = x_min + (x_max - x_min) * i as f64 / (n - 1) as f64;
                values[(k * n + j) * n + i] =
                    eval3(f, x_var, x, y_var, y, z_var, z).filter(|v| v.is_finite() && v.abs() < 1e12);
            }
        }
    }
    // Six tetrahedra for a cube with vertices indexed as:
    // 0 (0,0,0), 1 (1,0,0), 2 (1,1,0), 3 (0,1,0),
    // 4 (0,0,1), 5 (1,0,1), 6 (1,1,1), 7 (0,1,1).
    const TETS: [[usize; 4]; 6] = [
        [0, 5, 1, 6],
        [0, 1, 2, 6],
        [0, 2, 3, 6],
        [0, 3, 7, 6],
        [0, 7, 4, 6],
        [0, 4, 5, 6],
    ];
    const CORNERS: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [1, 1, 0],
        [0, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
        [0, 1, 1],
    ];
    let dx = (x_max - x_min) / (n - 1) as f64;
    let dy = (y_max - y_min) / (n - 1) as f64;
    let dz = (z_max - z_min) / (n - 1) as f64;
    let mut builder = MeshBuilder::new();
    for k in 0..n.saturating_sub(1) {
        for j in 0..n.saturating_sub(1) {
            for i in 0..n.saturating_sub(1) {
                let mut cube_vals = [0.0; 8];
                let mut cube_pos = [[0.0; 3]; 8];
                let mut ok = true;
                for (c, corner) in CORNERS.iter().enumerate() {
                    let vi = (k + corner[2]) * n * n + (j + corner[1]) * n + (i + corner[0]);
                    let Some(v) = values[vi] else {
                        ok = false;
                        break;
                    };
                    cube_vals[c] = v;
                    cube_pos[c] = [
                        x_min + (i + corner[0]) as f64 * dx,
                        y_min + (j + corner[1]) as f64 * dy,
                        z_min + (k + corner[2]) as f64 * dz,
                    ];
                }
                if !ok {
                    continue;
                }
                for tet in TETS {
                    let ids = tet;
                    let mut inside = Vec::new();
                    let mut outside = Vec::new();
                    for &id in &ids {
                        if cube_vals[id] <= 0.0 {
                            inside.push(id);
                        } else {
                            outside.push(id);
                        }
                    }
                    if inside.is_empty() || outside.is_empty() {
                        continue;
                    }
                    let intersect = |a: usize, b: usize| -> Option<[f64; 3]> {
                        if (cube_vals[a] <= 0.0) == (cube_vals[b] <= 0.0) {
                            None
                        } else {
                            edge_point(cube_pos[a], cube_vals[a], cube_pos[b], cube_vals[b])
                        }
                    };
                    if inside.len() == 1 || outside.len() == 1 {
                        let lone = if inside.len() == 1 { inside[0] } else { outside[0] };
                        let others: Vec<usize> = ids.iter().copied().filter(|&x| x != lone).collect();
                        if let (Some(a), Some(b), Some(c)) = (
                            intersect(lone, others[0]),
                            intersect(lone, others[1]),
                            intersect(lone, others[2]),
                        ) {
                            builder.triangle(a, b, c);
                        }
                    } else if inside.len() == 2 {
                        let a = inside[0];
                        let b = inside[1];
                        let c = outside[0];
                        let d = outside[1];
                        if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
                            intersect(a, c),
                            intersect(a, d),
                            intersect(b, d),
                            intersect(b, c),
                        ) {
                            builder.triangle(p0, p1, p2);
                            builder.triangle(p0, p2, p3);
                        }
                    }
                }
            }
        }
    }
    builder.finish(String::new())
}

pub fn sample_parametric_3d(
    fx: &Expr,
    fy: &Expr,
    fz: &Expr,
    var: &str,
    t_min: f64,
    t_max: f64,
) -> Vec<[f64; 3]> {
    if !t_min.is_finite() || !t_max.is_finite() || t_min == t_max {
        return Vec::new();
    }
    let (a, b) = if t_min < t_max { (t_min, t_max) } else { (t_max, t_min) };
    let samples = 900usize;
    let mut points = Vec::new();
    for i in 0..samples {
        let t = a + (b - a) * i as f64 / (samples - 1) as f64;
        if let (Some(x), Some(y), Some(z)) = (eval(fx, var, t), eval(fy, var, t), eval(fz, var, t)) {
            if x.is_finite() && y.is_finite() && z.is_finite() {
                points.push(r6p3([x, y, z]));
            }
        }
    }
    points
}

/// Numeric x bounds for parametric/polar 2D data.
pub fn auto_bounds_x(data: &Plot2DData) -> Option<(f64, f64)> {
    let mut xs = Vec::new();
    for curve in &data.curves {
        for seg in &curve.segments {
            for p in seg {
                if p[0].is_finite() {
                    xs.push(p[0]);
                }
            }
        }
    }
    for c in &data.contours {
        xs.push(c.x1);
        xs.push(c.x2);
    }
    for p in &data.points {
        xs.push(p.x);
    }
    if xs.is_empty() {
        return None;
    }
    let mut lo = xs.iter().fold(f64::INFINITY, |a, &b| a.min(b));
    let mut hi = xs.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
    if (hi - lo).abs() < 1e-12 {
        let pad = hi.abs().max(1.0) * 0.2;
        lo -= pad;
        hi += pad;
    } else {
        let pad = (hi - lo) * 0.08;
        lo -= pad;
        hi += pad;
    }
    Some((lo, hi))
}

/// Numeric y bounds for 2D data, with outlier clipping for poles.
pub fn auto_bounds_y(data: &Plot2DData) -> Option<(f64, f64)> {
    let mut ys = Vec::new();
    for curve in &data.curves {
        for seg in &curve.segments {
            for p in seg {
                if p[1].is_finite() {
                    ys.push(p[1]);
                }
            }
        }
    }
    for c in &data.contours {
        ys.push(c.y1);
        ys.push(c.y2);
    }
    for p in &data.points {
        ys.push(p.y);
    }
    if ys.is_empty() {
        return None;
    }
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = ys.len();
    let min = ys[0];
    let max = ys[n - 1];
    let (mut lo, mut hi) = (min, max);
    if max - min > 1e4 {
        let q = |p: f64| ys[((n as f64 - 1.0) * p).round() as usize];
        lo = q(0.03);
        hi = q(0.97);
    }
    if (hi - lo).abs() < 1e-12 {
        let pad = hi.abs().max(1.0) * 0.2;
        lo -= pad;
        hi += pad;
    } else {
        let pad = (hi - lo) * 0.08;
        lo -= pad;
        hi += pad;
    }
    Some((lo, hi))
}

/// Numeric bounds for 3D plot data.
pub fn auto_bounds_3d(data: &Plot3DData) -> (f64, f64, f64, f64, f64, f64) {
    let (mut xmin, mut xmax) = (data.x_min, data.x_max);
    let (mut ymin, mut ymax) = (data.y_min, data.y_max);
    let (mut zmin, mut zmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for mesh in &data.meshes {
        for v in &mesh.vertices {
            xmin = xmin.min(v[0]);
            xmax = xmax.max(v[0]);
            ymin = ymin.min(v[1]);
            ymax = ymax.max(v[1]);
            zmin = zmin.min(v[2]);
            zmax = zmax.max(v[2]);
        }
    }
    for curve in &data.curves {
        for v in &curve.points {
            xmin = xmin.min(v[0]);
            xmax = xmax.max(v[0]);
            ymin = ymin.min(v[1]);
            ymax = ymax.max(v[1]);
            zmin = zmin.min(v[2]);
            zmax = zmax.max(v[2]);
        }
    }
    for p in &data.points {
        xmin = xmin.min(p.x);
        xmax = xmax.max(p.x);
        ymin = ymin.min(p.y);
        ymax = ymax.max(p.y);
        zmin = zmin.min(p.z);
        zmax = zmax.max(p.z);
    }
    if !zmin.is_finite() || !zmax.is_finite() {
        zmin = -1.0;
        zmax = 1.0;
    }
    if (zmax - zmin).abs() < 1e-12 {
        let pad = zmax.abs().max(1.0) * 0.2;
        zmin -= pad;
        zmax += pad;
    }
    (xmin, xmax, ymin, ymax, zmin, zmax)
}
