import React from "react";

interface ErrorBoundaryState {
  hasError: boolean;
  errorText: string;
}

export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, errorText: "" };
  }

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    const msg = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
    return { hasError: true, errorText: msg };
  }

  render() {
    if (this.state.hasError) {
      return (
        <div
          style={{
            padding: 24,
            background: "var(--bg)",
            color: "var(--text)",
            height: "100vh",
            display: "flex",
            flexDirection: "column",
            gap: 12,
          }}
        >
          <div className="panel" style={{ maxWidth: 640, display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="label">Unhandled UI Error</div>
            <div className="alert-red mono">{this.state.errorText}</div>
            <div>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => window.location.reload()}
              >
                Reload UI
              </button>
            </div>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}
