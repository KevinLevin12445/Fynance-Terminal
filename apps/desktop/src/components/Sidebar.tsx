/**
 * AK-TERMINAL — Sidebar Navigation
 * Institutional Bloomberg-style left panel navigator.
 * Full 18-module toolset, grouped.
 */

import type { ModuleId } from "../App";

interface NavItem  { id: ModuleId; label: string; code: string; }
interface NavGroup { title: string; items: NavItem[]; }

const NAV: NavGroup[] = [
  {
    title: "OVERVIEW",
    items: [
      { id: "dashboard",   label: "Dashboard",       code: "DESK" },
    ],
  },
  {
    title: "MARKETS",
    items: [
      { id: "market",       label: "Market Data",     code: "MKT"  },
      { id: "orderflow",    label: "Order Flow",      code: "FLOW" },
      { id: "intelligence", label: "Correlations",    code: "CORR" },
      { id: "volatility",   label: "Volatility Lab",  code: "VOL"  },
      { id: "openinterest", label: "Open Interest",   code: "OI"   },
    ],
  },
  {
    title: "TRADING",
    items: [
      { id: "execution",   label: "Execution",       code: "EXEC" },
      { id: "matchtrader", label: "MatchTrader",     code: "MTR"  },
      { id: "risk",        label: "Risk Engine",     code: "RISK" },
      { id: "portfolio",   label: "Portfolio",       code: "PORT" },
      { id: "journal",     label: "Trade Journal",   code: "JRN"  },
    ],
  },
  {
    title: "RESEARCH",
    items: [
      { id: "strategylab",  label: "Strategy Lab",    code: "SLAB" },
      { id: "optimization", label: "Optimization",    code: "OPT"  },
    ],
  },
  {
    title: "TOOLS",
    items: [
      { id: "ai",    label: "Market Tools",   code: "AI" },
      { id: "mllab", label: "Quant Lab",      code: "ML" },
    ],
  },
  {
    title: "OPERATIONS",
    items: [
      { id: "reporting",   label: "Reporting",         code: "RPT"  },
      { id: "calendar",    label: "Economic Calendar", code: "CAL"  },
      { id: "monitoring",  label: "Monitoring",        code: "MON"  },
    ],
  },
];

interface Props {
  active: ModuleId;
  onSelect: (id: ModuleId) => void;
}

export default function Sidebar({ active, onSelect }: Props) {
  return (
    <nav className="ak-sidebar">
      {NAV.map((group) => (
        <div key={group.title} className="ak-nav-group">
          <div className="ak-nav-group-title">{group.title}</div>
          {group.items.map((item) => (
            <button
              key={item.id}
              className={`ak-nav-item${active === item.id ? " active" : ""}`}
              onClick={() => onSelect(item.id)}
              title={item.label}
            >
              <span className="ak-nav-code">{item.code}</span>
              <span className="ak-nav-label">{item.label}</span>
            </button>
          ))}
        </div>
      ))}
    </nav>
  );
}
