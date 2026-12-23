//! The MathCraft desktop application: a notebook workspace over the Rust CAS.

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
use std::sync::Arc;

use craft::egui::{
    self, Align, Color32, Context, CornerRadius, Frame, Layout, Margin, Rect, RichText, Stroke, Ui,
    UiBuilder, pos2, vec2,
};
use craft::host::{AppInfo, Host};
use craft::settings::{Location, SaveStatus, SettingsStore};
use craft::theme::variant::{Emphasis, Tone};
use craft::theme::{ControlSize, ModeChoice, ThemeId, Variant, builtins};
use craft::ui::buttons::Button;
use craft::ui::choice::Segmented;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, Sizing};
use craft::ui::notices::{Notice, NoticeAction, NoticeLayout};
use craft::ui::pickers::{Select, SelectLook};
use craft::ui::primitives::HAlign;
use craft::ui::runtime::env::{Env, RootEnv, WindowKey};
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::shell::AppShell;
use craft::ui::shell::app::ShellApp;
use craft::ui::shell::embed::CloseDecision;
use craft::ui::text::TextField;
use web_time::Instant;

use mathcraft_cas::Engine;

use crate::math_render;
use crate::notebook::{self, Cell, CellKind, Notebook};
use crate::prefs::Prefs;

#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct Palette {
    pub(crate) background: Color32,
    pub(crate) panel: Color32,
    pub(crate) raised: Color32,
    pub(crate) sunken: Color32,
    pub(crate) text: Color32,
    pub(crate) muted: Color32,
    pub(crate) faint: Color32,
    pub(crate) accent: Color32,
    pub(crate) on_accent: Color32,
    pub(crate) border: Color32,
    pub(crate) divider: Color32,
    pub(crate) error: Color32,
    pub(crate) success: Color32,
    pub(crate) selection: Color32,
    pub(crate) warn: Color32,
}

fn rgba(c: craft::theme::Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0[0], c.0[1], c.0[2], c.0[3])
}

