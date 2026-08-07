/**
 * AK-TERMINAL — CommandBar
 * Bloomberg GO> style keyboard navigation.
 * Type a module code and press Enter to navigate.
 */

import { useState } from "react";
import type { ModuleId } from "../App";

// Module codes → ModuleId mapping (full 18-module toolset)
const COMMANDS: Record<string, ModuleId> = {
  DESK:  "dashboard",
  MKT:   "market",
  FLOW:  "orderflow",
  CORR:  "intelligence",
  SLAB:  "strategylab",
  STRAT: "strategylab",
  OPT:   "optimization",
  OI:    "openinterest",
  RISK:  "risk",
  PORT:  "portfolio",
  EXEC:  "execution",
  MTR:   "matchtrader",
  VOL:   "volatility",
  JRN:   "journal",
  AI:    "ai",
  ML:    "mllab",
  RPT:   "reporting",
  CAL:   "calendar",
  MON:   "monitoring",
};

// Quick-nav shortcuts shown in the bar
const SHORTCUTS: { code: string; id: ModuleId }[] = [
  { code: "DESK", id: "dashboard"    },
  { code: "MKT",  id: "market"       },
  { code: "FLOW", id: "orderflow"    },
  { code: "CORR", id: "intelligence" },
  { code: "SLAB", id: "strategylab"  },
  { code: "OPT",  id: "optimization" },
  { code: "RISK", id: "risk"         },
  { code: "PORT", id: "portfolio"    },
  { code: "EXEC", id: "execution"    },
  { code: "MTR",  id: "matchtrader"  },
  { code: "VOL",  id: "volatility"   },
  { code: "JRN",  id: "journal"      },
  { code: "AI",   id: "ai"           },
  { code: "ML",   id: "mllab"        },
  { code: "RPT",  id: "reporting"    },
  { code: "CAL",  id: "calendar"     },
  { code: "MON",  id: "monitoring"   },
];

interface Props {
  onNavigate: (module: ModuleId) => void;
  active?: ModuleId;
}

export default function CommandBar({ onNavigate, active }: Props) {
  const [input, setInput] = useState("");

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const cmd = input.trim().toUpperCase();
    if (COMMANDS[cmd]) {
      onNavigate(COMMANDS[cmd]);
    }
    setInput("");
  };

  return (
    <form className="ak-command-bar" onSubmit={handleSubmit}>
      <span className="ak-command-label">GO&gt;</span>
      <input
        className="ak-command-input"
        value={input}
        onChange={(e) => setInput(e.target.value.toUpperCase())}
        placeholder="Type command code + Enter..."
        autoFocus
        spellCheck={false}
        autoComplete="off"
      />
      <nav className="ak-nav-shortcuts">
        {SHORTCUTS.map(({ code, id }) => (
          <button
            key={code}
            type="button"
            className={`ak-nav-shortcut${active === id ? " active" : ""}`}
            onClick={() => onNavigate(id)}
            title={id}
          >
            {code}
          </button>
        ))}
      </nav>
    </form>
  );
}
