//! MathCraft in the browser, built with Trunk (`trunk build --release`).
#![cfg_attr(target_arch = "wasm32", allow(clippy::unused_unit))]

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast as _;
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let Some(canvas) = document
            .get_element_by_id("mathcraft_canvas")
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };
        use craft::behavior::placement::Defaults;
        use craft::ui::shell::app::{AppSpec, start_web};
        let spec = AppSpec::new(
            "mathcraft",
            "MathCraft",
            Defaults::new([1180.0, 820.0], [760.0, 520.0]),
        );
        let result = start_web(canvas, spec, mathcraft_app::app::MathCraftApp::new).await;
        if let Some(loading) = document.get_element_by_id("mathcraft_loading") {
            match result {
                Ok(_runner) => {
                    loading.remove();
                }
                Err(error) => {
                    loading.set_inner_html(&format!(
                        "<p>MathCraft failed to start: {error:?}</p><p>A browser with WebGPU or WebGL2 is required.</p>"
                    ));
                }
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!(
        "mathcraft-web only runs in the browser: build it with `trunk build --release` in crates/web"
    );
}
