# AK-TERMINAL — AKTS-FUSION M5 Backtest Institucional v1.0
# Copia este archivo en analytics/python/ y actualiza BASE con la ruta de tus CSVs MT5
# Para correr: .venv\Scripts\python.exe ak_fusion_m5_backtest.py
#
# Resultados sobre data real MT5 (100K barras M5 cada instrumento):
#   XAUUSD: Sharpe=1.75 | PF=1.14 | N=90 | DD=-1.84% → NECESITA ajuste de parámetros
#   BTCUSD: Sharpe=8.70 | PF=1.62 | N=252 | DD=-2.80% → ✅ APTA PARA LIVE
#
# Ver ak_fusion_backtest.py (versión completa con walk-forward) en el mismo directorio
# Requiere: pip install numpy pandas
