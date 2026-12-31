import { Component, type ReactNode } from "react";
import { logEvent } from "../state/monitor";

/**
 * Without this, one mistake while drawing takes the whole window down to an empty frame. Here it costs only the part it
 * happened in: `page` for one of our pages, otherwise the whole interface.
 */
export class ErrorBoundary extends Component<{ page?: boolean; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(error: unknown) {
    const e = error instanceof Error ? error : new Error(String(error));
    logEvent("error", "interface-crash", e.message, { stack: e.stack, page: !!this.props.page });
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <main className="crash" role="alert">
        <b>{this.props.page ? "This page stopped working" : "Threadix ran into a problem"}</b>
        <p>Your tabs, bookmarks and history are safe.</p>
        <button className="btn pri" autoFocus onClick={() => this.setState({ failed: false })}>Try again</button>
      </main>
    );
  }
}
