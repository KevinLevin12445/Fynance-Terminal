/**
 * AK-TERMINAL — Shared UX Components
 *
 * - SkeletonRow: animated loading placeholder for MetricRow areas
 * - SkeletonTable: animated table rows placeholder
 * - EmptyState: zero-data panel placeholder with context message
 * - PanelError: error display with retry button
 * - Breadcrumb: navigation context indicator
 */

import type { ReactNode } from "react";

// ── Skeleton Row ──────────────────────────────────────────────────────────────

export function SkeletonRow({ width = "60%" }: { width?: string }) {
  return (
    <div style={{
      display: "flex", justifyContent: "space-between",
      alignItems: "center", padding: "4px 0",
    }}>
      <div className="ak-skeleton" style={{ width: "35%", height: 10, borderRadius: 3 }} />
      <div className="ak-skeleton" style={{ width, height: 10, borderRadius: 3 }} />
    </div>
  );
}

export function SkeletonRows({ count = 5 }: { count?: number }) {
  return (
    <>
      {Array.from({ length: count }, (_, i) => (
        <SkeletonRow key={i} width={`${40 + (i % 3) * 15}%`} />
      ))}
    </>
  );
}

// ── Skeleton Table ────────────────────────────────────────────────────────────

export function SkeletonTable({ rows = 8, cols = 5 }: { rows?: number; cols?: number }) {
  return (
    <table style={{ width: "100%", borderCollapse: "collapse" }}>
      <thead>
        <tr>
          {Array.from({ length: cols }, (_, i) => (
            <th key={i} style={{ padding: "6px 8px", background: "var(--ak-dark)", borderBottom: "1px solid var(--ak-border)" }}>
              <div className="ak-skeleton" style={{ height: 9, width: "70%", borderRadius: 2 }} />
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {Array.from({ length: rows }, (_, r) => (
          <tr key={r} style={{ borderBottom: "1px solid rgba(42,42,42,0.5)" }}>
            {Array.from({ length: cols }, (_, c) => (
              <td key={c} style={{ padding: "5px 8px" }}>
                <div className="ak-skeleton" style={{
                  height: 9,
                  width: `${c === 0 ? 55 : 35 + (c * 7) % 30}%`,
                  borderRadius: 2,
                }} />
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

// ── Empty State ───────────────────────────────────────────────────────────────

interface EmptyStateProps {
  icon?: string;
  title: string;
  description: string;
  action?: { label: string; onClick: () => void };
}

export function EmptyState({ icon = "◈", title, description, action }: EmptyStateProps) {
  return (
    <div style={{
      display: "flex", flexDirection: "column", alignItems: "center",
      justifyContent: "center", flex: 1, padding: "32px 24px",
      color: "var(--ak-text-dim)", textAlign: "center",
    }}>
      <div style={{ fontSize: 28, marginBottom: 12, opacity: 0.3 }}>{icon}</div>
      <div style={{ fontSize: 13, fontWeight: 700, color: "var(--ak-text)", marginBottom: 6 }}>
        {title}
      </div>
      <div style={{ fontSize: 11, lineHeight: 1.6, maxWidth: 280, opacity: 0.7 }}>
        {description}
      </div>
      {action && (
        <button
          onClick={action.onClick}
          style={{
            marginTop: 16, padding: "6px 18px", fontSize: 11, fontWeight: 700,
            background: "var(--ak-bg-2)", border: "1px solid var(--ak-border)",
            color: "var(--ak-text-dim)", borderRadius: 3, cursor: "pointer",
          }}
        >
          {action.label}
        </button>
      )}
    </div>
  );
}

// ── Panel Error ───────────────────────────────────────────────────────────────

export function PanelError({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div style={{
      margin: 12, padding: "10px 14px",
      background: "rgba(255,65,65,0.07)", border: "1px solid rgba(255,65,65,0.2)",
      borderRadius: 4, display: "flex", alignItems: "center", gap: 12,
    }}>
      <span style={{ fontSize: 14, flexShrink: 0 }}>✗</span>
      <span style={{ fontSize: 11, color: "#ff8888", flex: 1 }}>{message}</span>
      {onRetry && (
        <button
          onClick={onRetry}
          style={{
            fontSize: 10, padding: "3px 10px", background: "var(--ak-bg-2)",
            border: "1px solid rgba(255,65,65,0.3)", color: "#ff8888",
            borderRadius: 3, cursor: "pointer", flexShrink: 0,
          }}
        >RETRY</button>
      )}
    </div>
  );
}

// ── Breadcrumb ────────────────────────────────────────────────────────────────

interface BreadcrumbItem { label: string; onClick?: () => void }

export function Breadcrumb({ items }: { items: BreadcrumbItem[] }) {
  return (
    <div style={{
      display: "flex", alignItems: "center", gap: 0,
      fontSize: 10, color: "var(--ak-text-dim)", flexShrink: 0,
    }}>
      {items.map((item, i) => (
        <span key={i} style={{ display: "flex", alignItems: "center" }}>
          {i > 0 && <span style={{ margin: "0 5px", opacity: 0.4 }}>›</span>}
          {item.onClick ? (
            <button
              onClick={item.onClick}
              style={{
                background: "none", border: "none", cursor: "pointer",
                color: "var(--ak-text-dim)", fontSize: 10, padding: 0,
                fontFamily: "var(--ak-font)",
              }}
              onMouseEnter={(e) => (e.currentTarget.style.color = "var(--ak-green)")}
              onMouseLeave={(e) => (e.currentTarget.style.color = "var(--ak-text-dim)")}
            >
              {item.label}
            </button>
          ) : (
            <span style={{ color: i === items.length - 1 ? "var(--ak-text)" : "var(--ak-text-dim)" }}>
              {item.label}
            </span>
          )}
        </span>
      ))}
    </div>
  );
}

// ── Loading Overlay ───────────────────────────────────────────────────────────

export function LoadingBar({ label = "Loading…" }: { label?: string }) {
  return (
    <div style={{ padding: "16px 12px", display: "flex", flexDirection: "column", gap: 6 }}>
      <div style={{ fontSize: 10, color: "var(--ak-text-dim)" }}>{label}</div>
      <div style={{ height: 2, background: "var(--ak-bg-2)", borderRadius: 2, overflow: "hidden" }}>
        <div className="ak-loading-bar" style={{ height: "100%", borderRadius: 2 }} />
      </div>
    </div>
  );
}

// ── Tooltip wrapper ───────────────────────────────────────────────────────────

export function Tooltip({ children, tip }: { children: ReactNode; tip: string }) {
  return (
    <span className="ak-tooltip-wrap">
      {children}
      <span className="ak-tooltip">{tip}</span>
    </span>
  );
}
