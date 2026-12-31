import { ErrorBoundary } from "./ErrorBoundary";
import { WebPage } from "./WebPage";
import { useApp } from "../state/store";
import { SplitView } from "../features/panes/SplitView";
import { DownloadsPage } from "../pages/DownloadsPage";
import { ExtensionsPage } from "../pages/ExtensionsPage";
import { OverviewPage } from "../pages/OverviewPage";
import { HistoryPage } from "../pages/HistoryPage";
import { NewTab } from "../pages/NewTab";
import { SettingsPage } from "../pages/SettingsPage";
import type { Tab } from "../types";

/** The active tab's page: an internal page drawn by the interface, or a slot for a native web view. */
function TabPage({ tab }: { tab: Tab }) {
  switch (tab.kind) {
    case "newtab":
      return <NewTab />;
    case "settings":
      return <SettingsPage section={tab.section} />;
    case "downloads":
      return <DownloadsPage />;
    case "history":
      return <HistoryPage />;
    case "extensions":
      return <ExtensionsPage />;
    case "overview":
      return <OverviewPage />;
    default:
      return <WebPage key={tab.id} tab={tab} />;
  }
}

/** The area under the toolbar: the tab's page, then the open session panes beside it. */
export function Content() {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
  return <SplitView tabCell={<ErrorBoundary page key={tab.id + tab.kind}><TabPage tab={tab} /></ErrorBoundary>} />;
}
