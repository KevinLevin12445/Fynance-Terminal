import Plot from "react-plotly.js";

interface Props {
  xLabels: string[];
  yLabels: string[];
  zValues: number[][];
  title?: string;
}

export default function HeatmapChart({ xLabels, yLabels, zValues, title }: Props) {
  return (
    <Plot
      data={[
        {
          type: "heatmap",
          x: xLabels,
          y: yLabels,
          z: zValues,
          colorscale: [
            [0, "#ff3333"],
            [0.5, "#1a1a1a"],
            [1, "#00ff41"],
          ],
          showscale: true,
        },
      ]}
      layout={{
        title: title ? { text: title, font: { color: "#00ff41", size: 12 } } : undefined,
        paper_bgcolor: "#0a0a0a",
        plot_bgcolor: "#141414",
        font: { color: "#e0e0e0", family: "Consolas, monospace", size: 10 },
        margin: { l: 60, r: 20, t: 30, b: 60 },
        xaxis: { tickfont: { color: "#888" } },
        yaxis: { tickfont: { color: "#888" } },
      }}
      config={{ displayModeBar: false, responsive: true }}
      style={{ width: "100%", height: "100%" }}
      useResizeHandler
    />
  );
}
