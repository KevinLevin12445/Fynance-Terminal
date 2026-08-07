/**
 * AK-TERMINAL — Header Component
 * Bloomberg-style institutional top bar.
 * Logo · Subtitle · Alerts · UTC Clock
 */

import { memo, useEffect, useState } from "react";
import { useMarketStore } from "../stores/marketStore";

/** Isolated clock — re-renders every 1 s without cascading to Header. */
const UtcClock = memo(function UtcClock() {
  const [time, setTime] = useState(new Date());

  useEffect(() => {
    const id = setInterval(() => setTime(new Date()), 1000);
    return () => clearInterval(id);
  }, []);

  const datePart = time.toLocaleDateString("en-US", {
    weekday: "short", day: "2-digit", month: "short", year: "numeric",
  }).toUpperCase().replace(/,/g, "");

  const timePart = time.toLocaleTimeString("en-US", {
    hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit",
  });

  return (
    <div className="ak-clock">
      {datePart}&nbsp;&nbsp;{timePart} UTC
    </div>
  );
});

interface Props {
  onToggleNotifications: () => void;
}

export default function Header({ onToggleNotifications }: Props) {
  const unread = useMarketStore((s) => s.notifications.filter((n) => !n.read).length);

  return (
    <header className="ak-header">
      {/* Logo block */}
      <div className="ak-header-logo">
        <span className="ak-logo-mark">AK-TERMINAL</span>
        <span className="ak-logo-version">v2.1</span>
      </div>

      {/* Subtitle */}
      <div className="ak-header-subtitle">
        INSTITUTIONAL CFD WORKSTATION — MT5
      </div>

      <div className="ak-header-spacer" />

      {/* Actions */}
      <div className="ak-header-actions">
        <button
          className={`ak-alerts-btn${unread > 0 ? " has-alerts" : ""}`}
          onClick={onToggleNotifications}
        >
          {unread > 0 && <span className="ak-alerts-badge">{unread}</span>}
          ALERTS{unread > 0 ? ` (${unread})` : ""}
        </button>

        <UtcClock />
      </div>
    </header>
  );
}
