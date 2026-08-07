/**
 * AK-TERMINAL — ErrorBoundary
 * Professional error state with clear diagnostics and recovery action.
 */

import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props { children: ReactNode; name?: string; }
interface State { error: Error | null; trace: string; }

export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null, trace: "" };

  static getDerivedStateFromError(error: Error): Partial<State> {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error(`[AK-TERMINAL / ErrorBoundary:${this.props.name ?? "?"}]`, error, info);
    this.setState({ trace: info.componentStack ?? "" });
  }

  private reset = () => this.setState({ error: null, trace: "" });

  render() {
    const { error, trace } = this.state;
    if (!error) return this.props.children;

    const module = this.props.name?.toUpperCase() ?? "PANEL";

    return (
      <div className="ak-error-state">
        <div className="ak-error-icon">✗</div>
        <div className="ak-error-title">
          {module} — RENDER ERROR
        </div>
        <div className="ak-error-message">
          {error.message}
        </div>
        {trace && (
          <pre className="ak-error-trace">
            {trace.trim().split("\n").slice(0, 10).join("\n")}
          </pre>
        )}
        <button className="ak-btn-accent" onClick={this.reset}>
          ↺ RELOAD PANEL
        </button>
      </div>
    );
  }
}
