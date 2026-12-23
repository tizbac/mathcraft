use craft::behavior::placement::Defaults;
use craft::ui::shell::app::{AppSpec, run};

use mathcraft_app::app::MathCraftApp;

fn main() {
    if std::env::args().any(|arg| arg == "--version" || arg == "-V") {
        println!("MathCraft {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let spec = AppSpec::new(
        "mathcraft",
        "MathCraft",
        Defaults::new([1180.0, 820.0], [760.0, 520.0]),
    )
    .icon(include_bytes!("../../../assets/app-icon/mathcraft-256.png"));
    if let Err(error) = run(spec, MathCraftApp::new) {
        eprintln!("mathcraft: {error:?}");
        std::process::exit(1);
    }
}
