// Runs first in an extension's own window, and in its background part (extensions.rs puts it there). To the engine every view of Threadix is a window of its own with one active
// tab, the interface and the popup included, so an extension asking for "the current tab" could be given any of them.
// Here it is given the page you are looking at.
// `at.background`: no window, and nobody to say which page you are on, so it is the one shown last.
// `at.popup`: the page under the toolbar button. `at.url`: the page you are on, or null when it has no business there.
(function (at) {
  "use strict";
  const CLOSE = "https://threadix.invalid/close"; // extension_window.rs catches it
  const same = (a, b) => {
    try {
      return new URL(a).href === new URL(b).href;
    } catch {
      return false;
    }
  };
  const origin = (u) => {
    try {
      return new URL(u).origin;
    } catch {
      return "";
    }
  };
  const ours = (t) => /^(https?:\/\/tauri\.localhost|tauri:\/\/)/.test(t.url || "");
  // what Chrome would say on a New Tab: there is a tab, and nothing can be done to it
  const none = (url) => ({ id: -1, index: 0, windowId: -1, active: true, highlighted: true, selected: true, pinned: false, incognito: false, status: "complete", title: "New Tab", url: url || "chrome://newtab/" });

  let known = null; // the page may move on while the popup is open: it is still that tab
  function pick(all) {
    if (at.background) return all.filter((t) => !/^chrome-extension:/.test(t.url || "")).sort((a, b) => (b.lastAccessed || 0) - (a.lastAccessed || 0))[0] || null;
    if (known !== null) {
      const still = all.find((t) => t.id === known);
      if (still) return still;
    }
    if (!at.url) return null;
    let found = all.filter((t) => same(t.url, at.url));
    if (!found.length) {
      // its address changed in between. Two of one site: better none than the wrong one.
      found = all.filter((t) => t.url && origin(t.url) === origin(at.url));
      if (found.length > 1) found = [];
    }
    found.sort((a, b) => (b.lastAccessed || 0) - (a.lastAccessed || 0) || b.id - a.id);
    if (found[0]) known = found[0].id;
    return found[0] || null;
  }

  // Chrome's functions take a callback or give a promise
  const both = (work) =>
    function (...args) {
      const back = typeof args[args.length - 1] === "function" ? args.pop() : null;
      const done = Promise.resolve().then(() => work(...args));
      if (!back) return done;
      done.then(back, () => back());
    };
  function put(owner, name, fn) {
    if (!owner) return;
    try {
      owner[name] = fn;
      if (owner[name] !== fn) Object.defineProperty(owner, name, { value: fn, configurable: true });
    } catch {
      /* the engine's own stays */
    }
  }

  function open(url) {
    const to = new URL(url, location.href);
    const me = new URL(location.href);
    if (/^https?:$/.test(to.protocol) || (to.protocol === me.protocol && to.host === me.host)) window.open(to.href);
    return none(to.href);
  }

  function fix(api) {
    const { tabs, windows, runtime } = api;
    if ((at.popup || at.background) && tabs && tabs.query) {
      const real = tabs.query.bind(tabs);
      put(tabs, "query", both(async (q) => {
        const { active, highlighted, currentWindow, lastFocusedWindow, windowId, ...rest } = q || {};
        if (currentWindow === false || lastFocusedWindow === false) return [];
        const shown = pick((await real({})).filter((t) => !ours(t)));
        const is = (t) => !!shown && t.id === shown.id;
        const want = active === undefined ? highlighted : active;
        const out = (await real(rest))
          .filter((t) => !ours(t) && !same(t.url, location.href))
          .map((t) => ({ ...t, active: is(t), highlighted: is(t), selected: is(t) }))
          .filter((t) => want === undefined || t.active === want);
        return want === true && !shown && !Object.keys(rest).length ? [none()] : out;
      }));
      put(tabs, "getCurrent", both(() => undefined)); // a popup is in no tab
    }
    if (at.background) return; // what follows needs a window
    if (tabs) put(tabs, "create", both((p) => open((p && p.url) || "about:blank")));
    if (windows) {
      put(windows, "create", both((p) => {
        const urls = [].concat((p && p.url) || []);
        return { id: -1, focused: true, type: "popup", tabs: urls.map(open) };
      }));
    }
    if (runtime && runtime.getManifest) {
      put(runtime, "openOptionsPage", both(() => {
        const m = runtime.getManifest();
        const page = (m.options_ui && m.options_ui.page) || m.options_page;
        if (!page) throw new Error("No options page");
        open(runtime.getURL(page));
      }));
    }
  }

  for (const api of new Set([globalThis.chrome, globalThis.browser])) if (api) fix(api);
  if (at.background) return;
  // the engine would take the page away and leave its empty window
  put(window, "close", () => void (location.href = CLOSE));
})