impl Palette {
    fn from_tokens(tokens: &craft::ui::style::UiTokens) -> Self {
        Palette {
            background: rgba(tokens.color.surface.background),
            panel: rgba(tokens.color.surface.panel),
            raised: rgba(tokens.color.surface.raised),
            sunken: rgba(tokens.color.surface.sunken),
            text: rgba(tokens.color.text.normal),
            muted: rgba(tokens.color.text.muted),
            faint: rgba(tokens.color.text.faint),
            accent: rgba(tokens.color.accent.indicator),
            on_accent: rgba(tokens.color.text.on_accent_fill),
            border: rgba(tokens.color.line.border),
            divider: rgba(tokens.color.line.divider),
            error: rgba(tokens.color.status.bad.text),
            success: rgba(tokens.color.status.good.text),
            selection: rgba(tokens.color.state.selected),
            warn: rgba(tokens.color.status.warn.text),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlashKind {
    Info,
    Success,
    Error,
}

#[derive(Clone)]
struct Flash {
    kind: FlashKind,
    message: String,
}

impl Flash {
    fn tone(&self) -> Tone {
        match self.kind {
            FlashKind::Info => Tone::Info,
            FlashKind::Success => Tone::Good,
            FlashKind::Error => Tone::Bad,
        }
    }
}

enum Action {
    RunCell(usize),
    RunAll,
    AddCell(usize, CellKind),
    DeleteCell(usize),
    MoveCell(usize, bool),
    MarkDirty,
    NewNotebook,
    SelectNotebook(usize),
    RequestDeleteNotebook,
    DeleteNotebook,
    CancelDelete,
    ImportNotebook,
    ExportNotebook,
    RestartKernel,
    SaveHost,
    SetHelp(bool),
    ExportPdf,
    ExportMarkdown,
    CopyLatex,
    CopyToClipboard {
        text: String,
        message: String,
    },
    PlotResult {
        cell_index: usize,
        expression: String,
        dimensions: u8,
    },
}

fn plot_expression_text(raw: &str) -> String {
    let parsed = mathcraft_cas::parser::parse_expr(raw.trim());
    match parsed {
        Ok(mathcraft_cas::ast::Expr::List(items)) if !items.is_empty() => {
            let mut parts = Vec::new();
            for item in &items {
                match item {
                    mathcraft_cas::ast::Expr::Eq(_, rhs) => {
                        parts.push(mathcraft_cas::format::plain(rhs))
                    }
                    mathcraft_cas::ast::Expr::List(_) => return raw.to_string(),
                    other => parts.push(mathcraft_cas::format::plain(other)),
                }
            }
            format!("[{}]", parts.join(", "))
        }
        Ok(mathcraft_cas::ast::Expr::Eq(_, rhs)) => mathcraft_cas::format::plain(&rhs),
        Ok(other) => mathcraft_cas::format::plain(&other),
        Err(_) => raw.to_string(),
    }
}

pub struct MathCraftApp {
    engine: Engine,
    host: Arc<Host>,
    settings: SettingsStore<Prefs>,
    notebooks: Vec<Notebook>,
    active: usize,
    flash: Option<Flash>,
    confirm_delete: Option<String>,
    show_help: bool,
    help_query: String,
    edited_this_pass: bool,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    ctx: Context,
    hosted: bool,
    host_save_requested: bool,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    hosted_name: String,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    host_saved_json: String,
    #[cfg(target_arch = "wasm32")]
    web_bridge: Option<crate::web_bridge::WebBridge>,
}

impl MathCraftApp {
    pub fn new(ctx: &Context) -> Self {
        let host = Arc::new(
            Host::builder(AppInfo {
                id: "mathcraft",
                name: "MathCraft",
                version: env!("CARGO_PKG_VERSION"),
            })
            .build(),
        );
        #[cfg(not(target_arch = "wasm32"))]
        let (settings, report) = SettingsStore::<Prefs>::open(Location::Auto);
        #[cfg(target_arch = "wasm32")]
        let (settings, report) = {
            use craft::settings::{LocalStorageFiles, OpenOptions};
            use std::time::Duration;
            let options = OpenOptions::new(Location::Dir("mathcraft".into()))
                .files(Arc::new(LocalStorageFiles::new(4 << 20)))
                .debounce(Duration::ZERO);
            SettingsStore::<Prefs>::open_with(options)
        };
        let (notebooks, warning) = notebook::load_library();
        let mut flash = warning.map(|message| Flash {
            kind: FlashKind::Error,
            message,
        });
        if flash.is_none() {
            let _ = &mut flash;
        }
        if let Some(reason) = &report.read_only {
            flash = Some(Flash {
                kind: FlashKind::Error,
                message: format!("Settings are read-only: {reason}"),
            });
        }
        #[cfg(target_arch = "wasm32")]
        let web_bridge = crate::web_bridge::WebBridge::connect("mathcraft", "mathcraft_canvas", ctx.clone());
        #[cfg(target_arch = "wasm32")]
        let hosted = web_bridge.is_some();
        #[cfg(not(target_arch = "wasm32"))]
        let hosted = false;
        let mut notebooks = notebooks;
        if hosted {
            let mut fresh = Notebook::new_empty("Untitled notebook");
            fresh.ensure_ids();
            notebooks = vec![fresh];
        }
        let host_saved_json = notebooks
            .first()
            .and_then(|nb| notebook::export_notebook_text(nb).ok())
            .unwrap_or_default();
        MathCraftApp {
            engine: Engine::new(),
            host,
            settings,
            notebooks,
            active: 0,
            flash,
            confirm_delete: None,
            show_help: false,
            help_query: String::new(),
            edited_this_pass: false,
            ctx: ctx.clone(),
            hosted,
            host_save_requested: false,
            hosted_name: "Notebook.mthc".to_string(),
            host_saved_json,
            #[cfg(target_arch = "wasm32")]
            web_bridge,
        }
    }

    fn active_notebook(&self) -> Option<&Notebook> {
        self.notebooks.get(self.active)
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn open_host_notebook(&mut self, name: Option<&str>, bytes: &[u8]) {
        match notebook::parse_host_notebook(name, bytes) {
            Ok(notebook) => {
                let json = notebook::export_notebook_text(&notebook).unwrap_or_default();
                self.notebooks = vec![notebook];
                self.active = 0;
                self.engine.reset();
                self.confirm_delete = None;
                self.show_help = false;
                self.flash = None;
                self.host_saved_json = json;
                self.host_save_requested = false;
                self.hosted_name = name
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| "Notebook.mthc".to_string());
            }
            Err(error) => {
                self.flash = Some(Flash {
                    kind: FlashKind::Error,
                    message: error.clone(),
                });
                #[cfg(target_arch = "wasm32")]
                if let Some(bridge) = &self.web_bridge {
                    bridge.post_failed(&error);
                }
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn process_host_events(&mut self) {
        let events = match &self.web_bridge {
            Some(bridge) => bridge.take_events(),
            None => return,
        };
        for event in events {
            match event {
                crate::web_bridge::Event::Open { name, bytes } => {
                    self.open_host_notebook(name.as_deref(), &bytes);
                }
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn host_dirty(&self) -> bool {
        if !self.hosted {
            return false;
        }
        self.notebooks
            .get(self.active)
            .and_then(|nb| notebook::export_notebook_text(nb).ok())
            .map(|json| json != self.host_saved_json)
            .unwrap_or(false)
    }

    #[cfg(target_arch = "wasm32")]
    fn flush_host(&mut self) {
        if !self.hosted {
            return;
        }
        let bridge_save = self
            .web_bridge
            .as_ref()
            .map(|bridge| bridge.take_save_request())
            .unwrap_or(false);
        if self.host_save_requested || bridge_save {
            self.host_save_requested = false;
            if let Some(notebook) = self.notebooks.get(self.active) {
                match notebook::export_notebook_text(notebook) {
                    Ok(json) => {
                        let name = if self.hosted_name.trim().is_empty() {
                            "Notebook.mthc".to_string()
                        } else {
                            self.hosted_name.clone()
                        };
                        let mut save_error = None;
                        if let Some(bridge) = &self.web_bridge {
                            if let Err(error) = bridge.post_save(&name, json.as_bytes(), false) {
                                save_error = Some(error);
                            }
                        }
                        if let Some(error) = save_error {
                            self.flash = Some(Flash {
                                kind: FlashKind::Error,
                                message: format!("Save failed: {error}"),
                            });
                        } else {
                            self.host_saved_json = json;
                        }
                    }
                    Err(error) => {
                        self.flash = Some(Flash {
                            kind: FlashKind::Error,
                            message: error,
                        });
                    }
                }
            }
        }
        let dirty = self.host_dirty();
        if let Some(bridge) = &mut self.web_bridge {
            bridge.post_dirty(dirty);
        }
    }

    fn accept_imported_notebook(&mut self, result: Result<Notebook, String>) {
        match result {
            Ok(imported) => {
                let title = imported.title.clone();
                self.notebooks.push(imported);
                self.active = self.notebooks.len() - 1;
                self.engine.reset();
                self.confirm_delete = None;
                self.show_help = false;
                self.flash = Some(Flash {
                    kind: FlashKind::Success,
                    message: format!("Imported \u{201c}{}\u{201d}.", title),
                });
            }
            Err(error) => {
                self.flash = Some(Flash {
                    kind: FlashKind::Error,
                    message: error,
                });
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn drain_wasm_imports(&mut self) {
        let results = WEB_IMPORTS.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        for result in results {
            self.accept_imported_notebook(result);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drain_wasm_imports(&mut self) {}

    fn save_active(&mut self) {
        if let Some(notebook) = self.notebooks.get_mut(self.active) {
            if let Err(error) = notebook::save_notebook(notebook) {
                self.flash = Some(Flash {
                    kind: FlashKind::Error,
                    message: error,
                });
            }
        }
    }

    fn apply_actions(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::RunCell(index) => {
                    let active = self.active;
                    if let Some(cell) = self
                        .notebooks
                        .get_mut(active)
                        .and_then(|nb| nb.cells.get_mut(index))
                    {
                        Notebook::run_cell(&mut self.engine, cell);
                        self.save_active();
                    }
                }
                Action::RunAll => {
                    self.engine.reset();
                    let active = self.active;
                    if let Some(notebook) = self.notebooks.get_mut(active) {
                        for cell in &mut notebook.cells {
                            Notebook::run_cell(&mut self.engine, cell);
                        }
                        let _ = notebook::save_notebook(notebook);
                    }
                    self.flash = Some(Flash {
                        kind: FlashKind::Success,
                        message: "Ran all input cells from top to bottom.".to_string(),
                    });
                }
                Action::AddCell(index, kind) => {
                    let active = self.active;
                    if let Some(notebook) = self.notebooks.get_mut(active) {
                        let cell = match kind {
                            CellKind::Input => Cell::input(""),
                            CellKind::Markdown => Cell::markdown(""),
                        };
                        notebook.ensure_ids();
                        let insert_at = (index + 1).min(notebook.cells.len());
                        notebook.cells.insert(insert_at, cell);
                        let _ = notebook::save_notebook(notebook);
                    }
                }
                Action::DeleteCell(index) => {
                    let active = self.active;
                    if let Some(notebook) = self.notebooks.get_mut(active) {
                        if index < notebook.cells.len() {
                            notebook.cells.remove(index);
                        }
                        if notebook.cells.is_empty() {
                            notebook.cells.push(Cell::input(""));
                        }
                        notebook.ensure_ids();
                        let _ = notebook::save_notebook(notebook);
                    }
                }
                Action::MoveCell(index, up) => {
                    let active = self.active;
                    if let Some(notebook) = self.notebooks.get_mut(active) {
                        if up && index > 0 {
                            notebook.cells.swap(index, index - 1);
                        } else if !up && index + 1 < notebook.cells.len() {
                            notebook.cells.swap(index, index + 1);
                        }
                        let _ = notebook::save_notebook(notebook);
                    }
                }
                Action::MarkDirty => {
                    self.save_active();
                }
                Action::NewNotebook => {
                    let mut notebook =
                        Notebook::new_empty(format!("Notebook {}", self.notebooks.len() + 1));
                    notebook.ensure_ids();
                    if let Err(error) = notebook::save_notebook(&mut notebook) {
                        self.flash = Some(Flash {
                            kind: FlashKind::Error,
                            message: error,
                        });
                    } else {
                        self.notebooks.push(notebook);
                        self.active = self.notebooks.len() - 1;
                        self.engine.reset();
                        self.confirm_delete = None;
                        self.show_help = false;
                    }
                }
                Action::SelectNotebook(index) => {
                    if index < self.notebooks.len() {
                        self.active = index;
                        self.engine.reset();
                        self.confirm_delete = None;
                        self.show_help = false;
                    }
                }
                Action::RequestDeleteNotebook => {
                    if let Some(notebook) = self.active_notebook() {
                        self.confirm_delete = Some(notebook.title.clone());
                    }
                }
                Action::DeleteNotebook => {
                    if self.active < self.notebooks.len() {
                        let notebook = self.notebooks.remove(self.active);
                        notebook::delete_notebook_file(&notebook);
                        if self.notebooks.is_empty() {
                            let mut fresh = Notebook::new_empty("Untitled notebook");
                            fresh.ensure_ids();
                            let _ = notebook::save_notebook(&mut fresh);
                            self.notebooks.push(fresh);
                        }
                        self.active = self.active.min(self.notebooks.len() - 1);
                        self.engine.reset();
                        self.confirm_delete = None;
                        self.flash = Some(Flash {
                            kind: FlashKind::Info,
                            message: "Notebook deleted.".to_string(),
                        });
                    }
                }
                Action::CancelDelete => {
                    self.confirm_delete = None;
                }
                Action::ImportNotebook => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let picked = rfd::FileDialog::new()
                            .add_filter("MathCraft notebook", &["mthc", "json"])
                            .set_title("Import notebook")
                            .pick_file();
                        if let Some(path) = picked {
                            self.accept_imported_notebook(notebook::import_notebook(&path));
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        spawn_wasm_import(self.ctx.clone());
                    }
                }
                Action::ExportNotebook => {
                    let Some(notebook) = self.active_notebook().cloned() else {
                        continue;
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let safe_title: String = notebook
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
                        let default_name = format!("{}.mthc", safe_title.trim());
                        let picked = rfd::FileDialog::new()
                            .add_filter("MathCraft notebook", &["mthc", "json"])
                            .set_title("Export notebook")
                            .set_file_name(default_name)
                            .save_file();
                        if let Some(path) = picked {
                            match notebook::export_notebook(&notebook, &path) {
                                Ok(()) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Success,
                                        message: format!("Exported to {}.", path.display()),
                                    });
                                }
                                Err(error) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Error,
                                        message: error,
                                    });
                                }
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        let message = match notebook::download_notebook(&notebook) {
                            Ok(()) => format!("Downloaded \u{201c}{}\u{201d}.", notebook.title),
                            Err(error) => error,
                        };
                        let ok = message.starts_with("Downloaded");
                        self.flash = Some(Flash {
                            kind: if ok {
                                FlashKind::Success
                            } else {
                                FlashKind::Error
                            },
                            message,
                        });
                    }
                }
                Action::RestartKernel => {
                    self.engine.reset();
                    self.flash = Some(Flash {
                        kind: FlashKind::Info,
                        message: "Kernel restarted — variable bindings are cleared.".to_string(),
                    });
                }
                Action::SaveHost => {
                    self.host_save_requested = true;
                }
                Action::SetHelp(show) => {
                    self.show_help = show;
                }
                Action::CopyLatex => {
                    let latex = match self.active_notebook() {
                        Some(notebook) => crate::latex_export::notebook_to_latex(notebook),
                        None => continue,
                    };
                    self.ctx.copy_text(latex);
                    self.flash = Some(Flash {
                        kind: FlashKind::Success,
                        message: "Copied LaTeX source to clipboard.".to_string(),
                    });
                }
                Action::ExportMarkdown => {
                    let Some(notebook) = self.active_notebook().cloned() else {
                        continue;
                    };
                    let markdown = crate::markdown_export::notebook_to_markdown(&notebook);
                    let safe_title: String = notebook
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
                    let title = safe_title.trim();
                    let filename = format!(
                        "{}.md",
                        if title.is_empty() { "MathCraft notebook" } else { title }
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let picked = rfd::FileDialog::new()
                            .add_filter("Markdown document", &["md", "markdown"])
                            .set_title("Export notebook as Markdown")
                            .set_file_name(&filename)
                            .save_file();
                        if let Some(path) = picked {
                            match std::fs::write(&path, markdown) {
                                Ok(()) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Success,
                                        message: format!("Exported Markdown to {}.", path.display()),
                                    });
                                }
                                Err(error) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Error,
                                        message: format!("could not write {}: {error}", path.display()),
                                    });
                                }
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        match notebook::download_bytes(&filename, "text/markdown", markdown.as_bytes()) {
                            Ok(()) => {
                                self.flash = Some(Flash {
                                    kind: FlashKind::Success,
                                    message: format!("Downloaded {filename}."),
                                });
                            }
                            Err(error) => {
                                self.flash = Some(Flash {
                                    kind: FlashKind::Error,
                                    message: error,
                                });
                            }
                        }
                    }
                }
                Action::ExportPdf => {
                    let Some(notebook) = self.active_notebook().cloned() else {
                        continue;
                    };
                    let bytes = match crate::pdf_export::notebook_to_pdf(&notebook) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            self.flash = Some(Flash {
                                kind: FlashKind::Error,
                                message: format!("PDF export failed: {error}"),
                            });
                            continue;
                        }
                    };
                    let safe_title: String = notebook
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
                    let title = safe_title.trim();
                    let filename = format!(
                        "{}.pdf",
                        if title.is_empty() { "MathCraft notebook" } else { title }
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let picked = rfd::FileDialog::new()
                            .add_filter("PDF document", &["pdf"])
                            .set_title("Export notebook as PDF")
                            .set_file_name(&filename)
                            .save_file();
                        if let Some(path) = picked {
                            match std::fs::write(&path, bytes) {
                                Ok(()) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Success,
                                        message: format!("Exported PDF to {}.", path.display()),
                                    });
                                }
                                Err(error) => {
                                    self.flash = Some(Flash {
                                        kind: FlashKind::Error,
                                        message: format!("could not write {}: {error}", path.display()),
                                    });
                                }
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        match notebook::download_bytes(&filename, "application/pdf", &bytes) {
                            Ok(()) => {
                                self.flash = Some(Flash {
                                    kind: FlashKind::Success,
                                    message: format!("Downloaded {filename}."),
                                });
                            }
                            Err(error) => {
                                self.flash = Some(Flash {
                                    kind: FlashKind::Error,
                                    message: error,
                                });
                            }
                        }
                    }
                }
                Action::CopyToClipboard { text, message } => {
                    self.ctx.copy_text(text);
                    self.flash = Some(Flash {
                        kind: FlashKind::Success,
                        message,
                    });
                }
                Action::PlotResult {
                    cell_index,
                    expression,
                    dimensions,
                } => {
                    let expression = plot_expression_text(&expression);
                    let source = if dimensions == 3 {
                        format!("plot3d({expression}, [x, -6, 6], [y, -6, 6]);")
                    } else {
                        format!("plot2d({expression}, [x, -6, 6]);")
                    };
                    let active = self.active;
                    let mut cell = Cell::input(source);
                    Notebook::run_cell(&mut self.engine, &mut cell);
                    let error = cell.error.clone();
                    if let Some(notebook) = self.notebooks.get_mut(active) {
                        let insert_at = (cell_index + 1).min(notebook.cells.len());
                        notebook.cells.insert(insert_at, cell);
                        notebook.ensure_ids();
                        let _ = notebook::save_notebook(notebook);
                    }
                    self.flash = Some(match error {
                        Some(error) => Flash {
                            kind: FlashKind::Error,
                            message: format!("Could not plot result: {error}"),
                        },
                        None => Flash {
                            kind: FlashKind::Success,
                            message: "Plotted result in a new input cell.".to_string(),
                        },
                    });
                }
            }
        }
    }

