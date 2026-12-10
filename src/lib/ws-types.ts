/** Workspace shapes from docs/plan/CONTRACT.md. */
export type WsTab = { id: string; url: string; title: string };
export type Isolated = { id: string; name: string; url: string; color: string | null };
export type Workspace = {
  tabs: WsTab[];
  activeTab: string | null;
  isolated: Isolated[];
  panes: string[];
  weights: Record<string, number>;
};
