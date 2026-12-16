import { useApp } from "../state/store";
import { tabLabel } from "../state/native";
import { SplitView } from "../features/panes/SplitView";
import { DownloadsPage } from "../pages/DownloadsPage";
import { HistoryPage } from "../pages/HistoryPage";
import { NewTab } from "../pages/NewTab";
import { SettingsPage } from "../pages/SettingsPage";
import { NativeSlot } from "./NativeSlot";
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
    default:
      return <NativeSlot key={tab.id} label={tabLabel(tab.id)} note={tab.url} />;
  }
}

/** The area under the toolbar: the tab's page, then the open session panes beside it. */
export function Content() {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
  return <SplitView tabCell={<TabPage tab={tab} />} />;
}