    fn draw_sidebar(&mut self, ui: &mut Ui, palette: &Palette, actions: &mut Vec<Action>) {
        let full = ui.max_rect();
        let bottom_height = 142.0;
        let top_rect = Rect::from_min_max(
            full.min,
            pos2(full.max.x, (full.max.y - bottom_height).max(full.min.y)),
        );
        let bottom_rect = Rect::from_min_max(pos2(full.min.x, top_rect.max.y), full.max);

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(top_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("MathCraft")
                            .size(21.0)
                            .strong()
                            .color(palette.text),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("symbolic notebook")
                            .size(11.0)
                            .color(palette.muted),
                    );
                });
                ui.add_space(12.0);
                if self.hosted {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Editing a file from Files")
                                .size(11.0)
                                .color(palette.muted),
                        );
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        if Button::new("New notebook")
                            .variant(Variant::PRIMARY)
                            .show(ui)
                            .clicked()
                        {
                            actions.push(Action::NewNotebook);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        if Button::new("Import")
                            .variant(Variant::SECONDARY)
                            .show(ui)
                            .clicked()
                        {
                            actions.push(Action::ImportNotebook);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        if Button::new("Help & commands")
                            .variant(if self.show_help {
                                Variant::look(Emphasis::Soft, Tone::Accent)
                            } else {
                                Variant::SECONDARY
                            })
                            .show(ui)
                            .clicked()
                        {
                            actions.push(Action::SetHelp(true));
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("NOTEBOOKS")
                                .size(10.0)
                                .strong()
                                .color(palette.faint),
                        );
                    });
                    ui.add_space(4.0);

                    let entries: Vec<(usize, String, bool)> = self
                        .notebooks
                        .iter()
                        .enumerate()
                        .map(|(i, nb)| (i, nb.title.clone(), i == self.active))
                        .collect();
                    let list_height = (ui.available_height() - 8.0).max(60.0);
                    egui::ScrollArea::vertical()
                        .id_salt("sidebar-notebooks")
                        .auto_shrink([false, false])
                        .max_height(list_height)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for (index, title, active) in entries {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    let variant = if active {
                                        Variant::look(Emphasis::Soft, Tone::Accent)
                                    } else {
                                        Variant::GHOST
                                    };
                                    let label = if title.trim().is_empty() {
                                        "Untitled notebook".to_string()
                                    } else {
                                        title
                                    };
                                    if Button::new(label)
                                        .variant(variant)
                                        .align(HAlign::Start)
                                        .sizing(Sizing::FillWidth)
                                        .show(ui)
                                        .clicked()
                                    {
                                        actions.push(Action::SelectNotebook(index));
                                    }
                                });
                                ui.add_space(2.0);
                            }
                        });
                }
            },
        );

        ui.painter().line_segment(
            [
                pos2(bottom_rect.min.x, bottom_rect.min.y),
                pos2(bottom_rect.max.x, bottom_rect.min.y),
            ],
            Stroke::new(1.0, palette.divider),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(bottom_rect.shrink2(vec2(12.0, 8.0)))
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                let prefs = self.settings.get().clone();
                let mut theme_idx = builtins()
                    .iter()
                    .position(|t| t.id.as_str() == prefs.appearance.theme)
                    .unwrap_or(0);
                let mut mode_idx = if prefs.appearance.mode == "light" {
                    0usize
                } else {
                    1usize
                };
                let theme_entries: Vec<Entry<usize>> = builtins()
                    .iter()
                    .enumerate()
                    .map(|(i, theme)| Entry::new(i, theme.name.clone()))
                    .collect();
                let mode_entries = [Entry::new(0usize, "Light"), Entry::new(1usize, "Dark")];
                ui.label(
                    RichText::new("APPEARANCE")
                        .size(10.0)
                        .strong()
                        .color(palette.faint),
                );
                ui.add_space(4.0);
                Select::new("Theme", Bind::bound(&mut theme_idx), &theme_entries)
                    .look(SelectLook::Quiet)
                    .id_salt("theme-select")
                    .show(ui);
                ui.add_space(4.0);
                Segmented::new("Mode", Bind::bound(&mut mode_idx), &mode_entries)
                    .id_salt("mode-segmented")
                    .show(ui);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Saved locally · Rust CAS")
                        .size(10.0)
                        .color(palette.faint),
                );
                if let Some(theme) = builtins().get(theme_idx) {
                    let new_theme = theme.id.as_str().to_string();
                    let new_mode = if mode_idx == 0 { "light" } else { "dark" }.to_string();
                    if new_theme != prefs.appearance.theme || new_mode != prefs.appearance.mode {
                        self.settings.update(|p| {
                            p.appearance.theme = new_theme;
                            p.appearance.mode = new_mode;
                        });
                    }
                }
            },
        );
    }

    fn draw_main(&mut self, ui: &mut Ui, palette: &Palette, actions: &mut Vec<Action>) {
        let body_size = Env::of(ui).tokens.typography.body.size.max(12.0);
        if self.show_help {
            if crate::help::show(ui, palette, &mut self.help_query, body_size) {
                actions.push(Action::SetHelp(false));
            }
            return;
        }
        let active = self.active;
        let Some(notebook) = self.notebooks.get_mut(active) else {
            return;
        };
        let cell_count = notebook.cells.len();

        // Header row: editable title and notebook actions.
        let mut title = notebook.title.clone();
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let title_out = TextField::new("Notebook title", Bind::bound(&mut title))
                .role(craft::theme::TypeRole::Title)
                .width_chars(28)
                .escape_keeps()
                .id_salt("notebook-title")
                .show(ui);
            let _ = title_out;
        });
        if title != notebook.title {
            notebook.title = if title.trim().is_empty() {
                "Untitled notebook".to_string()
            } else {
                title
            };
            actions.push(Action::MarkDirty);
        }
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            if self.hosted
                && Button::new("Save")
                    .variant(Variant::PRIMARY)
                    .show(ui)
                    .clicked()
            {
                actions.push(Action::SaveHost);
            }
            if Button::new("Run all")
                .variant(Variant::PRIMARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::RunAll);
            }
            if Button::new("Restart kernel")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::RestartKernel);
            }
            if Button::new("+ Input cell")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::AddCell(
                    notebook.cells.len().saturating_sub(1),
                    CellKind::Input,
                ));
            }
            if Button::new("+ Markdown cell")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::AddCell(
                    notebook.cells.len().saturating_sub(1),
                    CellKind::Markdown,
                ));
            }
            if Button::new("Export")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::ExportNotebook);
            }
            if Button::new("Copy LaTeX")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::CopyLatex);
            }
            if Button::new("Export PDF")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::ExportPdf);
            }
            if Button::new("Export Markdown")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::ExportMarkdown);
            }
            if Button::new("Help")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                actions.push(Action::SetHelp(true));
            }
            if !self.hosted
                && Button::new("Delete")
                    .variant(Variant::DANGER)
                    .show(ui)
                    .clicked()
            {
                actions.push(Action::RequestDeleteNotebook);
            }
        });
        ui.add_space(8.0);

        if let Some(title) = self.confirm_delete.clone() {
            let output = Notice::new(
                Tone::Warn,
                format!("Delete \u{201c}{title}\u{201d} and its saved file?"),
            )
            .title("Delete notebook")
            .layout(NoticeLayout::Bar)
            .action(NoticeAction::new("Delete"))
            .action(NoticeAction::new("Cancel"))
            .show(ui);
            match output.action {
                Some(0) => actions.push(Action::DeleteNotebook),
                Some(1) => actions.push(Action::CancelDelete),
                _ => {}
            }
            ui.add_space(8.0);
        }

        if let Some(flash) = self.flash.clone() {
            let output = Notice::new(flash.tone(), flash.message)
                .layout(NoticeLayout::Inline)
                .dismiss()
                .show(ui);
            if output.dismissed {
                self.flash = None;
            }
            ui.add_space(6.0);
        }

        let mut edited = false;
        egui::ScrollArea::vertical()
            .id_salt("notebook-cells")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(2.0);
                for ci in 0..cell_count {
                    let cell = &mut notebook.cells[ci];
                    let cell_id = cell.id.clone();
                    let kind = cell.kind;
                    let card = Frame::new()
                        .fill(palette.raised)
                        .stroke(Stroke::new(1.0, palette.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (label, color) = match kind {
                                    CellKind::Input => (format!("In [{}]", ci + 1), palette.accent),
                                    CellKind::Markdown => ("Markdown".to_string(), palette.muted),
                                };
                                ui.label(
                                    RichText::new(label)
                                        .size(body_size * 0.85)
                                        .strong()
                                        .color(color),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if Button::new("Delete")
                                        .variant(Variant::GHOST)
                                        .size(ControlSize::Sm)
                                        .tight()
                                        .id_salt((cell_id.as_str(), "delete"))
                                        .show(ui)
                                        .clicked()
                                    {
                                        actions.push(Action::DeleteCell(ci));
                                    }
                                    if ci + 1 < cell_count
                                        && Button::new("Down")
                                            .variant(Variant::GHOST)
                                            .size(ControlSize::Sm)
                                            .tight()
                                            .id_salt((cell_id.as_str(), "down"))
                                            .show(ui)
                                            .clicked()
                                    {
                                        actions.push(Action::MoveCell(ci, false));
                                    }
                                    if ci > 0
                                        && Button::new("Up")
                                            .variant(Variant::GHOST)
                                            .size(ControlSize::Sm)
                                            .tight()
                                            .id_salt((cell_id.as_str(), "up"))
                                            .show(ui)
                                            .clicked()
                                    {
                                        actions.push(Action::MoveCell(ci, true));
                                    }
                                    if kind == CellKind::Input
                                        && Button::new("Run")
                                            .variant(Variant::look(Emphasis::Ghost, Tone::Accent))
                                            .size(ControlSize::Sm)
                                            .tight()
                                            .id_salt((cell_id.as_str(), "run"))
                                            .show(ui)
                                            .clicked()
                                    {
                                        actions.push(Action::RunCell(ci));
                                    }
                                });
                            });
                            ui.add_space(4.0);

                            let mut source = cell.source.clone();
                            match kind {
                                CellKind::Input => {
                                    let output = TextField::new("Input", Bind::bound(&mut source))
                                        .lines(1)
                                        .max_lines(12)
                                        .mono()
                                        .submits()
                                        .sizing(Sizing::FillWidth)
                                        .placeholder("Enter an expression, e.g. diff(sin(x)*x, x);")
                                        .id_salt((cell_id.as_str(), "source"))
                                        .show(ui);
                                    if output.submitted {
                                        actions.push(Action::RunCell(ci));
                                    }
                                }
                                CellKind::Markdown => {
                                    let output =
                                        TextField::new("Markdown", Bind::bound(&mut source))
                                            .lines(2)
                                            .max_lines(10)
                                            .mono()
                                            .sizing(Sizing::FillWidth)
                                            .placeholder(
                                                "Write Markdown; use $...$ or $$...$$ for formulas",
                                            )
                                            .id_salt((cell_id.as_str(), "source"))
                                            .show(ui);
                                    let _ = output;
                                }
                            }
                            if source != cell.source {
                                cell.source = source.clone();
                                edited = true;
                            }

                            if kind == CellKind::Markdown {
                                if !source.trim().is_empty() {
                                    ui.add_space(8.0);
                                    Frame::new()
                                        .fill(palette.panel)
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            math_render::markdown(
                                                ui,
                                                &source,
                                                body_size,
                                                palette.text,
                                                palette.muted,
                                                palette.sunken,
                                            );
                                        });
                                }
                            } else {
                                if !cell.outputs.is_empty() {
                                    ui.add_space(8.0);
                                    Frame::new()
                                        .fill(palette.sunken)
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::same(10))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            for (oi, out) in cell.outputs.iter().enumerate() {
                                                if oi > 0 {
                                                    ui.add_space(6.0);
                                                }
                                                let block = ui.scope(|ui| {
                                                    ui.set_width(ui.available_width());
                                                    if out.kind == "result" {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new("Result")
                                                                    .size(body_size * 0.78)
                                                                    .color(palette.faint),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    if !out.latex.is_empty()
                                                                        && Button::new("LaTeX")
                                                                            .variant(Variant::GHOST)
                                                                            .size(ControlSize::Sm)
                                                                            .tight()
                                                                            .id_salt((
                                                                                cell_id.as_str(),
                                                                                oi,
                                                                                "latex",
                                                                            ))
                                                                            .show(ui)
                                                                            .clicked()
                                                                    {
                                                                        actions.push(
                                                                            Action::CopyToClipboard {
                                                                                text: out.latex.clone(),
                                                                                message: "Copied result LaTeX.".to_string(),
                                                                            },
                                                                        );
                                                                    }
                                                                    if !out.text.is_empty()
                                                                        && Button::new("Copy")
                                                                            .variant(Variant::GHOST)
                                                                            .size(ControlSize::Sm)
                                                                            .tight()
                                                                            .id_salt((
                                                                                cell_id.as_str(),
                                                                                oi,
                                                                                "copy",
                                                                            ))
                                                                            .show(ui)
                                                                            .clicked()
                                                                    {
                                                                        actions.push(
                                                                            Action::CopyToClipboard {
                                                                                text: out.text.clone(),
                                                                                message: "Copied result as code.".to_string(),
                                                                            },
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        });
                                                        ui.add_space(2.0);
                                                    }
                                                    if out.kind == "status" {
                                                        ui.label(
                                                            RichText::new(out.text.clone())
                                                                .size(body_size * 0.9)
                                                                .color(palette.muted),
                                                        );
                                                    } else if out.kind == "plot2d"
                                                        || out.kind == "plot3d"
                                                    {
                                                        if let Some(spec) = &out.plot {
                                                            crate::plot::show(
                                                                ui,
                                                                spec,
                                                                &format!("{cell_id}-{oi}"),
                                                                palette,
                                                            );
                                                        } else {
                                                            ui.label(
                                                                RichText::new(out.text.clone())
                                                                    .size(body_size * 0.9)
                                                                    .color(palette.muted),
                                                            );
                                                        }
                                                    } else {
                                                        math_render::formula(
                                                            ui,
                                                            &out.latex,
                                                            &out.text,
                                                            body_size * 1.02,
                                                            palette.text,
                                                            true,
                                                        );
                                                    }
                                                });
                                                block.response.container_context_menu(|ui| {
                                                    match out.kind.as_str() {
                                                        "result" => {
                                                            if !out.text.is_empty()
                                                                && ui
                                                                    .button("Copy result as code")
                                                                    .clicked()
                                                            {
                                                                actions.push(
                                                                    Action::CopyToClipboard {
                                                                        text: out.text.clone(),
                                                                        message: "Copied result as code."
                                                                            .to_string(),
                                                                    },
                                                                );
                                                                ui.close();
                                                            }
                                                            if !out.latex.is_empty()
                                                                && ui
                                                                    .button("Copy result as LaTeX")
                                                                    .clicked()
                                                            {
                                                                actions.push(
                                                                    Action::CopyToClipboard {
                                                                        text: out.latex.clone(),
                                                                        message: "Copied result LaTeX."
                                                                            .to_string(),
                                                                    },
                                                                );
                                                                ui.close();
                                                            }
                                                            ui.separator();
                                                            if !out.text.is_empty()
                                                                && ui.button("Plot 2D").clicked()
                                                            {
                                                                actions.push(Action::PlotResult {
                                                                    cell_index: ci,
                                                                    expression: out.text.clone(),
                                                                    dimensions: 2,
                                                                });
                                                                ui.close();
                                                            }
                                                            if !out.text.is_empty()
                                                                && ui.button("Plot 3D").clicked()
                                                            {
                                                                actions.push(Action::PlotResult {
                                                                    cell_index: ci,
                                                                    expression: out.text.clone(),
                                                                    dimensions: 3,
                                                                });
                                                                ui.close();
                                                            }
                                                        }
                                                        "status" => {
                                                            if !out.text.is_empty()
                                                                && ui.button("Copy text").clicked()
                                                            {
                                                                actions.push(
                                                                    Action::CopyToClipboard {
                                                                        text: out.text.clone(),
                                                                        message: "Copied text.".to_string(),
                                                                    },
                                                                );
                                                                ui.close();
                                                            }
                                                        }
                                                        "plot2d" | "plot3d" => {
                                                            let latex =
                                                                crate::latex_export::output_to_latex(out);
                                                            if !latex.trim().is_empty()
                                                                && ui
                                                                    .button("Copy plot as LaTeX")
                                                                    .clicked()
                                                            {
                                                                actions.push(
                                                                    Action::CopyToClipboard {
                                                                        text: latex,
                                                                        message: "Copied plot LaTeX."
                                                                            .to_string(),
                                                                    },
                                                                );
                                                                ui.close();
                                                            }
                                                        }
                                                        _ => {}
                                                    }
                                                });
                                            }
                                        });
                                }
                                if let Some(error) = &cell.error {
                                    ui.add_space(6.0);
                                    Notice::new(Tone::Bad, error.clone())
                                        .layout(NoticeLayout::Inline)
                                        .show(ui);
                                }
                            }
                        });
                    let _ = card;
                    ui.add_space(10.0);
                }

                ui.horizontal_wrapped(|ui| {
                    if Button::new("+ Add input cell")
                        .variant(Variant::SECONDARY)
                        .show(ui)
                        .clicked()
                    {
                        actions.push(Action::AddCell(
                            cell_count.saturating_sub(1),
                            CellKind::Input,
                        ));
                    }
                    if Button::new("+ Add Markdown cell")
                        .variant(Variant::SECONDARY)
                        .show(ui)
                        .clicked()
                    {
                        actions.push(Action::AddCell(
                            cell_count.saturating_sub(1),
                            CellKind::Markdown,
                        ));
                    }
                });
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Tip: Ctrl+Enter runs the focused input cell.")
                        .size(body_size * 0.82)
                        .color(palette.faint),
                );
                ui.add_space(12.0);
            });

        if edited {
            self.edited_this_pass = true;
            actions.push(Action::MarkDirty);
        }
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WEB_IMPORTS: RefCell<Vec<Result<Notebook, String>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(target_arch = "wasm32")]
fn spawn_wasm_import(ctx: Context) {
    wasm_bindgen_futures::spawn_local(async move {
        let picked = rfd::AsyncFileDialog::new()
            .add_filter("MathCraft notebook", &["mthc", "json"])
            .set_title("Import notebook")
            .pick_file()
            .await;
        if let Some(handle) = picked {
            let name = handle.file_name();
            let result = async {
                let bytes = handle.read().await;
                let text = String::from_utf8(bytes)
                    .map_err(|_| "notebook file is not UTF-8".to_string())?;
                notebook::parse_imported_notebook(&name, &text)
            }
            .await;
            WEB_IMPORTS.with(|queue| queue.borrow_mut().push(result));
            ctx.request_repaint();
        }
    });
}

