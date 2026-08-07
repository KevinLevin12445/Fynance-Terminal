import { useEffect, useState } from "react";
import { getHealth } from "./api/client";
import CommandBar from "./components/CommandBar";
import Header from "./components/Header";
import NotificationCenter from "./components/NotificationCenter";
import Sidebar from "./components/Sidebar";
import StatusBar from "./components/StatusBar";
import TickerTape from "./components/TickerTape";
import Workspace from "./components/Workspace";
import { useAkEvents } from "./hooks/useAkEvents";

/**
 * AK-TERMINAL — Core Module Registry
 * Full institutional toolset — 18 modules.
 */
export type ModuleId =
  | "dashboard"
  | "market"
  | "orderflow"
  | "intelligence"
  | "openinterest"
  | "strategylab"
  | "optimization"
  | "risk"
  | "portfolio"
  | "execution"
  | "matchtrader"
  | "volatility"
  | "journal"
  | "ai"
  | "mllab"
  | "reporting"
  | "calendar"
  | "monitoring";

export default function App() {
  const [activeModule, setActiveModule] = useState<ModuleId>("dashboard");
  const [health, setHealth] = useState("connecting");
  const [showNotifications, setShowNotifications] = useState(false);

  useAkEvents();

  useEffect(() => {
    getHealth()
      .then((h) => setHealth(h.status))
      .catch(() => setHealth("error"));
  }, []);

  return (
    <div className="ak-terminal">
      <Header onToggleNotifications={() => setShowNotifications((v) => !v)} />
      <CommandBar onNavigate={setActiveModule} active={activeModule} />
      <div className="ak-workspace">
        <Sidebar active={activeModule} onSelect={setActiveModule} />
        <div className="ak-main">
          {showNotifications && <NotificationCenter />}
          <Workspace module={activeModule} />
          <TickerTape />
        </div>
      </div>
      <StatusBar health={health} module={activeModule} />
    </div>
  );
}
