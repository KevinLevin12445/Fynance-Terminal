/**
 * AK-TERMINAL — Startup Health Widget
 *
 * Calls GET /api/v1/system/preflight on mount and on a 30-second refresh cycle.
 * Displays per-service status (MT5, PostgreSQL, Redis, Gateway, EventBus) plus
 * live metrics (request count, error rate, avg latency, uptime).
 *
 * Designed to be embedded in the MonitoringPanel header OR shown as a
 * standalone modal on first launch when the system is in a degraded state.
 */

import { useCallback, useEffect, useState } from "react";
import { apiCall } from "../api/client";

// ── Types ─────────────────────────────────────────────────────────────────────

interface ServiceStatus {
  status: "ok" | "degraded" | "critical" | string;
  message: string;
  required: boolean;
}

interface PreflightMetrics {
  request_count: number;
  error_count: number;
  error_rate_pct: number;
  avg_latency_us: number;
}

interface PreflightResult {
  overall: "ok" | "degraded" | "critical" | string;
  timestamp: string;
  uptime_secs: number;
  services: {
    mt5: ServiceStatus;
    postgres: ServiceStatus;
    redis: ServiceStatus;
    gateway: ServiceStatus;
    event_bus: ServiceStatus;
  };
  metrics: PreflightMetrics;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function statusColor(s: string) {
  if (s === "ok") return "var(--ak-green)";
  if (s === "degraded") return "#f0b90b";
  return "#ff4141";
}

function statusIcon(s: string) {
  if (s === "ok") return "●";
  if (s === "degraded") return "◐";
  return "✕";
}

function overallBgColor(s: string) {
  if (s === "ok") return "rgba(0,212,170,0.06)";
  if (s === "degraded") return "rgba(240,185,11,0.08)";
  return "rgba(255,65,65,0.10)";
}

function fmtUptime(secs: number): string {
  if (secs < 60) return `${secs}s`;
  if (secs < 3600) return `${Math.floor(secs / 60)}m ${secs % 60}s`;
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return `${h}h ${m}m`;
}

const SERVICE_LABELS: Record<string, string> = {
  mt5: "MT5 BRIDGE",
  postgres: "POSTGRESQL",
  redis: "REDIS BUS",
  gateway: "API GATEWAY",
  event_bus: "EVENT BUS",
};

// ── Row component ─────────────────────────────────────────────────────────────

function ServiceRow({
  name,
  svc,
}: {
  name: string;
  svc: ServiceStatus;
}) {
  return (
    <div
      style={{
        display: "flex",
        alignItems: "flex-start",
        gap: 10,
        padding: "6px 0",
        borderBottom: "1px solid #1a1a1a",
      }}
    >
      <span
        style={{
          color: statusColor(svc.status),
          fontSize: 13,
          lineHeight: 1,
          marginTop: 1,
          flexShrink: 0,
        }}
      >
        {statusIcon(svc.status)}
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div
          style={{
            fontSize: 10,
            fontWeight: 700,
            letterSpacing: "0.06em",
            color: statusColor(svc.status),
          }}
        >
          {SERVICE_LABELS[name] ?? name.toUpperCase()}
          {svc.required && (
            <span style={{ color: "#555", fontWeight: 400, marginLeft: 6 }}>
              [required]
            </span>
          )}
        </div>
        <div
          style={{
            fontSize: 10,
            color: "var(--ak-text-dim)",
            marginTop: 2,
            whiteSpace: "nowrap",
            overflow: "hidden",
            textOverflow: "ellipsis",
          }}
        >
          {svc.message}
        </div>
      </div>
    </div>
  );
}

// ── Main Widget ───────────────────────────────────────────────────────────────

interface Props {
  /** If true, renders as a compact banner instead of full panel */
  compact?: boolean;
  /** Refresh interval in ms (default 30_000) */
  refreshMs?: number;
}

export default function PreflightWidget({ compact = false, refreshMs = 30_000 }: Props) {
  const [result, setResult] = useState<PreflightResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [lastRefresh, setLastRefresh] = useState<Date | null>(null);

  const runPreflight = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const r = await apiCall<PreflightResult>("/api/v1/system/preflight", {});
      setResult(r);
      setLastRefresh(new Date());
    } catch (e: unknown) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(msg);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    runPreflight();
    const id = setInterval(runPreflight, refreshMs);
    return () => clearInterval(id);
  }, [runPreflight, refreshMs]);

  // ── Compact banner (for header use) ────────────────────────────────────────

  if (compact) {
    const overall = result?.overall ?? "unknown";
    const label =
      loading
        ? "CHECKING…"
        : error
        ? "UNAVAILABLE"
        : overall === "ok"
        ? "ALL SYSTEMS OPERATIONAL"
        : overall === "degraded"
        ? "DEGRADED"
        : "CRITICAL";

    return (
      <div
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 6,
          padding: "3px 10px",
          borderRadius: 3,
          background: loading || error ? "rgba(255,255,255,0.04)" : overallBgColor(overall),
          border: `1px solid ${loading || error ? "#2a2a2a" : statusColor(overall)}44`,
          cursor: "pointer",
          userSelect: "none",
        }}
        onClick={runPreflight}
        title={`Last refresh: ${lastRefresh?.toLocaleTimeString() ?? "never"}`}
      >
        <span
          style={{
            color: loading || error ? "#555" : statusColor(overall),
            fontSize: 8,
          }}
        >
          ●
        </span>
        <span
          style={{
            fontSize: 9,
            fontWeight: 700,
            letterSpacing: "0.08em",
            color: loading || error ? "#666" : statusColor(overall),
          }}
        >
          {label}
        </span>
      </div>
    );
  }

  // ── Full panel ──────────────────────────────────────────────────────────────

  const overall = result?.overall ?? "unknown";

  return (
    <div
      className="ak-panel"
      style={{ background: result ? overallBgColor(overall) : undefined }}
    >
      {/* Header */}
      <div
        className="ak-panel-header"
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <span>SYSTEM PREFLIGHT</span>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          {result && (
            <span
              style={{
                fontSize: 9,
                fontWeight: 700,
                letterSpacing: "0.1em",
                color: statusColor(overall),
                padding: "1px 6px",
                border: `1px solid ${statusColor(overall)}55`,
                borderRadius: 2,
              }}
            >
              {overall.toUpperCase()}
            </span>
          )}
          <button
            onClick={runPreflight}
            disabled={loading}
            style={{
              fontSize: 9,
              background: "none",
              border: "1px solid #2a2a2a",
              borderRadius: 2,
              color: "#666",
              padding: "1px 6px",
              cursor: "pointer",
            }}
          >
            {loading ? "…" : "↺ REFRESH"}
          </button>
        </div>
      </div>

      <div className="ak-panel-body">
        {/* Error state */}
        {error && (
          <div
            style={{
              padding: "8px 12px",
              background: "rgba(255,65,65,0.08)",
              border: "1px solid rgba(255,65,65,0.2)",
              borderRadius: 3,
              color: "#ff4141",
              fontSize: 10,
              marginBottom: 10,
            }}
          >
            Preflight unreachable: {error}
          </div>
        )}

        {/* Loading spinner */}
        {loading && !result && (
          <div style={{ color: "var(--ak-text-dim)", fontSize: 10, padding: 8 }}>
            Running preflight…
          </div>
        )}

        {/* Services */}
        {result && (
          <>
            <div style={{ marginBottom: 12 }}>
              {Object.entries(result.services).map(([name, svc]) => (
                <ServiceRow key={name} name={name} svc={svc as ServiceStatus} />
              ))}
            </div>

            {/* Metrics grid */}
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(4, 1fr)",
                gap: 6,
                marginBottom: 8,
              }}
            >
              {[
                {
                  label: "UPTIME",
                  value: fmtUptime(result.uptime_secs),
                  color: "var(--ak-green)",
                },
                {
                  label: "REQUESTS",
                  value: result.metrics.request_count.toLocaleString(),
                  color: "var(--ak-text)",
                },
                {
                  label: "ERROR RATE",
                  value: `${result.metrics.error_rate_pct.toFixed(2)}%`,
                  color:
                    result.metrics.error_rate_pct > 5
                      ? "#ff4141"
                      : result.metrics.error_rate_pct > 1
                      ? "#f0b90b"
                      : "var(--ak-green)",
                },
                {
                  label: "AVG LATENCY",
                  value:
                    result.metrics.avg_latency_us > 1000
                      ? `${(result.metrics.avg_latency_us / 1000).toFixed(1)}ms`
                      : `${result.metrics.avg_latency_us.toFixed(0)}µs`,
                  color:
                    result.metrics.avg_latency_us > 500_000
                      ? "#ff4141"
                      : result.metrics.avg_latency_us > 100_000
                      ? "#f0b90b"
                      : "var(--ak-green)",
                },
              ].map((m) => (
                <div
                  key={m.label}
                  style={{
                    background: "#0d0d0d",
                    border: "1px solid #1e1e1e",
                    borderRadius: 3,
                    padding: "6px 8px",
                    textAlign: "center",
                  }}
                >
                  <div style={{ fontSize: 16, fontWeight: 700, color: m.color }}>
                    {m.value}
                  </div>
                  <div
                    style={{
                      fontSize: 8,
                      color: "var(--ak-text-dim)",
                      letterSpacing: "0.07em",
                      marginTop: 2,
                    }}
                  >
                    {m.label}
                  </div>
                </div>
              ))}
            </div>

            {/* Footer */}
            <div
              style={{
                fontSize: 9,
                color: "#444",
                textAlign: "right",
                marginTop: 4,
              }}
            >
              Checked: {lastRefresh?.toLocaleTimeString() ?? "—"} ·
              Auto-refresh every {refreshMs / 1000}s
            </div>
          </>
        )}
      </div>
    </div>
  );
}
