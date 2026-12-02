//! Ghibli-themed, animated Windows setup wizard for `paraDL` (`paradl-setup`).

mod installer;

#[cfg(windows)]
fn run_windows_setup() -> Result<(), String> {
    use serde::Deserialize;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    use crate::installer::{
        InstallConfig, InstallProgress, apply_windows_integration, default_install_dir,
        extract_payload, launch_installed_gui,
    };

    const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));
    const HTML_TEMPLATE: &str = include_str!("../ui/index.html");
    const LOGO_PNG: &[u8] = include_bytes!("../../paradl-gui/ui/paradl-logo.png");

    #[derive(Debug)]
    enum SetupEvent {
        Progress(InstallProgress),
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "action", rename_all = "camelCase")]
    enum IpcCommand {
        Install {
            config: InstallConfig,
        },
        Launch {
            #[serde(rename = "installDir")]
            install_dir: String,
        },
        Close,
    }

    use base64::Engine as _;
    let default_dir = default_install_dir();
    let default_dir_json = serde_json::to_string(&default_dir).map_err(|e| e.to_string())?;
    let logo_b64 = base64::engine::general_purpose::STANDARD.encode(LOGO_PNG);
    let html = HTML_TEMPLATE
        .replace(
            "window.__DEFAULT_INSTALL_DIR__ ||",
            &format!("{default_dir_json} ||"),
        )
        .replace(
            "__PARADL_LOGO_URI__",
            &format!("data:image/png;base64,{logo_b64}"),
        );

    let event_loop = EventLoopBuilder::<SetupEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("paraDL Setup")
        .with_inner_size(LogicalSize::new(760.0, 520.0))
        .with_resizable(false)
        .build(&event_loop)
        .map_err(|e| format!("failed to create setup window: {e}"))?;

    let webview = WebViewBuilder::new()
        .with_html(html)
        .with_ipc_handler(move |request| {
            let Ok(cmd) = serde_json::from_str::<IpcCommand>(request.body()) else {
                return;
            };
            match cmd {
                IpcCommand::Install { config } => {
                    let tx = proxy.clone();
                    std::thread::spawn(move || {
                        let emit = |progress: InstallProgress| {
                            let _ = tx.send_event(SetupEvent::Progress(progress));
                        };
                        let dest = std::path::PathBuf::from(&config.install_dir);
                        let res = extract_payload(PAYLOAD, &dest, emit)
                            .and_then(|_| apply_windows_integration(&config, emit));
                        match res {
                            Ok(()) => emit(InstallProgress {
                                stage: "done".to_owned(),
                                message: "Installation complete.".to_owned(),
                                percent: 100,
                            }),
                            Err(err) => emit(InstallProgress {
                                stage: "error".to_owned(),
                                message: err,
                                percent: 0,
                            }),
                        }
                    });
                }
                IpcCommand::Launch { install_dir } => {
                    let _ = launch_installed_gui(&install_dir);
                    std::process::exit(0);
                }
                IpcCommand::Close => {
                    std::process::exit(0);
                }
            }
        })
        .build(&window)
        .map_err(|e| format!("failed to create WebView2 setup UI: {e}"))?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(SetupEvent::Progress(progress)) => {
                if let Ok(json) = serde_json::to_string(&progress) {
                    let _ =
                        webview.evaluate_script(&format!("window.__onInstallProgress({json});"));
                }
            }
            _ => {}
        }
    });
}

fn main() {
    #[cfg(windows)]
    {
        if let Err(err) = run_windows_setup() {
            eprintln!("paradl-setup error: {err}");
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = installer::default_install_dir();
        println!(
            "paradl-setup is a Windows GUI installer. Run `cargo test -p paradl-setup` to test payload extraction."
        );
    }
}
