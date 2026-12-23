//! Convert a notebook to a standalone LaTeX document for clipboard sharing.

use mathcraft_cas::plot::{Plot2DData, Plot3DData, PlotSpec};

use crate::notebook::{CellKind, Notebook, StoredOutput};

fn escape_text(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '&' => out.push_str("\\&"),
            '%' => out.push_str("\\%"),
            '$' => out.push_str("\\$"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '<' => out.push_str("\\textless{}"),
            '>' => out.push_str("\\textgreater{}"),
            other => out.push(other),
        }
    }
    out
}

fn escape_math_text(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                if i + 1 < chars.len() {
                    out.push(chars[i]);
                    out.push(chars[i + 1]);
                    i += 2;
                } else {
                    out.push_str("\\textbackslash{}");
                    i += 1;
                }
            }
            '$' => {
                i += 1;
                let mut math = String::new();
                while i < chars.len() && chars[i] != '$' {
                    math.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                if math.is_empty() {
                    out.push_str("\\$");
                } else {
                    out.push_str("\\(");
                    out.push_str(&math);
                    out.push_str("\\)");
                }
            }
            '*' => {
                if i + 1 < chars.len() && chars[i + 1] == '*' {
                    out.push_str("\\textbf{");
                    i += 2;
                    let mut body = String::new();
                    while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '*') {
                        body.push(chars[i]);
                        i += 1;
                    }
                    if i + 1 < chars.len() {
                        i += 2;
                    }
                    out.push_str(&escape_math_text(&body));
                    out.push('}');
                } else {
                    out.push_str("\\emph{");
                    i += 1;
                    let mut body = String::new();
                    while i < chars.len() && chars[i] != '*' {
                        body.push(chars[i]);
                        i += 1;
                    }
                    if i < chars.len() {
                        i += 1;
                    }
                    out.push_str(&escape_math_text(&body));
                    out.push('}');
                }
            }
            '`' => {
                i += 1;
                let mut body = String::new();
                while i < chars.len() && chars[i] != '`' {
                    body.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                out.push_str("\\texttt{");
                out.push_str(&escape_text(&body));
                out.push('}');
            }
            _ => {
                let start = i;
                i += 1;
                while i < chars.len() && !matches!(chars[i], '$' | '*' | '`') {
                    i += 1;
                }
                let chunk: String = chars[start..i].iter().collect();
                out.push_str(&escape_text(&chunk));
            }
        }
    }
    out
}

fn rgb_color(name: &str, color: [u8; 3]) -> String {
    format!(
        "\\definecolor{{{name}}}{{RGB}}{{{},{},{}}}\n",
        color[0], color[1], color[2]
    )
}

fn markdown_to_latex(source: &str) -> String {
    let mut out = String::new();
    let mut lines = source.lines().peekable();
    let mut in_code = false;
    let mut code = Vec::new();
    let mut in_itemize = false;
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                out.push_str("\\begin{verbatim}\n");
                out.push_str(&code.join("\n"));
                out.push_str("\n\\end{verbatim}\n");
                code.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code.push(line.to_string());
            continue;
        }
        if trimmed.starts_with("$$") {
            if in_itemize {
                out.push_str("\\end{itemize}\n");
                in_itemize = false;
            }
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
            out.push_str("\\[\n");
            out.push_str(formula.trim());
            out.push_str("\n\\]\n");
            continue;
        }
        let heading = if let Some(rest) = trimmed.strip_prefix("### ") {
            Some(("subsubsection", rest))
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            Some(("subsection", rest))
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            Some(("section", rest))
        } else {
            None
        };
        if let Some((kind, rest)) = heading {
            if in_itemize {
                out.push_str("\\end{itemize}\n");
                in_itemize = false;
            }
            out.push_str(&format!("\\{kind}*{{{}}}\n", escape_math_text(rest)));
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if !in_itemize {
                out.push_str("\\begin{itemize}\n");
                in_itemize = true;
            }
            out.push_str("  \\item ");
            out.push_str(&escape_math_text(rest));
            out.push('\n');
            continue;
        }
        if in_itemize {
            out.push_str("\\end{itemize}\n");
            in_itemize = false;
        }
        if trimmed.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&escape_math_text(trimmed));
            out.push_str("\\par\n");
        }
    }
    if in_code {
        out.push_str("\\begin{verbatim}\n");
        out.push_str(&code.join("\n"));
        out.push_str("\n\\end{verbatim}\n");
    }
    if in_itemize {
        out.push_str("\\end{itemize}\n");
    }
    out
}

