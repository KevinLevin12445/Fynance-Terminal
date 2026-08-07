use std::sync::Mutex;

use ak_core::app::AkTerminalApp;
use tauri_plugin_shell::process::CommandChild;

/// Shared application state managed by Tauri.
/// The Tokio runtime is NOT stored here: Tauri owns its own embedded runtime
/// (`tauri::async_runtime`), and all async work is dispatched through it.
pub struct AppState {
    pub app: AkTerminalApp,
    /// Handle to the bundled MT5 bridge sidecar process, if AK-TERMINAL
    /// spawned one itself (i.e. nothing was already listening on the bridge
    /// port at startup). `None` if an externally-managed bridge instance
    /// was detected and reused instead. Wrapped in `Mutex` so it can be
    /// taken and killed exactly once from the exit handler.
    pub bridge_sidecar: Mutex<Option<CommandChild>>,
}
