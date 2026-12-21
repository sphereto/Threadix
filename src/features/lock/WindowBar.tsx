import { call } from "../../lib/tauri";
import { Icon } from "../../components/Icon";

/** Same window buttons as the title bar, so a locked app can still be minimised or closed. */
export function WindowBar() {
  return (
    <div className="bar lk-bar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <i />
        <span>Threadix</span>
      </div>
      <div className="tabs" data-tauri-drag-region />
      <div className="wc">
        <button className="ib" title="Minimize" aria-label="Minimize" onClick={() => call("win_minimize")}>
          <Icon name="min" />
        </button>
        <button className="ib close" title="Close" aria-label="Close window" onClick={() => call("win_close")}>
          <Icon name="close" />
        </button>
      </div>
    </div>
  );
}
