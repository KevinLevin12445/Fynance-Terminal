/**
 * AK-TERMINAL — Monitoring & Observability Panel
 *
 * Real-time system health dashboard.
 * Tabs: OVERVIEW | AUDIT TRAIL | EVENT BUS | LATENCY
 *
 * Data sources:
 *   /api/v1/monitoring/stats   – request counters, error rate, avg latency
 *   /api/v1/monitoring/audit   – rotating audit log (last 200 requests)
 *   /health                    – postgres + MT5 service health
 *   ak-event (Tauri IPC)       – live event bus activity by topic
 */

import { useCallback, useEffect, useRef, useState } from "react";
import Plot from "react-plotly.js";
import { listen } from "@tauri-apps/api/event";
import { apiCall, getHealth } from "../../api/client";

// ── Types ─────────────────────────────────────────────────────────────────────

interface MonitoringStats {
  total_requests: number;
  total_errors:   number;
  error_rate_pct: number;
  avg_latency_us: number;
  recent_audit:   AuditEntry[];
}

interface AuditEntry {
  request_id:  number;
  path:        string;
  method:      string;
  status:      number;
  duration_us: number;
  timestamp:   string;
  error:       string | null;
}

interface HealthResult {
  status:   string;
  postgres: boolean;
  mt5:      boolean | { connected: boolean };
}

interface EventStat {
  topic:     string;
  count:     number;
  last_seen: string;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function statusColor(status: number): string {
  if (status < 300) return "var(--ak-green)";
  if (status < 400) return "#f0b90b";
  return "#ff4141";
}
function fmtLatency(us: number): string {
  if (us < 1_000)     return `${us.toFixed(0)} µs`;
  if (us < 1_000_000) return `${(us / 1_000).toFixed(1)} ms`;
  return `${(us / 1_000_000).toFixed(2)} s`;
}
function fmtTime(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString("en-US", {
      hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit",
    });
  } catch { return iso.slice(11, 19); }
}
function mt5Ok(mt5: HealthResult["mt5"]): boolean {
  if (typeof mt5 === "boolean") return mt5;
  return !!mt5?.connected;
}
function healthDot(ok: boolean) {
  return (
    <span style={{
      display: "inline-block", width: 9, height: 9, borderRadius: "50%",
      background: ok ? "var(--ak-green)" : "#ff4141",
      marginRight: 6, verticalAlign: "middle",
    }} />
  );
}

// ── Latency Sparkline ─────────────────────────────────────────────────────────

