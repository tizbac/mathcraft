//! Export a notebook as a Markdown document with math and plot summaries.

use mathcraft_cas::plot::PlotSpec;

use crate::notebook::{CellKind, Notebook, StoredOutput};

fn output_markdown(out: &StoredOutput) -> String {
    let mut result = String::new();
    match out.kind.as_str() {
        "status" => {
            if !out.text.is_empty() {
                result.push('*');
                result.push_str(&out.text);
                result.push_str("*\n");
            }
        }
        "plot2d" | "plot3d" => {
            if let Some(spec) = &out.plot {
                match spec {
                    PlotSpec::Plot2D(data) => {
                        let series = data
                            .curves
                            .iter()
                            .map(|curve| format!("`{}`", curve.label))
                            .collect::<Vec<_>>()
                            .join(", ");
                        result.push_str(&format!("> **2D plot:** {}\n", data.title));
                        if !series.is_empty() {
                            result.push_str(&format!(">\n> Series: {series}\n"));
                        }
                        if !data.points.is_empty() {
                            let points = data
                                .points
                                .iter()
                                .map(|point| format!("`{}`", point.label))
                                .collect::<Vec<_>>()
                                .join(", ");
                            result.push_str(&format!("> \n> Solutions: {points}\n"));
                        }
                        if !data.contours.is_empty() {
                            result.push_str(">\n> Contour level curves shown.\n");
                        }
                        if data.density.is_some() {
                            result.push_str(">\n> Domain coloring / density image shown.\n");
                        }
                        result.push_str(&format!(
                            "> \n> View window: x ∈ [{}, {}], y ∈ [{}, {}]\n",
                            data.x_min, data.x_max, data.y_min, data.y_max
                        ));
                    }
                    PlotSpec::Plot3D(data) => {
                        let surfaces = data
                            .meshes
                            .iter()
                            .map(|mesh| format!("`{}`", mesh.label))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let curves = data
                            .curves
                            .iter()
                            .map(|curve| format!("`{}`", curve.label))
                            .collect::<Vec<_>>()
                            .join(", ");
                        result.push_str(&format!("> **3D plot:** {}\n", data.title));
                        if !surfaces.is_empty() {
                            result.push_str(&format!(">\n> Surfaces: {surfaces}\n"));
                        }
                        if !curves.is_empty() {
                            result.push_str(&format!(">\n> Curves: {curves}\n"));
                        }
                        result.push_str(&format!(
                            "> \n> View box: x ∈ [{}, {}], y ∈ [{}, {}], z ∈ [{}, {}]\n",
                            data.x_min, data.x_max, data.y_min, data.y_max, data.z_min, data.z_max
                        ));
                    }
                }
            } else if !out.text.is_empty() {
                result.push_str(&format!("> {}\n", out.text));
            }
        }
        _ => {
            if !out.latex.is_empty() {
                result.push_str("$$\n");
                result.push_str(&out.latex);
                result.push_str("\n$$\n");
            } else if !out.text.is_empty() {
                result.push_str(&out.text);
                result.push('\n');
            }
        }
    }
    result
}

/// Build a Markdown document from the notebook's markdown cells, inputs, math and plot summaries.
pub fn notebook_to_markdown(notebook: &Notebook) -> String {
    let title = if notebook.title.trim().is_empty() {
        "Untitled notebook"
    } else {
        notebook.title.trim()
    };
    let mut out = String::new();
    out.push_str(&format!("# {title}\n\n"));
    for cell in &notebook.cells {
        match cell.kind {
            CellKind::Markdown => {
                out.push_str(cell.source.trim());
                out.push_str("\n\n");
            }
            CellKind::Input => {
                out.push_str("```maxima\n");
                out.push_str(&cell.source);
                if !cell.source.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("```\n\n");
                for output in &cell.outputs {
                    out.push_str(&output_markdown(output));
                    out.push('\n');
                }
                if let Some(error) = &cell.error {
                    out.push_str(&format!("> **Error:** {error}\n\n"));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::welcome_notebook;

    #[test]
    fn markdown_export_contains_inputs_formulas_and_plots() {
        let notebook = welcome_notebook();
        let markdown = notebook_to_markdown(&notebook);
        assert!(markdown.starts_with("# Welcome to MathCraft"));
        assert!(markdown.contains("```maxima"));
        assert!(markdown.contains("diff(sin(x)*x, x);"));
        assert!(markdown.contains("$$"));
        assert!(markdown.contains("**2D plot:**"));
        assert!(markdown.contains("**3D plot:**"));
    }
}
