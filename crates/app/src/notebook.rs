//! Notebook model and on-disk library.

#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use mathcraft_cas::Engine;
use serde::{Deserialize, Serialize};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);

pub fn new_id(prefix: &str) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    #[cfg(target_arch = "wasm32")]
    let nanos = (js_sys::Date::now() * 1_000_000.0) as u128;
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{nanos:x}-{seq:x}")
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CellKind {
    #[default]
    Input,
    Markdown,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct StoredOutput {
    pub latex: String,
    pub text: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot: Option<mathcraft_cas::plot::PlotSpec>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Cell {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: CellKind,
    pub source: String,
    pub outputs: Vec<StoredOutput>,
    pub error: Option<String>,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            id: new_id("cell"),
            kind: CellKind::Input,
            source: String::new(),
            outputs: Vec::new(),
            error: None,
        }
    }
}

impl Cell {
    pub fn input(source: impl Into<String>) -> Self {
        Cell {
            source: source.into(),
            ..Cell::default()
        }
    }

    pub fn markdown(source: impl Into<String>) -> Self {
        Cell {
            kind: CellKind::Markdown,
            source: source.into(),
            ..Cell::default()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Notebook {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub cells: Vec<Cell>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

impl Default for Notebook {
    fn default() -> Self {
        Notebook {
            version: 1,
            id: new_id("notebook"),
            title: "Untitled notebook".to_string(),
            cells: vec![Cell::default()],
            path: None,
        }
    }
}

impl Notebook {
    pub fn ensure_ids(&mut self) {
        if self.version == 0 {
            self.version = 1;
        }
        if self.id.trim().is_empty() {
            self.id = new_id("notebook");
        }
        if self.title.trim().is_empty() {
            self.title = "Untitled notebook".to_string();
        }
        let mut seen = Vec::new();
        for cell in &mut self.cells {
            if cell.id.trim().is_empty() || seen.contains(&cell.id) {
                cell.id = new_id("cell");
            }
            seen.push(cell.id.clone());
        }
    }

    pub fn new_empty(title: impl Into<String>) -> Self {
        Notebook {
            title: title.into(),
            cells: vec![Cell::default()],
            ..Notebook::default()
        }
    }

    pub fn run_cell(engine: &mut Engine, cell: &mut Cell) {
        if cell.kind != CellKind::Input {
            return;
        }
        let response = engine.evaluate(&cell.source);
        cell.outputs = response
            .outputs
            .into_iter()
            .map(|o| StoredOutput {
                latex: o.latex,
                text: o.text,
                kind: o.kind,
                plot: o.plot,
            })
            .collect();
        cell.error = response.error;
    }
}

pub fn export_notebook_text(notebook: &Notebook) -> Result<String, String> {
    let mut copy = notebook.clone();
    copy.path = None;
    serde_json::to_string(&copy).map_err(|e| format!("could not encode notebook: {e}"))
}

/// Parse a notebook document supplied by the Files host. Unlike an import,
/// the stored ids are preserved so saving it back does not churn identifiers.
pub fn parse_host_notebook(name: Option<&str>, bytes: &[u8]) -> Result<Notebook, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "the notebook file is not valid UTF-8".to_string())?;
    let mut notebook: Notebook = serde_json::from_str(text)
        .map_err(|e| format!("not a MathCraft notebook: {e}"))?;
    if notebook.title.trim().is_empty() {
        let stem = name
            .unwrap_or("Notebook.mthc")
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("Notebook.mthc")
            .trim_end_matches(".json")
            .trim_end_matches(".mthc");
        notebook.title = if stem.trim().is_empty() {
            "Untitled notebook".to_string()
        } else {
            stem.to_string()
        };
    }
    notebook.path = None;
    notebook.ensure_ids();
    Ok(notebook)
}

pub fn parse_imported_notebook(name: &str, text: &str) -> Result<Notebook, String> {
    let mut notebook: Notebook = serde_json::from_str(text)
        .map_err(|e| format!("{name} is not a MathCraft notebook: {e}"))?;
    // Imported notebooks become a fresh member of the local library.
    notebook.id = new_id("notebook");
    #[cfg(not(target_arch = "wasm32"))]
    {
        notebook.path = None;
    }
    if notebook.title.trim().is_empty() {
        let stem = name
            .rsplit('/')
            .next()
            .unwrap_or(name)
            .trim_end_matches(".json")
            .trim_end_matches(".mthc");
        notebook.title = if stem.trim().is_empty() {
            "Imported notebook".to_string()
        } else {
            stem.to_string()
        };
    }
    for cell in &mut notebook.cells {
        cell.id = new_id("cell");
    }
    notebook.ensure_ids();
    save_notebook(&mut notebook)?;
    Ok(notebook)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn library_dir() -> PathBuf {
    let base = craft::settings::paths::data_dir("mathcraft").unwrap_or_else(|| {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mathcraft")
    });
    base.join("notebooks")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_notebook(notebook: &mut Notebook) -> Result<(), String> {
    notebook.ensure_ids();
    let path = match &notebook.path {
        Some(path) => path.clone(),
        None => {
            let dir = library_dir();
            fs::create_dir_all(&dir)
                .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
            let path = dir.join(format!("{}.mthc", notebook.id));
            notebook.path = Some(path.clone());
            path
        }
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string(notebook)
        .map_err(|e| format!("could not encode notebook: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("could not write {}: {e}", path.display()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_library() -> (Vec<Notebook>, Option<String>) {
    let dir = library_dir();
    let mut notebooks = Vec::new();
    let mut warning = None;
    if let Err(error) = fs::create_dir_all(&dir) {
        warning = Some(format!("could not create {}: {error}", dir.display()));
    }
    match fs::read_dir(&dir) {
        Ok(entries) => {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| {
                    path.extension().and_then(|e| e.to_str()) == Some("mthc")
                        || path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.ends_with(".mthc.json"))
                })
                .collect();
            paths.sort();
            for path in paths {
                match fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<Notebook>(&text).map_err(|e| e.to_string())
                    }) {
                    Ok(mut notebook) => {
                        notebook.path = Some(path);
                        notebook.ensure_ids();
                        notebooks.push(notebook);
                    }
                    Err(error) => {
                        warning = Some(format!("skipped {}: {error}", path.display()));
                    }
                }
            }
        }
        Err(error) => {
            warning = Some(format!("could not read {}: {error}", dir.display()));
        }
    }
    if notebooks.is_empty() {
        let mut welcome = welcome_notebook();
        welcome.ensure_ids();
        if let Err(error) = save_notebook(&mut welcome) {
            warning = Some(error);
        }
        notebooks.push(welcome);
    }
    (notebooks, warning)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn import_notebook(path: &Path) -> Result<Notebook, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    parse_imported_notebook(&path.display().to_string(), &text)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn export_notebook(notebook: &Notebook, path: &Path) -> Result<(), String> {
    let json = export_notebook_text(notebook)?;
    fs::write(path, json).map_err(|e| format!("could not write {}: {e}", path.display()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn delete_notebook_file(notebook: &Notebook) {
    if let Some(path) = &notebook.path {
        let _ = fs::remove_file(path);
    }
}

#[cfg(target_arch = "wasm32")]
const STORAGE_PREFIX: &str = "mathcraft.notebook.";

#[cfg(target_arch = "wasm32")]
fn storage() -> Result<web_sys::Storage, String> {
    let window = web_sys::window().ok_or_else(|| "browser window unavailable".to_string())?;
    window
        .local_storage()
        .map_err(|_| "browser local storage is unavailable".to_string())?
        .ok_or_else(|| "browser local storage is disabled".to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn save_notebook(notebook: &mut Notebook) -> Result<(), String> {
    notebook.ensure_ids();
    let json = export_notebook_text(notebook)?;
    storage()?
        .set_item(&format!("{STORAGE_PREFIX}{}", notebook.id), &json)
        .map_err(|_| "could not save notebook to local storage".to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn load_library() -> (Vec<Notebook>, Option<String>) {
    let mut notebooks = Vec::new();
    let mut warning = None;
    match storage() {
        Ok(store) => {
            let mut keys = Vec::new();
            let length = store.length().unwrap_or(0);
            for i in 0..length {
                if let Ok(Some(key)) = store.key(i) {
                    if key.starts_with(STORAGE_PREFIX) {
                        keys.push(key);
                    }
                }
            }
            keys.sort();
            for key in keys {
                let Ok(Some(text)) = store.get_item(&key) else {
                    continue;
                };
                match serde_json::from_str::<Notebook>(&text) {
                    Ok(mut notebook) => {
                        notebook.ensure_ids();
                        notebooks.push(notebook);
                    }
                    Err(error) => warning = Some(format!("skipped {key}: {error}")),
                }
            }
        }
        Err(error) => warning = Some(error),
    }
    if notebooks.is_empty() {
        let mut welcome = welcome_notebook();
        welcome.ensure_ids();
        if let Err(error) = save_notebook(&mut welcome) {
            warning = Some(error);
        }
        notebooks.push(welcome);
    }
    (notebooks, warning)
}

#[cfg(target_arch = "wasm32")]
pub fn delete_notebook_file(notebook: &Notebook) {
    if let Ok(store) = storage() {
        let _ = store.remove_item(&format!("{STORAGE_PREFIX}{}", notebook.id));
    }
}

#[cfg(target_arch = "wasm32")]
pub fn download_bytes(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or_else(|| "browser window unavailable".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "browser document unavailable".to_string())?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|_| "could not create download file".to_string())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "could not create download URL".to_string())?;
    let anchor = document
        .create_element("a")
        .map_err(|_| "could not create download link".to_string())?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "could not create download link".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    let body = document
        .body()
        .ok_or_else(|| "browser page has no body".to_string())?;
    body.append_child(&anchor)
        .map_err(|_| "could not attach download link".to_string())?;
    anchor.click();
    anchor.remove();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn download_notebook(notebook: &Notebook) -> Result<(), String> {
    let json = export_notebook_text(notebook)?;
    let title: String = notebook
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!("{}.mthc", title.trim());
    download_bytes(&filename, "application/json", json.as_bytes())
}

fn store_outputs(engine: &mut Engine, cell: &mut Cell) {
    Notebook::run_cell(engine, cell);
}

pub fn welcome_notebook() -> Notebook {
    let mut seed = Engine::new();
    let mut notebook = Notebook {
        version: 1,
        id: new_id("notebook"),
        title: "Welcome to MathCraft".to_string(),
        cells: Vec::new(),
        path: None,
    };

    notebook.cells.push(Cell::markdown(
        "# Welcome to MathCraft\n\n\
A local-first symbolic notebook. Results are typeset live, and notebooks are saved automatically.\n\n\
- Edit or add cells and press **Ctrl+Enter** to evaluate.\n\
- Use the sidebar to create, switch, import and export notebooks.\n\
- Open **Help & commands** for the complete command reference, export a notebook to PDF or Markdown, or copy it as LaTeX source.\n\
- Try `diff`, `integrate`, `limit`, `taylor`, `solve`, `factor`, `expand`, `float`, matrices and variables.\n\
- Formulas in Markdown cells can be written inline as $x^2 + \\sin(x)$ or as a display block starting with `$$`.",
    ));

    let add_input = |notebook: &mut Notebook, engine: &mut Engine, source: &str| {
        let mut cell = Cell::input(source);
        store_outputs(engine, &mut cell);
        notebook.cells.push(cell);
    };

    add_input(&mut notebook, &mut seed, "diff(sin(x)*x, x);");
    add_input(&mut notebook, &mut seed, "integrate(x^2 + 2*x + 1, x);");
    add_input(&mut notebook, &mut seed, "solve(x^2 - 4 = 0, x);");
    add_input(&mut notebook, &mut seed, "factor(x^2 - 1);");
    add_input(
        &mut notebook,
        &mut seed,
        "matrix([1, 2], [3, 4]); inverse(matrix([1, 2], [3, 4]));",
    );
    add_input(&mut notebook, &mut seed, "integrate(sin(x), x, 0, %pi);");
    add_input(&mut notebook, &mut seed, "diff(exp(x^2), x);");
    add_input(&mut notebook, &mut seed, "limit(sin(x)/x, x, 0);");
    add_input(&mut notebook, &mut seed, "taylor(sin(x), x, 0, 5);");

    notebook.cells.push(Cell::markdown(
        "## Plotting\n\n\
Plot several functions in one figure, equations implicitly, roots of equations, 3D surfaces and 3D implicit surfaces.\n\n\
- `plot2d([sin(x), cos(x), x/4], [x, -6, 6])` multiple curves\n\
- `implicit_plot(x^2 + y^2 = 4, [x, -3, 3], [y, -3, 3])` implicit equation\n\
- `plot_solve(x^2 - 4 = 0, x, -4, 4)` curve with solution markers\n\
- `contour_plot(x^2 - y^2, [x, -3, 3], [y, -3, 3], 7)` level curves\n\
- `plot3d([sin(x)*cos(y), exp(-(x^2+y^2)/4)], [x, -3, 3], [y, -3, 3])` multiple surfaces\n\
- `implicit_plot3d(x^2 + y^2 + z^2 = 4, [x, -3, 3], [y, -3, 3], [z, -3, 3])` 3D implicit surface",
    ));
    add_input(
        &mut notebook,
        &mut seed,
        "plot2d([sin(x), cos(x), x/4], [x, -6, 6]);",
    );
    add_input(
        &mut notebook,
        &mut seed,
        "implicit_plot(x^2 + y^2 = 4, [x, -3, 3], [y, -3, 3]);",
    );
    add_input(
        &mut notebook,
        &mut seed,
        "plot_solve(x^2 - 4 = 0, x, -4, 4);",
    );
    add_input(
        &mut notebook,
        &mut seed,
        "contour_plot(x^2 - y^2, [x, -3, 3], [y, -3, 3], 7);",
    );
    add_input(
        &mut notebook,
        &mut seed,
        "plot3d([sin(x)*cos(y), exp(-(x^2+y^2)/4)], [x, -3, 3], [y, -3, 3]);",
    );
    add_input(
        &mut notebook,
        &mut seed,
        "implicit_plot3d(x^2 + y^2 + z^2 = 4, [x, -3, 3], [y, -3, 3], [z, -3, 3]);",
    );

    notebook.cells.push(Cell::markdown(
        "### Tip\n\n\
Press **Ctrl+Enter** in any input cell to run it. Use **Run all** to evaluate the notebook from top to bottom, \
and **Restart kernel** to clear variable bindings.",
    ));
    notebook.ensure_ids();
    notebook
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_notebook_has_evaluated_examples() {
        let notebook = welcome_notebook();
        assert!(notebook.cells.len() >= 5);
        let input_cells: Vec<&Cell> = notebook
            .cells
            .iter()
            .filter(|c| c.kind == CellKind::Input)
            .collect();
        assert!(!input_cells.is_empty());
        for cell in input_cells {
            assert!(
                cell.error.is_none(),
                "{} failed: {:?}",
                cell.source,
                cell.error
            );
            assert!(
                !cell.outputs.is_empty(),
                "{} produced no output",
                cell.source
            );
        }
    }

    #[test]
    fn notebook_roundtrips_through_json() {
        let mut notebook = welcome_notebook();
        notebook.title = "Saved & Loaded".to_string();
        let json = serde_json::to_string(&notebook).unwrap();
        let mut loaded: Notebook = serde_json::from_str(&json).unwrap();
        loaded.ensure_ids();
        assert_eq!(loaded.title, "Saved & Loaded");
        assert_eq!(loaded.cells.len(), notebook.cells.len());
        assert_eq!(loaded.cells[0].source, notebook.cells[0].source);
        assert_eq!(
            loaded.cells[1].outputs.len(),
            notebook.cells[1].outputs.len()
        );
    }
}
