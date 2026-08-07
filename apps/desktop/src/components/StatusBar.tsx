/**
 * AK-TERMINAL — StatusBar
 * Institutional information strip: module, engine, MT5, PG, version.
 */

import type { ModuleId } from "../App";
import { useMarketStore } from "../stores/marketStore";

// Human-readable module labels for the status bar
const MODULE_LABELS: Record<ModuleId, string> = {
  dashboard:    "DESK — Dashboard",
  market:       "MKT — Market Data",
  orderflow:    "FLOW — Order Flow",
  intelligence: "CORR — Correlations",
  strategylab:  "SLAB — Strategy Lab",
  optimization: "OPT — Optimization",
  risk:         "RISK — Risk Engine",
  portfolio:    "PORT — Portfolio",
  execution:    "EXEC — Execution",
  matchtrader:  "MTR — MatchTrader",
  volatility:   "VOL — Volatility Lab",
  openinterest: "OI — Open Interest",
  journal:      "JRN — Trade Journal",
  ai:           "AI — Market Tools",
  mllab:        "ML — Quant Lab",
  reporting:    "RPT — Reporting",
  calendar:     "CAL — Economic Calendar",
  monitoring:   "MON — Monitoring",
};

interface Props {
  health: string;
  module: ModuleId;
}

export default function StatusBar({ health, module }: Props) {
  const mt5Connected = useMarketStore((s) => s.mt5Connected);
  const pgConnected  = useMarketStore((s) => s.pgConnected);
  const unread       = useMarketStore((s) => s.notifications.filter((n) => !n.read).length);

  const healthClass = health === "healthy"
    ? "ak-status-ok"
    : health === "connecting" ? "ak-status-warn" : "ak-status-error";

  return (
    <footer className="ak-status-bar">
      {/* Active module */}
      <div className="ak-status-segment">
        <span className="ak-status-label">MODULE</span>
        <span className="ak-status-value ak-status-ok">{MODULE_LABELS[module]}</span>
      </div>

      {/* Engine health */}
      <div className="ak-status-segment">
        <span className="ak-status-label">ENGINE</span>
        <span className={`ak-status-value ${healthClass}`}>{health.toUpperCase()}</span>
      </div>

      {/* MT5 bridge */}
      <div className="ak-status-segment">
        <span className="ak-status-label">MT5</span>
        <span className={`ak-status-value ${mt5Connected ? "ak-status-ok" : "ak-status-warn"}`}>
          {mt5Connected ? "CONNECTED" : "OFFLINE"}
        </span>
      </div>

      {/* PostgreSQL */}
      <div className="ak-status-segment">
        <span className="ak-status-label">DB</span>
        <span className={`ak-status-value ${pgConnected ? "ak-status-ok" : "ak-status-warn"}`}>
          {pgConnected ? "READY" : "OFFLINE"}
        </span>
      </div>

      {/* Sync State */}
      <div className="ak-status-segment">
        <span className="ak-status-label">SYNC</span>
        <span className={`ak-status-value ${pgConnected ? "ak-status-ok" : "ak-status-warn"}`}>
          {pgConnected ? "ONLINE" : "LOCAL CACHE"}
        </span>
      </div>

      {/* Unread alerts (conditional) */}
      {unread > 0 && (
        <div className="ak-status-segment">
          <span className="ak-status-label">ALERTS</span>
          <span className="ak-status-value ak-status-warn">{unread}</span>
        </div>
      )}

      {/* Version (right-anchored) */}
      <div className="ak-status-segment" style={{ marginLeft: "auto" }}>
        <span style={{ color: "var(--ak-text-dim)", fontSize: 9 }}>AK-TERMINAL v2.1</span>
      </div>
    </footer>
  );
}
