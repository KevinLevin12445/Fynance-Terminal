/**
 * AK-TERMINAL — Workspace
 * Lazy-loads panels on demand. Each panel is a separate JS chunk.
 * react-plotly.js is now pre-bundled (vite.config.ts optimizeDeps.include)
 * so the CJS→ESM interop works correctly in dev mode.
 */

import { lazy, Suspense } from "react";
import type { ModuleId } from "../App";
import ErrorBoundary from "./ErrorBoundary";

// ── Lazy panel imports — each becomes a separate chunk in production ──────────

const DashboardPanel  = lazy(() => import("./panels/DashboardPanel"));
const MarketPanel     = lazy(() => import("./panels/MarketPanel"));
const OrderFlowPanel  = lazy(() => import("./panels/OrderFlowPanel"));
const IntelligencePanel = lazy(() => import("./panels/IntelligencePanel"));
const StrategyLabPanel = lazy(() => import("./panels/StrategyLabPanel"));
const OptimizationPanel = lazy(() => import("./panels/OptimizationPanel"));
const RiskPanel       = lazy(() => import("./panels/RiskPanel"));
const PortfolioPanel  = lazy(() => import("./panels/PortfolioPanel"));
const ExecutionPanel  = lazy(() => import("./panels/ExecutionPanel"));
const MatchTraderPanel = lazy(() => import("./panels/MatchTraderPanel"));
const VolatilityPanel = lazy(() => import("./panels/VolatilityPanel"));
const OpenInterestPanel = lazy(() => import("./panels/OpenInterestPanel"));
const JournalPanel    = lazy(() => import("./panels/JournalPanel"));
const AiPanel         = lazy(() => import("./panels/AiPanel"));
const MlLabPanel      = lazy(() => import("./panels/MlLabPanel"));
const ReportingPanel  = lazy(() => import("./panels/ReportingPanel"));
const EconomicCalendarPanel = lazy(() => import("./panels/EconomicCalendarPanel"));
const MonitoringPanel = lazy(() => import("./panels/MonitoringPanel"));

type LazyFC = ReturnType<typeof lazy>;

const PANELS: Record<ModuleId, LazyFC> = {
  dashboard:    DashboardPanel,
  market:       MarketPanel,
  orderflow:    OrderFlowPanel,
  intelligence: IntelligencePanel,
  strategylab:  StrategyLabPanel,
  optimization: OptimizationPanel,
  risk:         RiskPanel,
  portfolio:    PortfolioPanel,
  execution:    ExecutionPanel,
  matchtrader:  MatchTraderPanel,
  volatility:   VolatilityPanel,
  openinterest: OpenInterestPanel,
  journal:      JournalPanel,
  ai:           AiPanel,
  mllab:        MlLabPanel,
  reporting:    ReportingPanel,
  calendar:     EconomicCalendarPanel,
  monitoring:   MonitoringPanel,
};

// ── Loading skeleton shown while chunk loads ──────────────────────────────────

function PanelSkeleton() {
  return (
    <div style={{
      flex: 1,
      display: "flex",
      flexDirection: "column",
      gap: 1,
      padding: 8,
      background: "var(--ak-panel)",
      overflow: "hidden",
    }}>
      {/* Simulate a panel header */}
      <div className="ak-skeleton" style={{ height: 26, width: "100%", marginBottom: 6 }} />
      {/* KPI row */}
      <div style={{ display: "flex", gap: 6, marginBottom: 6 }}>
        {[160, 130, 145, 130, 120].map((w, i) => (
          <div key={i} className="ak-skeleton" style={{ height: 58, width: w, flexShrink: 0 }} />
        ))}
      </div>
      {/* Content rows */}
      {Array.from({ length: 8 }).map((_, i) => (
        <div key={i} className="ak-skeleton" style={{ height: 20, width: `${85 - i * 4}%` }} />
      ))}
    </div>
  );
}

// ── Workspace ──────────────────────────────────────────────────────────────────

interface Props { module: ModuleId; }

export default function Workspace({ module }: Props) {
  const Panel = PANELS[module];
  return (
    <div style={{
      flex: 1,
      overflow: "hidden",
      display: "flex",
      flexDirection: "column",
      minHeight: 0,
      background: "var(--ak-panel)",
    }}>
      <ErrorBoundary name={module}>
        <Suspense fallback={<PanelSkeleton />}>
          <Panel />
        </Suspense>
      </ErrorBoundary>
    </div>
  );
}
