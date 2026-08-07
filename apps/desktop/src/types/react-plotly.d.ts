declare module "react-plotly.js" {
  import type { FC, CSSProperties } from "react";

  interface PlotParams {
    data: object[];
    layout?: object;
    config?: object;
    style?: CSSProperties;
    useResizeHandler?: boolean;
  }

  const Plot: FC<PlotParams>;
  export default Plot;
}
