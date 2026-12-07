import { useApp } from "../state/store";
import { tabLabel } from "../state/native";
import { DownloadsPage } from "../pages/DownloadsPage";
import { NewTab } from "../pages/NewTab";
import { SettingsPage } from "../pages/SettingsPage";
import { Workstation } from "../pages/Workstation";
import { NativeSlot } from "./NativeSlot";

/** The area under the toolbar: an internal page, or a slot for a native web view. */
export function Content() {
  const tab = useApp((s) => s.tabs.find((t) => t.id === s.activeId) ?? s.tabs[0]);
  switch (tab.kind) {
    case "newtab":
      return <NewTab />;
    case "settings":
      return <SettingsPage section={tab.section} />;
    case "downloads":
      return <DownloadsPage />;
    case "workstation":
      return tab.ws ? <Workstation key={tab.id} tab={tab} /> : null;
    default:
      return <NativeSlot key={tab.id} label={tabLabel(tab.id)} note={tab.url} />;
  }
}