function LatencySparkline({ history }: { history: number[] }) {
  if (history.length < 3) return null;
  const ms = history.map((v) => v / 1_000);
  const peak = Math.max(...ms);
  const color = peak > 500 ? "#ff4141" : peak > 100 ? "#f0b90b" : "var(--ak-green)";
  return (
    <Plot
      data={[{
        x: history.map((_, i) => i),
        y: ms,
        type: "scatter", mode: "lines",
        line: { color, width: 1.5 },
        fill: "tozeroy",
        fillcolor: color === "var(--ak-green)" ? "rgba(0,212,170,0.07)"
          : color === "#f0b90b" ? "rgba(240,185,11,0.07)"
          : "rgba(255,65,65,0.07)",
        name: "Avg latency ms",
        showlegend: false,
      }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 9, family: "Consolas" },
        margin: { t: 4, b: 24, l: 50, r: 10 },
        xaxis: { visible: false },
        yaxis: { gridcolor: "#1e1e1e", title: "ms", titlefont: { size: 9 } },
        height: 130, showlegend: false,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── Request Rate Bars ─────────────────────────────────────────────────────────

function RequestRateChart({ history }: { history: number[] }) {
  if (history.length < 3) return null;
  return (
    <Plot
      data={[{
        x: history.map((_, i) => i),
        y: history,
        type: "bar",
        marker: { color: history.map((v) => v > 0 ? "rgba(74,158,255,0.7)" : "rgba(74,158,255,0.15)") },
        name: "Req / 3 s",
        showlegend: false,
      }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 9, family: "Consolas" },
        margin: { t: 4, b: 24, l: 40, r: 10 },
        xaxis: { visible: false },
        yaxis: { gridcolor: "#1e1e1e", title: "req", titlefont: { size: 9 } },
        height: 130, showlegend: false,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── Event Bus Bar Chart ───────────────────────────────────────────────────────

function EventBusChart({ stats }: { stats: EventStat[] }) {
  if (stats.length === 0) return null;
  const sorted = [...stats].sort((a, b) => b.count - a.count);
  return (
    <Plot
      data={[{
        x: sorted.map((s) => s.count),
        y: sorted.map((s) => s.topic),
        type: "bar", orientation: "h",
        marker: { color: "rgba(0,212,170,0.7)" },
        text: sorted.map((s) => String(s.count)),
        textposition: "outside" as const,
        textfont: { size: 9 },
        showlegend: false,
      }]}
      layout={{
        paper_bgcolor: "transparent", plot_bgcolor: "transparent",
        font: { color: "#888", size: 9, family: "Consolas" },
        margin: { t: 4, b: 30, l: 120, r: 50 },
        xaxis: { gridcolor: "#1e1e1e", title: "events received", titlefont: { size: 9 } },
        yaxis: { gridcolor: "#1e1e1e" },
        height: 220, showlegend: false,
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%" }}
    />
  );
}

// ── Panel ─────────────────────────────────────────────────────────────────────

type MonTab = "overview" | "audit" | "events" | "latency";

const TABS: { id: MonTab; label: string }[] = [
  { id: "overview", label: "OVERVIEW"    },
  { id: "audit",    label: "AUDIT TRAIL" },
  { id: "events",   label: "EVENT BUS"   },
  { id: "latency",  label: "LATENCY"     },
];

export default function MonitoringPanel() {
  const [activeTab, setActiveTab]     = useState<MonTab>("overview");
  const [stats, setStats]             = useState<MonitoringStats | null>(null);
  const [health, setHealth]           = useState<HealthResult | null>(null);
  const [audit, setAudit]             = useState<AuditEntry[]>([]);
  const [eventStats, setEventStats]   = useState<EventStat[]>([]);
  const [latencyHist, setLatencyHist] = useState<number[]>([]);
  const [reqHist, setReqHist]         = useState<number[]>([]);

  // Mutable map accumulating per-topic counts since panel mounted
  const topicCounts = useRef<Map<string, { count: number; last: string }>>(new Map());
  const prevReqs    = useRef(0);
  const pollRef     = useRef<ReturnType<typeof setInterval> | null>(null);

  // ── Live event listener (Tauri IPC) ───────────────────────────────────────

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<{ topic: string; timestamp?: string }>("ak-event", (e) => {
      const { topic, timestamp } = e.payload;
      const prev = topicCounts.current.get(topic) ?? { count: 0, last: "" };
      topicCounts.current.set(topic, {
        count: prev.count + 1,
        last: timestamp ?? new Date().toISOString(),
      });
      setEventStats(
        Array.from(topicCounts.current.entries()).map(([t, v]) => ({
          topic: t, count: v.count, last_seen: v.last,
        }))
      );
    }).then((fn) => { unlisten = fn; });
    return () => { unlisten?.(); };
  }, []);

  // ── Polling ────────────────────────────────────────────────────────────────

  const fetchStats = useCallback(async () => {
    try {
      const s = await apiCall<MonitoringStats>("/api/v1/monitoring/stats", {});
      // Defensive normalization — backend may omit some fields
      const normalized: MonitoringStats = {
        total_requests: s.total_requests ?? 0,
        total_errors:   s.total_errors   ?? 0,
        error_rate_pct: s.error_rate_pct ?? 0,
        avg_latency_us: s.avg_latency_us ?? 0,
        recent_audit:   s.recent_audit   ?? [],
      };
      setStats(normalized);
      setLatencyHist((p) => [...p.slice(-59), normalized.avg_latency_us]);
      const delta = Math.max(0, normalized.total_requests - prevReqs.current);
      prevReqs.current = normalized.total_requests;
      setReqHist((p) => [...p.slice(-59), delta]);
    } catch { /* backend may still be warming up */ }
  }, []);

  const fetchAudit = useCallback(async () => {
    try {
      const r = await apiCall<{ entries: AuditEntry[] }>("/api/v1/monitoring/audit", { n: 200 });
      setAudit(r.entries ?? []);
    } catch { /* ignore */ }
  }, []);

  const fetchHealth = useCallback(async () => {
    try {
      const h = await getHealth();
      setHealth(h as unknown as HealthResult);
    } catch { setHealth(null); }
  }, []);

  useEffect(() => {
    fetchStats(); fetchAudit(); fetchHealth();
    pollRef.current = setInterval(() => {
      fetchStats();
      if (activeTab === "audit")    fetchAudit();
      if (activeTab === "overview") fetchHealth();
    }, 3000);
    return () => { if (pollRef.current) clearInterval(pollRef.current); };
  }, [activeTab, fetchStats, fetchAudit, fetchHealth]);

  // ── OVERVIEW ───────────────────────────────────────────────────────────────

  function renderOverview() {
    const errorColor = !stats ? "var(--ak-text-dim)"
      : stats.error_rate_pct < 1 ? "var(--ak-green)"
      : stats.error_rate_pct < 5 ? "#f0b90b" : "#ff4141";
    const latColor = !stats ? "var(--ak-text-dim)"
      : stats.avg_latency_us < 100_000 ? "var(--ak-green)"
      : stats.avg_latency_us < 500_000 ? "#f0b90b" : "#ff4141";
    const isHealthy = health?.status === "healthy";

    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>

        {/* Service health banner */}
        <div className="ak-panel">
          <div className="ak-panel-header">SERVICE HEALTH</div>
          <div className="ak-panel-body" style={{ display: "flex", gap: 24, flexWrap: "wrap", alignItems: "center" }}>
            <div style={{ display: "flex", alignItems: "center" }}>
              {healthDot(isHealthy)}
              <span style={{ fontSize: 12, fontWeight: 700, color: isHealthy ? "var(--ak-green)" : "#ff4141" }}>
                AK-TERMINAL — {health?.status?.toUpperCase() ?? "CHECKING…"}
              </span>
            </div>
            <div style={{ display: "flex", alignItems: "center" }}>
              {healthDot(health?.postgres === true)}
              <span style={{ fontSize: 11, color: "var(--ak-text-dim)" }}>
                PostgreSQL {health?.postgres ? "CONNECTED" : "UNAVAILABLE"}
              </span>
            </div>
            <div style={{ display: "flex", alignItems: "center" }}>
              {healthDot(mt5Ok(health?.mt5 ?? false))}
              <span style={{ fontSize: 11, color: "var(--ak-text-dim)" }}>
                MT5 Bridge {mt5Ok(health?.mt5 ?? false) ? "ONLINE" : "OFFLINE"}
              </span>
            </div>
          </div>
        </div>

        {/* KPI strip */}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[
            { label: "Total Requests", value: stats?.total_requests.toLocaleString() ?? "—",         color: "var(--ak-text)"    },
            { label: "Total Errors",   value: stats?.total_errors.toLocaleString() ?? "—",            color: stats && stats.total_errors > 0 ? "#ff4141" : "var(--ak-green)" },
            { label: "Error Rate",     value: stats ? `${stats.error_rate_pct.toFixed(2)}%` : "—",    color: errorColor },
            { label: "Avg Latency",    value: stats ? fmtLatency(stats.avg_latency_us) : "—",         color: latColor },
            { label: "Live Events",    value: eventStats.reduce((s, e) => s + e.count, 0).toLocaleString(), color: "#4a9eff" },
            { label: "Active Topics",  value: `${eventStats.length} / 8`,                             color: eventStats.length > 0 ? "var(--ak-green)" : "var(--ak-text-dim)" },
          ].map(({ label, value, color }) => (
            <div key={label} style={{
              background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
              borderRadius: 4, padding: "8px 14px", minWidth: 120,
            }}>
              <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2, textTransform: "uppercase" }}>{label}</div>
              <div style={{ fontSize: 18, fontWeight: 700, color }}>{value}</div>
            </div>
          ))}
        </div>

        {/* Charts row */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="ak-panel">
            <div className="ak-panel-header">AVG LATENCY TREND (3 s samples)</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <LatencySparkline history={latencyHist} />
            </div>
          </div>
          <div className="ak-panel">
            <div className="ak-panel-header">REQUEST RATE (per 3 s)</div>
            <div className="ak-panel-body" style={{ padding: 4 }}>
              <RequestRateChart history={reqHist} />
            </div>
          </div>
        </div>

        {/* Last 10 requests preview */}
        {audit.length > 0 && (
          <div className="ak-panel">
            <div className="ak-panel-header">LAST 10 REQUESTS</div>
            <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
              <table className="ak-scanner-table">
                <thead>
                  <tr><th>#</th><th>PATH</th><th>STATUS</th><th>LATENCY</th><th>TIME</th></tr>
                </thead>
                <tbody>
                  {audit.slice(0, 10).map((e) => (
                    <tr key={e.request_id}>
                      <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>{e.request_id}</td>
                      <td style={{ fontSize: 10, maxWidth: 240, overflow: "hidden", textOverflow: "ellipsis" }}>{e.path}</td>
                      <td style={{ color: statusColor(e.status), fontWeight: 600 }}>{e.status}</td>
                      <td style={{ fontSize: 10, color: e.duration_us > 500_000 ? "#ff4141" : "var(--ak-text)" }}>
                        {fmtLatency(e.duration_us)}
                      </td>
                      <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{fmtTime(e.timestamp)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}
        {audit.length === 0 && (
          <div className="ak-panel">
            <div className="ak-panel-header">RECENT REQUESTS</div>
            <div className="ak-panel-body" style={{ color: "var(--ak-text-dim)", fontSize: 11 }}>
              Fetching audit trail… (requires /api/v1/monitoring/audit endpoint)
            </div>
          </div>
        )}
      </div>
    );
  }

  // ── AUDIT TRAIL ────────────────────────────────────────────────────────────

  function renderAudit() {
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <button onClick={fetchAudit} style={{
            padding: "4px 14px", background: "var(--ak-dark)",
            border: "1px solid var(--ak-border)", color: "var(--ak-text)",
            borderRadius: 3, cursor: "pointer", fontSize: 11,
          }}>↻ REFRESH</button>
          <span style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>
            {audit.length} entries · auto-refresh 3 s
          </span>
        </div>
        <div className="ak-panel">
          <div className="ak-panel-header">FULL AUDIT TRAIL (last 200)</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr>
                  <th>#</th><th>TIME</th><th>PATH</th>
                  <th>STATUS</th><th>LATENCY</th><th>ERROR</th>
                </tr>
              </thead>
              <tbody>
                {audit.length === 0 ? (
                  <tr><td colSpan={6} style={{ textAlign: "center", color: "var(--ak-text-dim)", fontSize: 10 }}>No audit entries yet</td></tr>
                ) : audit.map((e) => (
                  <tr key={e.request_id}>
                    <td style={{ color: "var(--ak-text-dim)", fontSize: 10 }}>{e.request_id}</td>
                    <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{fmtTime(e.timestamp)}</td>
                    <td style={{
                      fontSize: 10, maxWidth: 260,
                      overflow: "hidden", textOverflow: "ellipsis",
                      color: e.path === "/health" ? "var(--ak-text-dim)" : "var(--ak-text)",
                    }}>{e.path}</td>
                    <td style={{ color: statusColor(e.status), fontWeight: 600 }}>{e.status}</td>
                    <td style={{
                      fontSize: 10,
                      color: e.duration_us > 500_000 ? "#ff4141" : e.duration_us > 100_000 ? "#f0b90b" : "var(--ak-text)",
                    }}>
                      {fmtLatency(e.duration_us)}
                    </td>
                    <td style={{ fontSize: 9, color: "#ff4141", maxWidth: 180, overflow: "hidden", textOverflow: "ellipsis" }}>
                      {e.error ?? ""}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    );
  }

  // ── EVENT BUS ──────────────────────────────────────────────────────────────

  function renderEvents() {
    const total = eventStats.reduce((s, e) => s + e.count, 0);
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[
            { label: "Total Events",  value: total.toLocaleString(), color: "#4a9eff" },
            { label: "Active Topics", value: `${eventStats.length} / 8`, color: eventStats.length > 0 ? "var(--ak-green)" : "var(--ak-text-dim)" },
          ].map(({ label, value, color }) => (
            <div key={label} style={{
              background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
              borderRadius: 4, padding: "8px 14px",
            }}>
              <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2 }}>{label}</div>
              <div style={{ fontSize: 22, fontWeight: 700, color }}>{value}</div>
            </div>
          ))}
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">EVENT COUNTS BY TOPIC (since panel opened)</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            {eventStats.length > 0
              ? <EventBusChart stats={eventStats} />
              : <div style={{ padding: 20, color: "var(--ak-text-dim)", fontSize: 11 }}>
                  Waiting for live events from the bridge…
                </div>
            }
          </div>
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">TOPIC DETAIL</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr><th>TOPIC</th><th>COUNT</th><th>LAST SEEN</th></tr>
              </thead>
              <tbody>
                {eventStats.length === 0 ? (
                  <tr><td colSpan={3} style={{ textAlign: "center", color: "var(--ak-text-dim)", fontSize: 10 }}>No events received yet</td></tr>
                ) : eventStats
                    .sort((a, b) => b.count - a.count)
                    .map((e) => (
                      <tr key={e.topic}>
                        <td style={{ color: "#4a9eff" }}>{e.topic}</td>
                        <td style={{ fontWeight: 600 }}>{e.count.toLocaleString()}</td>
                        <td style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{fmtTime(e.last_seen)}</td>
                      </tr>
                    ))
                }
              </tbody>
            </table>
          </div>
        </div>
      </div>
    );
  }

  // ── LATENCY ────────────────────────────────────────────────────────────────

  function renderLatency() {
    const sorted = [...latencyHist].sort((a, b) => a - b);
    const p50   = sorted[Math.floor(sorted.length * 0.5)]  ?? 0;
    const p95   = sorted[Math.floor(sorted.length * 0.95)] ?? 0;
    const peak  = sorted[sorted.length - 1] ?? 0;

    // Group audit by path for endpoint breakdown
    const byPath: Record<string, { count: number; totalUs: number; maxUs: number; errors: number }> = {};
    for (const e of audit) {
      if (!byPath[e.path]) byPath[e.path] = { count: 0, totalUs: 0, maxUs: 0, errors: 0 };
      byPath[e.path].count++;
      byPath[e.path].totalUs += e.duration_us;
      if (e.duration_us > byPath[e.path].maxUs) byPath[e.path].maxUs = e.duration_us;
      if (e.status >= 400) byPath[e.path].errors++;
    }
    const endpointRows = Object.entries(byPath)
      .sort((a, b) => b[1].totalUs / b[1].count - a[1].totalUs / a[1].count)
      .slice(0, 20);

    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[
            { label: "P50",      value: fmtLatency(p50),  color: p50  < 100_000 ? "var(--ak-green)" : "#f0b90b" },
            { label: "P95",      value: fmtLatency(p95),  color: p95  < 500_000 ? "var(--ak-green)" : "#ff4141" },
            { label: "Peak",     value: fmtLatency(peak), color: peak < 500_000 ? "var(--ak-green)" : "#ff4141" },
            { label: "Samples",  value: String(latencyHist.length), color: "var(--ak-text-dim)" },
          ].map(({ label, value, color }) => (
            <div key={label} style={{
              background: "var(--ak-dark)", border: "1px solid var(--ak-border)",
              borderRadius: 4, padding: "8px 14px", minWidth: 120,
            }}>
              <div style={{ fontSize: 9, color: "var(--ak-text-dim)", marginBottom: 2, textTransform: "uppercase" }}>{label}</div>
              <div style={{ fontSize: 18, fontWeight: 700, color }}>{value}</div>
            </div>
          ))}
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">AVG LATENCY OVER TIME (3-second samples)</div>
          <div className="ak-panel-body" style={{ padding: 4 }}>
            {latencyHist.length > 2 ? (
              <Plot
                data={[{
                  x: latencyHist.map((_, i) => i),
                  y: latencyHist.map((v) => v / 1_000),
                  type: "scatter", mode: "lines+markers",
                  line: { color: "#4a9eff", width: 2 },
                  marker: {
                    size: 4,
                    color: latencyHist.map((v) =>
                      v > 500_000 ? "#ff4141" : v > 100_000 ? "#f0b90b" : "#4a9eff"
                    ),
                  },
                  name: "Avg latency ms", showlegend: false,
                }]}
                layout={{
                  paper_bgcolor: "transparent", plot_bgcolor: "transparent",
                  font: { color: "#888", size: 10, family: "Consolas" },
                  margin: { t: 8, b: 30, l: 55, r: 10 },
                  xaxis: { gridcolor: "#1e1e1e", title: "Sample", titlefont: { size: 10 } },
                  yaxis: { gridcolor: "#1e1e1e", title: "Latency ms", titlefont: { size: 10 } },
                  height: 220, showlegend: false,
                  shapes: [
                    { type: "line", x0: 0, x1: latencyHist.length - 1, y0: 100, y1: 100,
                      line: { color: "#f0b90b", width: 1, dash: "dot" } },
                    { type: "line", x0: 0, x1: latencyHist.length - 1, y0: 500, y1: 500,
                      line: { color: "#ff4141", width: 1, dash: "dot" } },
                  ],
                  annotations: [
                    { x: 0, y: 100, text: "100 ms", showarrow: false, font: { size: 8, color: "#f0b90b" }, xanchor: "left" },
                    { x: 0, y: 500, text: "500 ms", showarrow: false, font: { size: 8, color: "#ff4141" }, xanchor: "left" },
                  ],
                }}
                config={{ displayModeBar: false, responsive: true }}
                style={{ width: "100%" }}
              />
            ) : (
              <div style={{ padding: 20, color: "var(--ak-text-dim)", fontSize: 11 }}>Collecting samples…</div>
            )}
          </div>
        </div>

        <div className="ak-panel">
          <div className="ak-panel-header">ENDPOINT LATENCY BREAKDOWN (from audit trail)</div>
          <div className="ak-panel-body" style={{ padding: 0, overflowX: "auto" }}>
            <table className="ak-scanner-table">
              <thead>
                <tr><th>ENDPOINT</th><th>CALLS</th><th>AVG</th><th>MAX</th><th>ERRORS</th></tr>
              </thead>
              <tbody>
                {endpointRows.length === 0 ? (
                  <tr><td colSpan={5} style={{ textAlign: "center", color: "var(--ak-text-dim)", fontSize: 10 }}>No data yet</td></tr>
                ) : endpointRows.map(([path, s]) => {
                  const avg = s.totalUs / s.count;
                  return (
                    <tr key={path}>
                      <td style={{ fontSize: 10, maxWidth: 260, overflow: "hidden", textOverflow: "ellipsis" }}>{path}</td>
                      <td>{s.count}</td>
                      <td style={{ color: avg > 500_000 ? "#ff4141" : avg > 100_000 ? "#f0b90b" : "var(--ak-text)", fontSize: 10 }}>
                        {fmtLatency(avg)}
                      </td>
                      <td style={{ color: s.maxUs > 500_000 ? "#ff4141" : "var(--ak-text)", fontSize: 10 }}>
                        {fmtLatency(s.maxUs)}
                      </td>
                      <td style={{ color: s.errors > 0 ? "#ff4141" : "var(--ak-text-dim)" }}>
                        {s.errors > 0 ? s.errors : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    );
  }

  // ── Render ─────────────────────────────────────────────────────────────────

  return (
    <div className="ak-panel-grid" style={{ display: "flex", flexDirection: "column" }}>
      <div className="ak-scanner-tabs">
        {TABS.map((t) => (
          <button
            key={t.id}
            className={`ak-scanner-tab${activeTab === t.id ? " active" : ""}`}
            onClick={() => setActiveTab(t.id)}
          >{t.label}</button>
        ))}
        <span style={{ marginLeft: "auto", fontSize: 10, color: "var(--ak-text-dim)", alignSelf: "center", paddingRight: 8 }}>
          auto-refresh 3 s
        </span>
      </div>
      <div className="ak-scanner-body" style={{ overflowY: "auto", padding: 8 }}>
        {activeTab === "overview" && renderOverview()}
        {activeTab === "audit"    && renderAudit()}
        {activeTab === "events"   && renderEvents()}
        {activeTab === "latency"  && renderLatency()}
      </div>
    </div>
  );
}
