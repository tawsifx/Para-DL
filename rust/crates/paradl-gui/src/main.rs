//! Standalone `paradl-gui` binary entry point.

use paradl_gui::{GuiOptions, run_gui};

fn main() {
    let mut opts = GuiOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--web" => opts.web = true,
            "--headless" => opts.headless = true,
            "--port" => {
                if let Some(p) = args.next().and_then(|v| v.parse::<u16>().ok()) {
                    opts.port = p;
                }
            }
            "--host" => {
                if let Some(h) = args.next() {
                    opts.host = h;
                }
            }
            _ => {}
        }
    }

    if let Err(err) = run_gui(opts) {
        eprintln!("paradl-gui error: {err}");
        std::process::exit(1);
    }
}
