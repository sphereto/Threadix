import { createElement, type ComponentType } from "react";
import { Row, Toggle } from "../../components/Controls";
import { patchSettings, useSettings } from "../../state/settings";
import Bookmarks from "./Bookmarks";
import Diagnostics from "./Diagnostics";
import Power from "./Power";
import SiteSettings from "./SiteSettings";
import Security from "./Security";
import SiteData from "./SiteData";

/** Settings → Saved logins (T05). One row, so it lives here instead of in a file of its own. */
function Logins() {
  const forget = useSettings((s) => s.forgetLoginsOnExit);
  return createElement(
    Row,
    {
      title: "Forget saved logins on exit",
      hint: "Logins are kept encrypted so you stay signed in after locking or restarting. Turn this on to be signed out of every site each time you quit",
    },
    createElement(Toggle, { label: "Forget saved logins on exit", on: forget, onChange: (v: boolean) => patchSettings({ forgetLoginsOnExit: v }) }),
  );
}

/**
 * Settings sections added by threads: put the component in this folder and add one line here.
 * They appear after "Downloads", before "About".
 */
export const EXTRA_SECTIONS: { id: string; label: string; Component: ComponentType }[] = [
  { id: "bookmarks", label: "Bookmarks", Component: Bookmarks }, // T09
  { id: "security", label: "Lock", Component: Security }, // T02
  { id: "logins", label: "Saved logins", Component: Logins }, // T05
  { id: "sitedata", label: "Site data", Component: SiteData }, // T10
  { id: "power", label: "Power", Component: Power }, // T07
  { id: "diagnostics", label: "Diagnostics", Component: Diagnostics }, // T07
  { id: "permissions", label: "Site permissions", Component: SiteSettings }, // T08
];