fn format_f64(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{:.4}", value);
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

fn plot_2d_tikz(data: &Plot2DData) -> String {
    let mut out = String::new();
    out.push_str("\\begin{center}\n\\begin{tikzpicture}\n");
    out.push_str("\\begin{axis}[\n");
    out.push_str("  width=0.86\\linewidth,\n  height=7.5cm,\n");
    out.push_str(&format!(
        "  xmin={}, xmax={}, ymin={}, ymax={},\n",
        format_f64(data.x_min.min(data.x_max)),
        format_f64(data.x_min.max(data.x_max)),
        format_f64(data.y_min.min(data.y_max)),
        format_f64(data.y_min.max(data.y_max))
    ));
    out.push_str("  grid=major,\n  axis lines=middle,\n  enlargelimits=false,\n");
    out.push_str(&format!(
        "  title={{{}}},\n",
        escape_text(&data.title)
    ));
    out.push_str("  legend pos=north east,\n  legend style={font=\\scriptsize, fill=white, fill opacity=0.85, text opacity=1},\n");
    out.push_str("]\n");

    if !data.contours.is_empty() {
        let (lmin, lmax) = data
            .contours
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| {
                (lo.min(c.level), hi.max(c.level))
            });
        let single = (lmax - lmin).abs() < 1e-12;
        let mut by_level: Vec<(f64, Vec<&mathcraft_cas::plot::ContourSegment>)> = Vec::new();
        for segment in &data.contours {
            if let Some(entry) = by_level
                .iter_mut()
                .find(|(level, _)| (*level - segment.level).abs() < 1e-9)
            {
                entry.1.push(segment);
            } else {
                by_level.push((segment.level, vec![segment]));
            }
        }
        for (level, segments) in by_level {
            let mix = if single {
                100.0
            } else {
                100.0 * ((level - lmin) / (lmax - lmin)).clamp(0.0, 1.0)
            };
            out.push_str(&format!(
                "\\draw[color=mcseries0!{:.0}!mcseries3, line width=0.7pt] ",
                mix
            ));
            for (index, segment) in segments.iter().enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                out.push_str(&format!(
                    "(axis cs:{},{}) -- (axis cs:{},{})",
                    format_f64(segment.x1),
                    format_f64(segment.y1),
                    format_f64(segment.x2),
                    format_f64(segment.y2)
                ));
            }
            out.push_str(";\n");
        }
    }

    for (index, curve) in data.curves.iter().enumerate() {
        let color = index % 8;
        for (segment_index, segment) in curve.segments.iter().enumerate() {
            let forget = if segment_index == 0 { "" } else { ", forget plot" };
            out.push_str(&format!(
                "\\addplot[color=mcseries{}, line width=1.1pt{}] coordinates {{\n",
                color, forget
            ));
            for point in segment {
                out.push_str(&format!(
                    "  ({},{})\n",
                    format_f64(point[0]),
                    format_f64(point[1])
                ));
            }
            out.push_str("};\n");
            if segment_index == 0 && !curve.label.is_empty() {
                out.push_str(&format!(
                    "\\addlegendentry{{{}}}\n",
                    escape_text(&curve.label)
                ));
            }
        }
    }

    if !data.points.is_empty() {
        out.push_str("\\addplot[only marks, mark=*, mark size=2.4pt, color=mcseries2] coordinates {\n");
        for point in &data.points {
            out.push_str(&format!(
                "  ({},{})\n",
                format_f64(point.x),
                format_f64(point.y)
            ));
        }
        out.push_str("};\n");
    }
    out.push_str("\\end{axis}\n\\end{tikzpicture}\n\\end{center}\n");
    out
}

fn project_3d(v: [f64; 3], cx: f64, cy: f64, cz: f64, radius: f64) -> (f32, f32) {
    let x = ((v[0] - cx) / radius) as f32;
    let y = ((v[1] - cy) / radius) as f32;
    let z = ((v[2] - cz) / radius) as f32;
    let yaw = -0.65f32;
    let pitch = 0.52f32;
    let (syaw, cyaw) = yaw.sin_cos();
    let (spitch, cpitch) = pitch.sin_cos();
    let x1 = x * cyaw - y * syaw;
    let y1 = x * syaw + y * cyaw;
    let up = -y1 * spitch + z * cpitch;
    let depth = y1 * cpitch + z * spitch;
    let perspective = 3.2 / (3.5 + depth * 0.55).max(0.5);
    (x1 * 5.0 * perspective, -up * 5.0 * perspective)
}

