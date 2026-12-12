/** Workspace shapes from docs/plan/CONTRACT.md. */
export type WsTab = { id: string; url: string; title: string };
export type Isolated = { id: string; name: string; url: string; color: string | null; profileId: string };
/** A group of isolated sessions. One is shown on the toolbar at a time. */
export type Profile = { id: string; name: string };
export type Workspace = {
  tabs: WsTab[];
  activeTab: string | null;
  isolated: Isolated[];
  profiles: Profile[];
  activeProfile: string;
  /** open sessions; while any is open they are shown instead of the tab page */
  panes: string[];
  weights: Record<string, number>;
};
