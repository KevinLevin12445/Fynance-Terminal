import { useSymbolStore } from "../stores/symbolStore";

export default function SymbolSelector() {
  const symbols = useSymbolStore((s) => s.symbols);
  const selected = useSymbolStore((s) => s.selectedSymbol);
  const setSelected = useSymbolStore((s) => s.setSelectedSymbol);
  const syncBroker = useSymbolStore((s) => s.syncBroker);

  return (
    <div className="ak-symbol-selector">
      <select
        className="ak-command-input"
        value={selected ?? ""}
        onChange={(e) => setSelected(e.target.value)}
      >
        {symbols.length === 0 ? (
          <option value="">Loading broker symbols...</option>
        ) : (
          symbols.map((s) => (
            <option key={s.symbol} value={s.symbol}>
              {s.symbol} — {s.asset_class}
            </option>
          ))
        )}
      </select>
      <button className="ak-btn-sm" onClick={() => syncBroker()}>
        SYNC
      </button>
    </div>
  );
}