fn plot_3d_tikz(data: &Plot3DData) -> String {
    let mut out = String::new();
    out.push_str("% 3D plot projected with TikZ\n");
    out.push_str("\\begin{center}\n\\begin{tikzpicture}[x=1cm,y=1cm]\n");
    let cx = (data.x_min + data.x_max) * 0.5;
    let cy = (data.y_min + data.y_max) * 0.5;
    let cz = (data.z_min + data.z_max) * 0.5;
    let radius = ((data.x_max - data.x_min)
        .abs()
        .max((data.y_max - data.y_min).abs())
        .max((data.z_max - data.z_min).abs())
        * 0.5)
        .max(1e-6);
    let project = |v: [f64; 3]| project_3d(v, cx, cy, cz, radius);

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
    out.push_str("  \\draw[gray!55, line width=0.4pt] ");
    for (index, (a, b)) in edges.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        let pa = project(corners[*a]);
        let pb = project(corners[*b]);
        out.push_str(&format!(
            "({},{}) -- ({},{})",
            format_f64(pa.0 as f64),
            format_f64(pa.1 as f64),
            format_f64(pb.0 as f64),
            format_f64(pb.1 as f64)
        ));
    }
    out.push_str(";\n");

    let light = [0.35f64, -0.45, 0.82];
    let light_len = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let light = [
        light[0] / light_len,
        light[1] / light_len,
        light[2] / light_len,
    ];
    let mut triangles: Vec<(f32, [(f32, f32); 3], usize, f32)> = Vec::new();
    for (mesh_index, mesh) in data.meshes.iter().enumerate() {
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
            let pa = project(*a);
            let pb = project(*b);
            let pc = project(*c);
            let yaw = -0.65f32;
            let pitch = 0.52f32;
            let (syaw, cyaw) = yaw.sin_cos();
            let (spitch, cpitch) = pitch.sin_cos();
            let depth = |p: [f64; 3]| -> f32 {
                let x = ((p[0] - cx) / radius) as f32;
                let y = ((p[1] - cy) / radius) as f32;
                let z = ((p[2] - cz) / radius) as f32;
                let y1 = x * syaw + y * cyaw;
                y1 * cpitch + z * spitch
            };
            let dz = (depth(*a) + depth(*b) + depth(*c)) / 3.0;
            triangles.push((dz, [pa, pb, pc], mesh_index % 8, 0.45 + 0.65 * diffuse as f32));
        }
    }
    triangles.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let limit = 9000usize;
    let stride = (triangles.len() / limit).max(1);
    for (_, points, color, brightness) in triangles.iter().step_by(stride) {
        let shade = ((brightness.clamp(0.0, 1.6)) * 100.0).round() as i32;
        let mix = (shade * 62 / 100).clamp(0, 100);
        out.push_str(&format!(
            "  \\fill[mcseries{}!{}!black] ({},{}) -- ({},{}) -- ({},{}) -- cycle;\n",
            color,
            mix,
            format_f64(points[0].0 as f64),
            format_f64(points[0].1 as f64),
            format_f64(points[1].0 as f64),
            format_f64(points[1].1 as f64),
            format_f64(points[2].0 as f64),
            format_f64(points[2].1 as f64),
        ));
    }
    for (index, curve) in data.curves.iter().enumerate() {
        let color = (index + data.meshes.len()) % 8;
        if curve.points.len() >= 2 {
            out.push_str(&format!(
                "  \\draw[color=mcseries{}, line width=1.1pt] ",
                color
            ));
            for (pi, point) in curve.points.iter().enumerate() {
                if pi > 0 {
                    out.push_str(" -- ");
                }
                let p = project(*point);
                out.push_str(&format!(
                    "({},{})",
                    format_f64(p.0 as f64),
                    format_f64(p.1 as f64)
                ));
            }
            out.push_str(";\n");
        }
    }
    for (index, point) in data.points.iter().enumerate() {
        let color = (index + data.curves.len()) % 8;
        let p = project([point.x, point.y, point.z]);
        out.push_str(&format!(
            "  \\fill[mcseries{}] ({},{}) circle (0.06cm);\n",
            color,
            format_f64(p.0 as f64),
            format_f64(p.1 as f64)
        ));
    }
    out.push_str(&format!(
        "  \\node[font=\\small\\bfseries] at (0,3.9) {{{}}};\n",
        escape_text(&data.title)
    ));
    out.push_str("\\end{tikzpicture}\n\\end{center}\n");
    out
}

