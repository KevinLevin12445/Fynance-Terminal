use crate::handle_api;
use crate::state::AppState;
use serde_json::Value;
use tauri::State;

#[tauri::command]
pub async fn api_call(
    state: State<'_, AppState>,
    path: String,
    body: Value,
) -> Result<Value, String> {
    let response = handle_api(&state, &path, body).await;
    if response.status >= 400 {
        return Err(response.body.to_string());
    }
    Ok(response.body)
}

#[tauri::command]
pub async fn get_health(state: State<'_, AppState>) -> Result<Value, String> {
    let response = handle_api(&state, "/health", Value::Null).await;
    Ok(response.body)
}

/// Structured preflight check — returns service health and metrics.
#[tauri::command]
pub async fn preflight(state: State<'_, AppState>) -> Result<Value, String> {
    let response = handle_api(&state, "/api/v1/system/preflight", Value::Null).await;
    Ok(response.body)
}

#[tauri::command]
pub async fn list_strategies(state: State<'_, AppState>) -> Result<Value, String> {
    let strategies = state
        .app
        .services
        .strategy
        .list_strategies()
        .await;
    Ok(serde_json::json!(strategies))
}
