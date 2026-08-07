# PLAN DE OPTIMIZACIÓN Y HOJA DE RUTA TÉCNICA
## AK-TERMINAL (Fynance Terminal) — Institutional Trading Station

**Versión:** 1.0.0  
**Rol:** Staff Software Engineer, Quant Developer & Software Architect  
**Ubicación del Proyecto:** `C:\Users\Usuario\Desktop\Fynance-Terminal-main`  
**Estado:** PLAN PREPARADO — A la espera de aprobación explícita del usuario para iniciar la fase de ejecución.

---

## 1. RESUMEN EJECUTIVO Y OBJETIVOS DE LA OPTIMIZACIÓN

El objetivo es transformar **AK-TERMINAL** en una terminal financiera de nivel institucional (al nivel de Bloomberg, Quantower y Sierra Chart), caracterizada por:
1. **Estabilidad Absoluta**: Cero congelamientos de interfaz (UI freezes) durante cálculos cuantitativos pesados o alta volatilidad.
2. **Tiempo Real Puro**: Eliminación del polling HTTP innecesario en favor de streaming asíncrono batcheado y WebSockets.
3. **Integridad de Datos**: Reemplazo de fallbacks y datos sintéticos por datos reales persistidos y proxies resilientes.
4. **Resiliencia Offline/Local**: Persistencia local (IndexedDB / SQLite) para operar sin interrupciones incluso si PostgreSQL o el servidor de base de datos se desconectan.

---

## 2. AUDITORÍA DETALLADA DE PROBLEMAS DETECTADOS

### A. Rendimiento y Concurrencia (Prioridad ALTA)

| ID | Problema Encontrado | Componente / Archivos Afectados | Impacto | Solución Propuesta |
|---|---|---|---|---|
| **PERF-01** | Compilación y ejecución de código JS custom (`compileCustomStrategy` vía `new Function()`) en el hilo principal de React. | `apps/desktop/src/components/panels/StrategyLabPanel.tsx` | Congela la interfaz de usuario durante el cálculo de estrategias de usuario o iteraciones de Monte Carlo. | Migrar el motor de señal y ejecuciones JS a un Web Worker dedicado (`StrategyLabWorker.ts`). |
| **PERF-02** | Re-creación y re-renderizado de canvas Plotly 3D (`VolSurface3D`) sin virtualización WebGL ni limpieza de objetos. | `apps/desktop/src/components/charts/VolSurface3D.tsx`, `apps/desktop/src/components/panels/VolatilityPanel.tsx` | Fugas de memoria (Garbage Collection pressure) y degradación de FPS tras cambiar de módulo repetidamente. | Implementar reutilización de contexto WebGL y desuscripción estricta al desmontar el componente. |
| **PERF-03** | Cancelación asíncrona incompleta (`AbortController`) en promesas de paneles con polling manual. | `apps/desktop/src/components/panels/YieldPanel.tsx`, `RiskPanel.tsx`, `MatchTraderPanel.tsx` | Respuestas de peticiones desactualizadas pueden sobreescribir el estado del panel actual si el usuario cambia rápidamente de símbolo. | Integrar `AbortController` en todas las llamadas asíncronas y canalizarlas a través del hook `useAutoRefresh`. |

---

### B. Tiempo Real y Streaming (Prioridad ALTA)

| ID | Problema Encontrado | Componente / Archivos Afectados | Impacto | Solución Propuesta |
|---|---|---|---|---|
| **RT-01** | Polling HTTP repetitivo para cotizaciones y cuenta en MatchTrader (cada 2s y 10s). | `apps/desktop/src/services/matchTrader.ts`, `apps/desktop/src/components/panels/MatchTraderPanel.tsx` | Latencia innecesaria, consumo constante de CPU/Red y falta de ticks fluidos paso a paso. | Reemplazar polling REST por una conexión WebSocket persistente con auto-reconexión. |
| **RT-02** | Suscripción redundante de ticks en el frontend (`ak-ticks` batcheado vs `ak-event` unbatcheado). | `apps/desktop/src/hooks/useAkEvents.ts` | Posible doble renderizado por tick de mercado cuando ambos canales están activos. | Consolidar la recepción de ticks exclusivamente en el canal batcheado de 100ms `ak-ticks`. |
| **RT-03** | Falta de persistencia en tiempo real para ticks de mercado en PostgreSQL (`market.ticks`). | `crates/ak-market-data/src/engine.rs`, `crates/ak-db/src/repositories` | El historial de ticks se pierde al reiniciar la terminal; dificulta la reconstrucción de Footprint y Order Flow real. | Habilitar la inserción asíncrona no bloqueante de ticks en la tabla `market.ticks` de PostgreSQL. |

---

### C. Calidad de Datos y Reemplazo de Mocks/Sintéticos (Prioridad MEDIA)

