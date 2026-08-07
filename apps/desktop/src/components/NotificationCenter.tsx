import { useMarketStore } from "../stores/marketStore";

export default function NotificationCenter() {
  const notifications = useMarketStore((s) => s.notifications);
  const markAllRead = useMarketStore((s) => s.markAllRead);
  const unread = notifications.filter((n) => !n.read).length;

  return (
    <div className="ak-notification-center">
      <div className="ak-panel-header">
        NOTIFICATIONS {unread > 0 && `(${unread})`}
        {unread > 0 && (
          <button className="ak-btn-sm" onClick={markAllRead} style={{ marginLeft: "auto" }}>
            Mark all read
          </button>
        )}
      </div>
      <div className="ak-panel-body ak-notification-list">
        {notifications.length === 0 ? (
          <span style={{ color: "var(--ak-text-dim)" }}>No alerts</span>
        ) : (
          notifications.slice(0, 20).map((n) => (
            <div
              key={n.id}
              className={`ak-notification-item ${n.read ? "" : "unread"}`}
            >
              <span className="ak-notification-topic">{n.topic}</span>
              <span>{n.message}</span>
              <span className="ak-notification-time">
                {new Date(n.timestamp).toLocaleTimeString()}
              </span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
