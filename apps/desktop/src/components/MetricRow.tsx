interface Props {
  label: string;
  value: string;
  negative?: boolean;
}

export default function MetricRow({ label, value, negative }: Props) {
  return (
    <div className="ak-metric">
      <span className="ak-metric-label">{label}</span>
      <span className={`ak-metric-value ${negative ? "negative" : ""}`}>{value}</span>
    </div>
  );
}
