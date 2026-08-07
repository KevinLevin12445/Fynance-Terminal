mod commands;
mod event_bridge;
mod state;

use ak_core::app::AkTerminalApp;
use ak_core::config::AppConfig;
use ak_core::gateway::{ApiRequest, ApiResponse};
use state::AppState;
use std::net::TcpStream;
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;
use tauri_plugin_shell::ShellExt;

/// Port the bundled MT5 bridge sidecar listens on. Must match
/// `AppConfig::default().mt5_port` in `ak-core` and `MT5_BRIDGE_PORT` in
/// `bridge/mt5/server.py`.
const MT5_BRIDGE_PORT: u16 = 8228;

/// True if something is already accepting TCP connections on the bridge
/// port — either a bridge started manually (e.g. via `start-dev.ps1` during
/// development) or a previous AK-TERMINAL instance's sidecar that didn't
/// shut down cleanly. In that case we reuse it instead of spawning a
/// second copy, which would just crash on `bind: address already in use`.
fn bridge_port_is_taken() -> bool {
    let addr = format!("127.0.0.1:{MT5_BRIDGE_PORT}").parse().unwrap();
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// Spawn the bundled `ak-mt5-bridge` sidecar and block (briefly) until it
/// answers on its port, so the very first symbol sync inside
/// `AkTerminalApp::new()` has a real chance of succeeding immediately
/// instead of waiting for the ~30s background retry cycle.
///
/// Never fails the app launch: if the sidecar can't be spawned or doesn't
/// come up in time, we log and continue in degraded mode — exactly how the
/// rest of this codebase already treats a missing MT5 bridge or database.
fn spawn_bridge_sidecar(app: &tauri::AppHandle) -> Option<tauri_plugin_shell::process::CommandChild> {
    if bridge_port_is_taken() {
        tracing::info!(
            port = MT5_BRIDGE_PORT,
            "MT5 bridge already listening — reusing existing instance instead of spawning sidecar"
        );
        return None;
    }

    let sidecar_res = app.shell().sidecar("ak-mt5-bridge")
        .or_else(|_| app.shell().sidecar("binaries/ak-mt5-bridge"));

    let child = match sidecar_res {
        Ok(cmd) => {
            match cmd.spawn() {
                Ok((mut rx, child)) => {
                    tauri::async_runtime::spawn(async move {
                        use tauri_plugin_shell::process::CommandEvent;
                        while let Some(event) = rx.recv().await {
                            match event {
                                CommandEvent::Stdout(line) | CommandEvent::Stderr(line) => {
                                    tracing::debug!(target: "mt5_bridge", "{}", String::from_utf8_lossy(&line).trim_end());
                                }
                                CommandEvent::Error(e) => tracing::warn!(target: "mt5_bridge", error = %e, "sidecar error"),
                                CommandEvent::Terminated(payload) => {
                                    tracing::warn!(target: "mt5_bridge", code = ?payload.code, "MT5 bridge sidecar exited");
                                }
                                _ => {}
                            }
                        }
                    });
                    Some(child)
                }
                Err(e) => {
                    tracing::error!(error = %e, "failed to spawn ak-mt5-bridge sidecar");
                    None
                }
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to resolve ak-mt5-bridge sidecar binary");
            None
        }
    };

    if child.is_none() {
        tracing::info!("Attempting direct fallback process spawn for MT5 bridge...");
        let fallback_paths = [
            "apps/desktop/src-tauri/binaries/ak-mt5-bridge-x86_64-pc-windows-msvc.exe",
            "src-tauri/binaries/ak-mt5-bridge-x86_64-pc-windows-msvc.exe",
            "binaries/ak-mt5-bridge-x86_64-pc-windows-msvc.exe",
        ];
        let mut spawned = false;
        for path in &fallback_paths {
            if std::path::Path::new(path).exists() {
                if let Ok(_child) = std::process::Command::new(path).spawn() {
                    tracing::info!(path = %path, "Spawned MT5 bridge executable via fallback");
                    spawned = true;
                    break;
                }
            }
        }

        if !spawned {
            let py_scripts = [
                "bridge/mt5/server.py",
                "../../bridge/mt5/server.py",
                "../bridge/mt5/server.py",
            ];
            for script in &py_scripts {
                if std::path::Path::new(script).exists() {
                    for py in &["python", "python3", "py"] {
                        if let Ok(_child) = std::process::Command::new(py).arg(script).spawn() {
                            tracing::info!(script = %script, py = %py, "Spawned MT5 bridge script via python fallback");
                            spawned = true;
                            break;
                        }
                    }
                    if spawned { break; }
                }
            }
        }
    }

    // Bounded wait — mirrors `Wait-Http` in scripts/start-dev.ps1, but capped
    // short because the rest of the app already tolerates a slow/late bridge.
    for _ in 0..20 {
        if bridge_port_is_taken() {
            tracing::info!(port = MT5_BRIDGE_PORT, "MT5 bridge sidecar is up");
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    child
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            // Launch the MT5 bridge sidecar FIRST, before AkTerminalApp::new()
            // touches the database/MT5 services, so the initial broker symbol
            // sync (inside ServiceRegistry::new) has a live bridge to talk to
            // on the first try instead of failing and waiting ~30s to retry.
            let bridge_child = spawn_bridge_sidecar(app.handle());

            // Use Tauri's own embedded Tokio runtime for async initialisation.
            // A manually-created `tokio::runtime::Runtime` must not be used here:
            // after `rt.block_on()` returns the thread loses its runtime context,
            // so any subsequent `tokio::spawn` (e.g. inside start_event_bridge)
            // would panic with "no reactor running".
            let config = AppConfig::default();

            // ── Panic-safe initialization ──────────────────────────────────
            // If init fails, propagate the error to Tauri (non-panic).
            // If start() fails (e.g. MT5 offline), log and continue degraded.
            let ak_app = tauri::async_runtime::block_on(AkTerminalApp::new(config))
                .map_err(|e| {
                    tracing::error!(error = %e, "AK-TERMINAL initialization FAILED");
                    e
                })?;

            if let Err(e) = tauri::async_runtime::block_on(ak_app.start()) {
                tracing::warn!(
                    error = %e,
                    "AK-TERMINAL service start error — continuing in degraded mode"
                );
            }

            // start_event_bridge uses tauri::async_runtime::spawn internally,
            // which is safe here because Tauri's runtime is already running.
            event_bridge::start_event_bridge(app.handle().clone(), ak_app.event_bus.clone());

            app.manage(AppState {
                app: ak_app,
                bridge_sidecar: Mutex::new(bridge_child),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::api_call,
            commands::get_health,
            commands::preflight,
            commands::list_strategies,
        ])
        .build(tauri::generate_context!())
        .expect("error while building AK-TERMINAL")
        .run(|app_handle, event| {
            // Kill the bridge sidecar we own (if any) when AK-TERMINAL exits,
            // so a closed app never leaves an orphaned bridge process bound
            // to the port — that's exactly what would block the next launch
            // with "address already in use".
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    if let Ok(mut guard) = state.bridge_sidecar.lock() {
                        if let Some(child) = guard.take() {
                            tracing::info!("shutting down MT5 bridge sidecar");
                            let _ = child.kill();
                        }
                    }
                }
            }
        });
}

pub async fn handle_api(state: &AppState, path: &str, body: serde_json::Value) -> ApiResponse {
    let request = ApiRequest {
        method: "POST".into(),
        path: path.into(),
        body,
    };
    state.app.gateway.handle(request).await
}