impl ShellApp for MathCraftApp {
    fn frame_input(&mut self) -> FrameInput {
        let prefs = self.settings.get();
        let mode = if prefs.appearance.mode == "light" {
            ModeChoice::Light
        } else {
            ModeChoice::Dark
        };
        let theme =
            ThemeId::parse(&prefs.appearance.theme).unwrap_or_else(|_| ThemeId::suite_default());
        let root = RootEnv::new().mode(mode).theme(theme);
        FrameInput::new(root).host(Arc::clone(&self.host))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let app = AppShell::new(WindowKey::main())
            .window_title("MathCraft")
            .body(|ui, _cx, app: &mut MathCraftApp| {
                app.body(ui);
            })
            .show(ui, self);
        let _ = app;
        #[cfg(target_arch = "wasm32")]
        self.flush_host();
    }

    fn tick(&mut self, now: Instant) -> Option<Instant> {
        let tick = self.settings.tick(now);
        if let SaveStatus::Failed(error) = tick.status {
            log::warn!("mathcraft: settings save failed: {error}");
        }
        tick.next_deadline
    }

    fn logic(&mut self, _ctx: &Context) {
        self.drain_wasm_imports();
        #[cfg(target_arch = "wasm32")]
        {
            self.process_host_events();
            self.flush_host();
        }
    }

