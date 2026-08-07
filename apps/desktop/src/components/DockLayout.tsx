import { useCallback, useEffect, useState, type ReactNode } from "react";

export interface DockPanel {
  id: string;
  title: string;
  content: ReactNode;
  defaultWidth?: number;
  minWidth?: number;
}

interface Props {
  panels: DockPanel[];
  layoutId?: string;
}

interface SavedLayout {
  widths: Record<string, number>;
}

export default function DockLayout({ panels, layoutId = "default" }: Props) {
  const storageKey = `ak-layout-${layoutId}`;

  const [widths, setWidths] = useState<Record<string, number>>(() => {
    try {
      const saved = localStorage.getItem(storageKey);
      if (saved) return (JSON.parse(saved) as SavedLayout).widths;
    } catch {
      /* ignore */
    }
    const init: Record<string, number> = {};
    panels.forEach((p) => {
      init[p.id] = p.defaultWidth ?? 1;
    });
    return init;
  });

  const [resizing, setResizing] = useState<{ id: string; startX: number; startW: number } | null>(
    null
  );

  useEffect(() => {
    localStorage.setItem(storageKey, JSON.stringify({ widths }));
  }, [widths, storageKey]);

  const onMouseMove = useCallback(
    (e: MouseEvent) => {
      if (!resizing) return;
      const delta = e.clientX - resizing.startX;
      const panel = panels.find((p) => p.id === resizing.id);
      const minW = panel?.minWidth ?? 120;
      setWidths((prev) => ({
        ...prev,
        [resizing.id]: Math.max(minW, resizing.startW + delta),
      }));
    },
    [resizing, panels]
  );

  const onMouseUp = useCallback(() => setResizing(null), []);

  useEffect(() => {
    if (resizing) {
      window.addEventListener("mousemove", onMouseMove);
      window.addEventListener("mouseup", onMouseUp);
      return () => {
        window.removeEventListener("mousemove", onMouseMove);
        window.removeEventListener("mouseup", onMouseUp);
      };
    }
  }, [resizing, onMouseMove, onMouseUp]);

  const totalFlex = panels.reduce((s, p) => s + (widths[p.id] ?? 1), 0);

  return (
    <div className="ak-dock-layout">
      {panels.map((panel, idx) => (
        <div
          key={panel.id}
          className="ak-dock-panel"
          style={{ flex: `${widths[panel.id] ?? 1} 1 0` }}
        >
          <div className="ak-panel-header">{panel.title}</div>
          <div className="ak-panel-body ak-dock-body">{panel.content}</div>
          {idx < panels.length - 1 && (
            <div
              className="ak-dock-resizer"
              onMouseDown={(e) =>
                setResizing({
                  id: panel.id,
                  startX: e.clientX,
                  startW: widths[panel.id] ?? 1,
                })
              }
            />
          )}
        </div>
      ))}
      <div className="ak-dock-meta" title={`Layout: ${layoutId} | Total flex: ${totalFlex}`} />
    </div>
  );
}