| ID | Problema Encontrado | Componente / Archivos Afectados | Impacto | Solución Propuesta |
|---|---|---|---|---|
| **DATA-01** | Solicitud directa desde el Frontend a la web del US Treasury para Yield Curve con fallback estático (`FALLBACK_CURVE`). | `apps/desktop/src/components/panels/YieldPanel.tsx`, `crates/ak-core/src/gateway.rs` | Propenso a errores CORS o bloqueo de red; la terminal muestra curva obsoleta de junio 2026 si la web falla. | Crear un servicio proxy en Rust (`/api/v1/yield/treasury-live`) que descargue y almacene en caché la curva oficial. |
| **DATA-02** | Reconstrucción sintética de Order Flow (`deriveFromBars`) cuando los ticks acumulados son < 30s. | `apps/desktop/src/components/panels/OrderFlowPanel.tsx` | Los datos de footprint y delta no reflejan la liquidez real del broker hasta acumular tiempo. | Conectar la generación de footprint con la base de datos de ticks históricos persistidos. |
| **DATA-03** | Relleno con ruido aleatorio sintético en Risk Desk para muestras de posiciones < 30. | `apps/desktop/src/components/panels/RiskPanel.tsx` | Métricas de VaR no paramétrico distorsionadas cuando hay pocas operaciones abiertas. | Usar el historial real de operaciones en lugar de inyectar ruido sintético. |
| **DATA-04** | Respuestas estáticas/stubbed en Gateway de Rust para `journal/performance` (array de ceros) y `calendar/events` (`calendar_stub`). | `crates/ak-core/src/gateway.rs` | Falta de datos dinámicos cuando PostgreSQL o la API de FairEconomy están fuera de línea. | Implementar caché en disco/SQLite local para calendario económico y métricas de journal dinámicas. |

---

### D. Persistencia y Resiliencia (Prioridad MEDIA)

| ID | Problema Encontrado | Componente / Archivos Afectados | Impacto | Solución Propuesta |
|---|---|---|---|---|
| **PERS-01** | Pérdida de persistencia del Trading Journal cuando PostgreSQL no está iniciado (modo Docker no activo). | `apps/desktop/src/components/panels/JournalPanel.tsx`, `crates/ak-core/src/gateway.rs` | Las notas y etiquetas del trader no se guardan localmente si no existe base de datos central PostgreSQL. | Implementar un fallback de almacenamiento IndexedDB local en el navegador para durabilidad sin servidor. |
| **PERS-02** | Esquemas de API JSON (`api/contracts/*.json`) desacoplados de la validación activa del Gateway. | `api/contracts/portfolio.json`, `risk.json`, `crates/ak-core/src/gateway.rs` | Falta de validación estricta de esquemas de contrato en las peticiones entrantes. | Conectar las estructuras de Rust con la validación de esquemas JSON en el Gateway. |

---

## 3. PLAN DE EJECUCIÓN PRIORIZADO POR FASES

### FASE 1: AISLAMIENTO Y OPTIMIZACIÓN DE RENDIMIENTO (Prioridad ALTA)
1. **Web Worker para Strategy Lab (`StrategyLabWorker.ts`)**:
   - Migrar la compilación y ejecución de `signal(bars, params)`, backtesting y Monte Carlo a un hilo secundario (Web Worker).
   - Mantener la UI a 60 FPS ininterrumpidos durante simulaciones cuantitativas complejas.
2. **Optimizador de Renderizado 3D en Volatility Lab**:
   - Implementar un gestor de contexto WebGL y limpieza estricta de memoria en `VolSurface3D.tsx`.
3. **Gestión Estricta de AbortController en Hooks HTTP**:
   - Refactorizar todas las peticiones asíncronas en `YieldPanel`, `RiskPanel` y `MatchTraderPanel` utilizando `useAutoRefresh` o controladores de aborto explícitos.

### FASE 2: TIEMPO REAL NATIVO Y ELIMINACIÓN DE POLLING (Prioridad ALTA)
1. **Conector WebSocket Directo para MatchTrader**:
   - Sustituir el polling HTTP de 2s/10s por una conexión WebSocket directa en `matchTrader.ts` con reconexión automática.
2. **Depuración del Bus de Ticks (`useAkEvents.ts`)**:
   - Eliminar el escuchador genérico redundante de `market.tick` y consolidar todo el flujo en el canal batcheado de 100ms `ak-ticks`.
3. **Persistencia Transaccional de Ticks (`ak-market-data`)**:
   - Habilitar el guardado de ticks en segundo plano en la tabla `market.ticks` de PostgreSQL para permitir replay y order flow histórico genuino.

### FASE 3: INTEGRIDAD DE DATOS Y SERVICIOS PROXIED (Prioridad MEDIA)
1. **Proxy y Caché Server-Side para Yield Curve (US Treasury)**:
   - Crear un endpoint nativo en el Gateway de Rust (`/api/v1/yield/treasury-live`) que descargue y almacene en caché la curva oficial, eliminando el fallback estático del frontend.
2. **Proxy de Calendario Económico Resiliente**:
   - Almacenar en caché la API de FairEconomy en SQLite/Postgres local con actualización en segundo plano, evitando stubs hardcoded.
3. **Order Flow Persistente**:
   - Conectar la lectura del mapa de liquidez y footprint directamente con los ticks almacenados en base de datos.

### FASE 4: PERSISTENCIA LOCAL Y RESILIENCIA OFFLINE (Prioridad MEDIA)
1. **Almacenamiento Local Secundario (IndexedDB / SQLite)**:
   - Implementar una capa de almacenamiento local offline en el frontend para el Trading Journal, asegurando la durabilidad de notas y trades aun sin PostgreSQL.
2. **Validación Estricta de Contratos API**:
   - Integrar la validación de esquemas JSON en el pasarela Rust (`gateway.rs`) utilizando los contratos definidos en `api/contracts/`.

---

## 4. MATRIZ DE RIESGOS Y CONTROL DE CALIDAD

- **Riesgo Cero de Regresión**: Ninguna de las optimizaciones romperá la compatibilidad con MetaTrader 5 ni con la arquitectura de crates existente.
- **Verificación**: Cada fase se validará compilando el frontend (`npm run build`), el backend (`cargo test --workspace`) y ejecutando la suite de integración.

---

*Esperando la aprobación explícita del usuario para iniciar la FASE 1 del Plan de Optimización.*
