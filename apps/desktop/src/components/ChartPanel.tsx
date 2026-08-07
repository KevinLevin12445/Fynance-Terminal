import { useEffect, useRef } from "react";
import { createChart, ColorType, type UTCTimestamp } from "lightweight-charts";
import { apiCall } from "../api/client";

interface Props {
  title: string;
  symbol: string;
  timeframe?: string;
  mode?: "price" | "equity" | "drawdown";
  data?: { time: number; value: number }[];
}

interface Bar {
  timestamp: string;
  open: number;
  high: number;
  low: number;
  close: number;
}

export default function ChartPanel({
  title,
  symbol,
  timeframe = "H1",
  mode = "price",
  data,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!containerRef.current) return;

    const chart = createChart(containerRef.current, {
      layout: {
        background: { type: ColorType.Solid, color: "#141414" },
        textColor: "#00ff41",
      },
      grid: {
        vertLines: { color: "#2a2a2a" },
        horzLines: { color: "#2a2a2a" },
      },
      width:  containerRef.current.clientWidth  || 400,
      height: Math.max(containerRef.current.clientHeight, 220),
    });

    const series = chart.addCandlestickSeries({
      upColor: "#00ff41",
      downColor: "#ff4141",
      borderVisible: false,
      wickUpColor: "#00ff41",
      wickDownColor: "#ff4141",
    });
    const lineSeries = chart.addLineSeries({ color: "#00ff41", lineWidth: 1 });

    const loadData = async () => {
      if (data && data.length > 0) {
        lineSeries.setData(
          data.map((d) => ({
            time: d.time as UTCTimestamp,
            value: d.value,
          }))
        );
        return;
      }

      if (mode === "price" && symbol) {
        try {
          const resp = await apiCall<{ bars: Bar[] }>("/api/v1/market/bars", {
            symbol,
            timeframe,
            count: 300,
          });
          const bars = resp.bars.map((b) => ({
            time: (new Date(b.timestamp).getTime() / 1000) as UTCTimestamp,
            open: Number(b.open),
            high: Number(b.high),
            low: Number(b.low),
            close: Number(b.close),
          }));
          if (bars.length > 0) {
            series.setData(bars);
          }
        } catch {
          /* MT5 offline */
        }
      }
    };

    loadData();
    const interval = setInterval(loadData, 30000);

    const observer = new ResizeObserver(() => {
      if (containerRef.current) {
        chart.applyOptions({ width: containerRef.current.clientWidth });
      }
    });
    observer.observe(containerRef.current);

    return () => {
      clearInterval(interval);
      observer.disconnect();
      chart.remove();
    };
  }, [symbol, timeframe, mode, data]);

  return (
    <div className="ak-panel">
      <div className="ak-panel-header">
        {title} {mode === "price" && `— ${symbol}`}
      </div>
      <div className="ak-panel-body ak-chart-container" ref={containerRef} />
    </div>
  );
}