    fn output(&mut self, _output: FrameOutput) {}

    fn close_requested(&mut self) -> CloseDecision {
        let _ = self.settings.flush();
        CloseDecision::Close
    }
}

impl MathCraftApp {
    fn body(&mut self, ui: &mut Ui) {
        if self.hosted
            && ui.input_mut(|i| i.consume_key(craft::egui::Modifiers::COMMAND, craft::egui::Key::S))
        {
            self.host_save_requested = true;
        }
        let tokens = Env::of(ui).tokens.clone();
        let palette = Palette::from_tokens(&tokens);
        let full = ui.max_rect();
        let sidebar_width = (full.width() * 0.27).clamp(220.0, 300.0);
        let sidebar_rect =
            Rect::from_min_max(full.min, pos2(full.min.x + sidebar_width, full.max.y));
        let main_rect = Rect::from_min_max(pos2(sidebar_rect.max.x, full.min.y), full.max);

        ui.painter().rect_filled(full, 0.0, palette.background);
        ui.painter().rect_filled(sidebar_rect, 0.0, palette.panel);
        ui.painter().line_segment(
            [
                pos2(sidebar_rect.max.x, sidebar_rect.min.y),
                pos2(sidebar_rect.max.x, sidebar_rect.max.y),
            ],
            Stroke::new(1.0, palette.divider),
        );

        let mut actions = Vec::new();

        ui.scope_builder(
            UiBuilder::new()
                .max_rect(sidebar_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                self.draw_sidebar(ui, &palette, &mut actions);
            },
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(main_rect.shrink2(vec2(18.0, 12.0)))
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                self.draw_main(ui, &palette, &mut actions);
            },
        );

        if !actions.is_empty() {
            self.apply_actions(actions);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod plot_expression_tests {
    use super::plot_expression_text;

    #[test]
    fn plot_expression_text_extracts_equation_rhs() {
        assert_eq!(
            plot_expression_text("[y = -sqrt(-x^2 + 0.5), y = sqrt(-x^2 + 0.5)]"),
            "[-sqrt(-x^2 + 0.5), sqrt(-x^2 + 0.5)]"
        );
        assert_eq!(plot_expression_text("y = x^2 - 1"), "x^2 - 1");
        assert_eq!(plot_expression_text("sin(x)"), "sin(x)");
    }
}
