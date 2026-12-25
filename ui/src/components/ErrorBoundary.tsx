import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertCircle, RefreshCw } from "lucide-react";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    message: "",
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error.message || "Unexpected rendering error.",
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("Clair UI error boundary caught error:", error, info.componentStack);
  }

  render(): ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }

    return (
      <div className="flex h-screen w-screen items-center justify-center bg-[var(--clair-bg-canvas)] p-[20px] text-[var(--clair-text-primary)]">
        <div
          role="alert"
          className="flex w-full max-w-[420px] flex-col items-center gap-[12px] rounded-[16px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-surface)] p-[24px] text-center shadow-[var(--clair-shadow-card)]"
        >
          <div className="flex size-[44px] items-center justify-center rounded-full bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]">
            <AlertCircle className="size-[22px]" />
          </div>
          <h1 className="text-[16px] font-semibold leading-[22px]">Something went wrong</h1>
          <p className="break-words text-[12px] leading-[18px] text-[var(--clair-text-secondary)]">
            {this.state.message}
          </p>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="mt-[4px] inline-flex items-center gap-[6px] rounded-[10px] bg-[var(--clair-bg-brand-solid)] px-[14px] py-[8px] text-[12px] font-semibold text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
          >
            <RefreshCw className="size-[13px]" />
            Reload view
          </button>
        </div>
      </div>
    );
  }
}
