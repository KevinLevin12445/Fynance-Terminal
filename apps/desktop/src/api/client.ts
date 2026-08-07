import { invoke } from "@tauri-apps/api/core";

export async function apiCall<T = unknown>(
  path: string,
  body: Record<string, unknown> = {}
): Promise<T> {
  return invoke<T>("api_call", { path, body });
}

export async function getHealth(): Promise<{ status: string }> {
  return invoke("get_health");
}

export async function listStrategies(): Promise<[string, string][]> {
  return invoke("list_strategies");
}
