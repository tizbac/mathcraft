//! Browser host bridge for the Craft `?host=parent` contract used by linchange
//! Files and the Apps page: a notebook opened by the host arrives as bytes and
//! saves go back through `postMessage`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use craft::egui::Context;
use craft::web_host::web::{Host, Message};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsValue;

/// What the host asked this editor to do.
pub enum Event {
    /// Open this notebook. The host already cleaned the name.
    Open { name: Option<String>, bytes: Vec<u8> },
}

/// A live connection to the hosting page.
pub struct WebBridge {
    host: Host,
    events: Rc<RefCell<Vec<Event>>>,
    save_requested: Rc<Cell<bool>>,
    dirty_sent: Option<bool>,
}

impl WebBridge {
    /// Connect to the same-origin parent when the URL has `?host=parent`.
    pub fn connect(app: &'static str, canvas_id: &str, ctx: Context) -> Option<Self> {
        let window = web_sys::window()?;
        let document = window.document()?;
        let canvas = document.get_element_by_id(canvas_id)?;
        let host = Host::connect(app, &canvas)?;

        let events: Rc<RefCell<Vec<Event>>> = Rc::new(RefCell::new(Vec::new()));
        let save_requested = Rc::new(Cell::new(false));

        let events_in = events.clone();
        let ctx_in = ctx.clone();
        let host_in = host.clone();
        host.listen(move |message| match message {
            Message::Open { name, data } => match data.bytes(64 << 20) {
                Ok(bytes) => {
                    events_in.borrow_mut().push(Event::Open { name, bytes });
                    ctx_in.request_repaint();
                }
                Err(error) => {
                    let _ = host_in.post_failed(
                        &format!("could not open the notebook: {error:?}"),
                        None,
                    );
                }
            },
            _ => {}
        });

        // linchange's editor host triggers autosave through `window.<app>.execute('file.save')`.
        let save_flag = save_requested.clone();
        let ctx_ctl = ctx.clone();
        let api = js_sys::Object::new();
        let execute = Closure::<dyn FnMut(String, JsValue) -> js_sys::Promise>::new(
            move |command: String, _params: JsValue| match command.as_str() {
                "file.save" | "file.save_as" => {
                    save_flag.set(true);
                    ctx_ctl.request_repaint();
                    js_sys::Promise::resolve(&JsValue::UNDEFINED)
                }
                other => js_sys::Promise::reject(&JsValue::from_str(&format!(
                    "unsupported command: {other}"
                ))),
            },
        );
        let _ = js_sys::Reflect::set(&api, &JsValue::from_str("execute"), execute.as_ref());
        execute.forget();
        let _ = js_sys::Reflect::set(&window, &JsValue::from_str(app), &api);

        let _ = host.post_ready(env!("CARGO_PKG_VERSION"), false);
        Some(Self {
            host,
            events,
            save_requested,
            dirty_sent: None,
        })
    }

    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    pub fn take_save_request(&self) -> bool {
        self.save_requested.replace(false)
    }

    pub fn post_save(&self, name: &str, bytes: &[u8], save_as: bool) -> Result<(), String> {
        self.host.post_save(name, bytes, None, save_as)
    }

    pub fn post_dirty(&mut self, dirty: bool) {
        if self.dirty_sent != Some(dirty) {
            self.host.post_dirty(dirty);
            self.dirty_sent = Some(dirty);
        }
    }

    pub fn post_failed(&self, error: &str) {
        let _ = self.host.post_failed(error, None);
    }
}