fn plot_to_latex(spec: &PlotSpec) -> String {
    match spec {
        PlotSpec::Plot2D(data) => plot_2d_tikz(data),
        PlotSpec::Plot3D(data) => plot_3d_tikz(data),
    }
}

pub(crate) fn output_to_latex(out: &StoredOutput) -> String {
    let mut result = String::new();
    match out.kind.as_str() {
        "status" => {
            if !out.text.is_empty() {
                result.push_str("\\textit{");
                result.push_str(&escape_text(&out.text));
                result.push_str("}\n");
            }
        }
        "plot2d" | "plot3d" => {
            if let Some(spec) = &out.plot {
                result.push_str(&plot_to_latex(spec));
            }
        }
        _ => {
            if !out.latex.is_empty() {
                result.push_str("\\[\n");
                result.push_str(&out.latex);
                result.push_str("\n\\]\n");
            } else if !out.text.is_empty() {
                result.push_str(&escape_text(&out.text));
                result.push('\n');
            }
        }
    }
    result
}

/// Build a standalone LaTeX article containing every cell, formula and plot.
pub fn notebook_to_latex(notebook: &Notebook) -> String {
    let title = if notebook.title.trim().is_empty() {
        "Untitled notebook".to_string()
    } else {
        notebook.title.trim().to_string()
    };
    let mut out = String::new();
    out.push_str("\\documentclass[11pt]{article}\n");
    out.push_str("\\usepackage[margin=2cm]{geometry}\n");
    out.push_str("\\usepackage{amsmath,amssymb}\n");
    out.push_str("\\usepackage{xcolor}\n");
    out.push_str("\\usepackage{tikz}\n");
    out.push_str("\\usepackage{pgfplots}\n");
    out.push_str("\\pgfplotsset{compat=1.18}\n");
    out.push_str("\\setlength{\\parindent}{0pt}\n");
    out.push_str("\\setlength{\\parskip}{0.6em}\n");
    for (index, color) in crate::pdf_export::series_colors().iter().enumerate() {
        out.push_str(&rgb_color(&format!("mcseries{index}"), *color));
    }
    out.push_str("\\title{");
    out.push_str(&escape_text(&title));
    out.push_str("}\n\\date{}\n\\begin{document}\n\\maketitle\n\n");

    let mut input_index = 0usize;
    for cell in &notebook.cells {
        match cell.kind {
            CellKind::Markdown => out.push_str(&markdown_to_latex(&cell.source)),
            CellKind::Input => {
                input_index += 1;
                out.push_str(&format!("\\textbf{{In [{}]}}\n", input_index));
                out.push_str("\\begin{verbatim}\n");
                out.push_str(&cell.source);
                if !cell.source.ends_with('\n') && !cell.source.is_empty() {
                    out.push('\n');
                }
                out.push_str("\\end{verbatim}\n");
                for output in &cell.outputs {
                    out.push_str(&output_to_latex(output));
                }
                if let Some(error) = &cell.error {
                    out.push_str("\\begin{quote}\\textcolor{red}{\\textbf{Error:} ");
                    out.push_str(&escape_text(error));
                    out.push_str("}\\end{quote}\n");
                }
                out.push('\n');
            }
        }
    }
    out.push_str("\\end{document}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::welcome_notebook;

    #[test]
    fn latex_export_contains_cells_formulas_and_plots() {
        let notebook = welcome_notebook();
        let latex = notebook_to_latex(&notebook);
        assert!(latex.starts_with("\\documentclass"));
        assert!(latex.contains("\\begin{document}"));
        assert!(latex.contains("\\end{document}"));
        assert!(latex.contains("\\begin{verbatim}"));
        assert!(latex.contains("diff(sin(x)*x, x);"));
        assert!(latex.contains("\\begin{axis}"));
        assert!(latex.contains("\\addplot"));
        assert!(latex.contains("\\begin{tikzpicture}"));
    }
}
