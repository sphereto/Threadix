/* Threadix content bridge.
 *
 * Injected at document-start into every web page (tab or AI pane) and nothing
 * else. It runs BEFORE page scripts. Rust prepends `window.__TX_CFG = {...}`.
 *
 * Pages can only reach three allow-listed commands (content_report,
 * content_shortcut, content_scroll) and Rust re-validates everything, so this
 * file is a convenience layer, never a trust boundary.
 */
(function () {
  'use strict';
  if (window.__tx) return;
  var CFG = window.__TX_CFG || {};
  try { delete window.__TX_CFG; } catch (e) { window.__TX_CFG = undefined; }
  /* The secret of this page view. It lives only in this closure: a call to one of the commands
   * without it is refused by Rust, so page scripts cannot report for us. */
  var TOKEN = typeof CFG.token === 'string' ? CFG.token : '';
  /* Take hold of the engine's invoke now, before page scripts can replace it with one that reads
   * the arguments. If it is not there yet it is taken at the first call. */
  var TI = window.__TAURI_INTERNALS__;
  var INVOKE = TI && typeof TI.invoke === 'function' ? TI.invoke : null;

  var state = { block: !!CFG.block, gpc: !!CFG.gpc, sync: !!CFG.sync };
  var isMac = /Mac|iPhone|iPad/.test(navigator.platform || '');

  function ipc(cmd, args, failed) {
    failed = failed || function () {};
    try {
      if (!TOKEN) return failed();
      if (!INVOKE) {
        TI = window.__TAURI_INTERNALS__;
        if (TI && typeof TI.invoke === 'function') INVOKE = TI.invoke;
      }
      if (!INVOKE) return failed();
      args.token = TOKEN;
      var p = INVOKE.call(TI, cmd, args);
      if (p && p.catch) p.catch(failed);
    } catch (e) { failed(); }
  }

  /* ── 0. Popups this page opens ──────────────────────────────────────────
   * Remembered, so the lock can close them: a sign-in popup is a window of its own and would
   * stay on screen. */
  var popups = [];
  try {
    var realOpen = window.open;
    if (typeof realOpen === 'function') {
      window.open = new Proxy(realOpen, {
        apply: function (target, self, args) {
          var w = Reflect.apply(target, self, args);
          if (w && popups.length < 20) popups.push(w);
          return w;
        }
      });
    }
  } catch (e) {}
  function closePopups() {
    var list = popups; popups = [];
    for (var i = 0; i < list.length; i++) { try { list[i].close(); } catch (e) {} }
  }

  /* ── 1. Privacy signals ─────────────────────────────────────────────── */
  if (state.gpc) {
    try {
      Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: function () { return true; }, configurable: true });
      Object.defineProperty(Navigator.prototype, 'doNotTrack', { get: function () { return '1'; }, configurable: true });
    } catch (e) {}
  }

  /* ── 2. Tracker blocking (third-party analytics / ad hosts) ─────────── */
  // Conservative: only hosts whose sole purpose is tracking or advertising.
  var BLOCKED = Array.isArray(CFG.trackers) ? CFG.trackers : []; // the list lives in scripts/trackers.txt
  var blockedSet = {};
  BLOCKED.forEach(function (h) { blockedSet[h] = 1; });

  function siteOf(host) { var p = host.split('.'); return p.length <= 2 ? host : p.slice(-2).join('.'); }
  function hostBlocked(host) {
    var h = host.toLowerCase();
    while (h) {
      if (blockedSet[h]) return true;
      var i = h.indexOf('.');
      if (i < 0) break;
      h = h.slice(i + 1);
    }
    return false;
  }
  var pageSite = siteOf(location.hostname || '');
  function isBlocked(u) {
    if (!state.block || !u) return false;
    try {
      var url = new URL(String(u), location.href);
      if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
      if (siteOf(url.hostname) === pageSite) return false; // never block first-party
      return hostBlocked(url.hostname);
    } catch (e) { return false; }
  }

  var blockedPending = 0;
  function hit() { blockedPending++; scheduleReport(); }

  // Patching built-ins can trip bot-detection (Cloudflare Turnstile guards the AI sites), so the
  // patches are only installed when blocking is ON, never inside AI panes, and never on auth/challenge hosts.
  var SKIP = /(^|\.)(accounts\.google\.com|challenges\.cloudflare\.com|login\.microsoftonline\.com|appleid\.apple\.com|login\.live\.com)$/;
  var blockingInstalled = false;
  function maybeInstallBlocking() {
    if (blockingInstalled || !state.block || CFG.pane || SKIP.test(location.hostname || '')) return;
    blockingInstalled = true;
    try {
      var _fetch = window.fetch;
      if (_fetch) window.fetch = function (input) {
        var u = typeof input === 'string' ? input : input && input.url;
        if (isBlocked(u)) { hit(); return Promise.reject(new TypeError('Blocked by Threadix')); }
        return _fetch.apply(this, arguments);
      };
      var _xo = XMLHttpRequest.prototype.open, _xs = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open = function (m, u) { this.__txb = isBlocked(u); if (this.__txb) hit(); return _xo.apply(this, arguments); };
      XMLHttpRequest.prototype.send = function () {
        if (this.__txb) { var x = this; setTimeout(function () { try { x.dispatchEvent(new Event('error')); } catch (e) {} }, 0); return; }
        return _xs.apply(this, arguments);
      };
      if (navigator.sendBeacon) {
        var _sb = navigator.sendBeacon.bind(navigator);
        navigator.sendBeacon = function (u) { if (isBlocked(u)) { hit(); return true; } return _sb.apply(null, arguments); };
      }
      // Dynamically injected <script>/<img>/<iframe> (how GA, GTM, FB Pixel, Hotjar … load).
      [[window.HTMLScriptElement, 'src'], [window.HTMLImageElement, 'src'], [window.HTMLIFrameElement, 'src']].forEach(function (pair) {
        var proto = pair[0] && pair[0].prototype; if (!proto) return;
        var d = Object.getOwnPropertyDescriptor(proto, pair[1]); if (!d || !d.set) return;
        Object.defineProperty(proto, pair[1], {
          configurable: true, enumerable: d.enumerable, get: d.get,
          set: function (v) {
            if (isBlocked(v)) { hit(); var el = this; setTimeout(function () { try { el.dispatchEvent(new Event('error')); } catch (e) {} }, 0); return; }
            d.set.call(this, v);
          }
        });
      });
      var _sa = Element.prototype.setAttribute;
      Element.prototype.setAttribute = function (n, v) {
        if (n === 'src' && /^(SCRIPT|IMG|IFRAME)$/.test(this.tagName) && isBlocked(v)) { hit(); return; }
        return _sa.apply(this, arguments);
      };
    } catch (e) {}
  }
  maybeInstallBlocking();

  /* ── 3. Page state → UI (title, favicon, history, blocked count) ───── */
  var lastSent = '', timer = 0;
  function collect() {
    var fav = '';
    try {
      var links = document.querySelectorAll('link[rel~="icon" i]');
      for (var i = 0; i < links.length; i++) { if (links[i].href) { fav = links[i].href; break; } }
    } catch (e) {}
    var nav = window.navigation;
    return {
      title: document.title || '',
      favicon: fav,
      canBack: nav && typeof nav.canGoBack === 'boolean' ? nav.canGoBack : history.length > 1,
      canFwd: nav && typeof nav.canGoForward === 'boolean' ? nav.canGoForward : false
    };
  }
  function report() {
    timer = 0;
    var r = collect();
    var key = JSON.stringify(r);
    var blocked = blockedPending; blockedPending = 0;
    if (key === lastSent && !blocked) return;
    lastSent = key;
    r.blocked = blocked;
    ipc('content_report', { report: r });
  }
  function scheduleReport() { if (!timer) timer = setTimeout(report, 250); }
  ['DOMContentLoaded', 'load', 'pageshow', 'popstate', 'hashchange'].forEach(function (ev) { window.addEventListener(ev, scheduleReport, true); });
  try { if (window.navigation) window.navigation.addEventListener('currententrychange', scheduleReport); } catch (e) {}
  document.addEventListener('DOMContentLoaded', function () {
    try {
      new MutationObserver(scheduleReport).observe(document.head || document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['href', 'rel'] });
    } catch (e) {}
  });

  /* ── 4. Keyboard shortcuts while the page has focus ─────────────────── */
  // The table (src/shortcuts.json) comes with the config, the same one the app and the backend read. Rules as in Chrome:
  //  - reserved keys (new, close, reopen tab, next and previous tab, private tab) never reach the page;
  //  - every other shortcut goes to the page first and runs only if the page did not handle it (preventDefault);
  //  - a held key runs once, except the few commands the table lists as repeating.
  var KEYS = (CFG.keys && typeof CFG.keys === 'object') ? CFG.keys : {};
  function setOf(list) { var o = {}; if (list && list.length) for (var i = 0; i < list.length; i++) o[list[i]] = true; return o; }
  var RESERVED = setOf(CFG.reserved), REPEAT = setOf(CFG.repeat), OBSERVE = setOf(CFG.observe);
  // The key a shortcut means, on any layout: digits and punctuation from the physical key, letters from what is
  // typed (or the physical key on non-Latin layouts). Same rules as keyName in src/lib/keys.ts.
  function keyName(e) {
    var code = e.code || '';
    var m = /^(?:Digit|Numpad)([0-9])$/.exec(code);
    if (m) return m[1];
    if (code === 'Comma') return ',';
    if (code === 'Equal' || code === 'NumpadAdd') return '=';
    if (code === 'Minus' || code === 'NumpadSubtract') return '-';
    var typed = (e.key || '').toLowerCase();
    if (/^[a-z]$/.test(typed)) return typed;
    m = /^Key([A-Z])$/.exec(code);
    if (m) return m[1].toLowerCase();
    return typed === '+' ? '=' : (typed === 'esc' ? 'escape' : typed);
  }
  function commandFor(e) {
    if (!e.isTrusted || e.isComposing) return null;
    if (e.getModifierState && e.getModifierState('AltGraph')) return null;
    var mod = isMac ? e.metaKey : e.ctrlKey;
    var combo = (mod ? 'ctrl+' : '') + (e.altKey ? 'alt+' : '') + (e.shiftKey ? 'shift+' : '') + keyName(e);
    return Object.prototype.hasOwnProperty.call(KEYS, combo) ? KEYS[combo] : null;
  }
  function sendShortcut(e, name) {
    if (e.repeat && !REPEAT[name]) return; // a held key runs once
    ipc('content_shortcut', { name: name });
  }
  var waiting = typeof WeakSet === 'function' ? new WeakSet() : null; // key presses the page has not yet had its say on
  // Capture phase, before any page script: reserved keys are taken at once; the others are only noted.
  window.addEventListener('keydown', function (e) {
    if (e.defaultPrevented) return;
    var name = commandFor(e);
    if (!name) return;
    if (RESERVED[name]) {
      e.preventDefault(); e.stopPropagation();
      sendShortcut(e, name);
      return;
    }
    if (!waiting) return;
    waiting.add(e);
    // If the page stops the event before it comes back up to the window, this still settles it once it is done.
    setTimeout(function () { settle(e, name); }, 0);
  }, true);
  // Bubble phase: the last place the page's own handlers can have seen the key.
  window.addEventListener('keydown', function (e) {
    if (waiting && waiting.has(e)) settle(e, commandFor(e));
  }, false);
  function settle(e, name) {
    if (!waiting || !waiting.has(e)) return;
    waiting.delete(e);
    if (!name || e.defaultPrevented) return; // the page handled it: its shortcut wins
    if (!OBSERVE[name]) { try { e.preventDefault(); } catch (x) {} }
    sendShortcut(e, name);
  }

  /* ── 4b. Links that open a tab (target=_blank, Ctrl/Shift/middle-click) ──
     Asked for from here, because the engine's own new-window report did not open a tab in the
     Windows test. If the message cannot be sent, window.open tries the engine instead. Runs in
     the bubble phase so a page's own handler can still preventDefault. */
  function onLinkClick(e) {
    if (!e.isTrusted || e.defaultPrevented) return;
    var aux = e.type === 'auxclick';
    if (aux ? e.button !== 1 : e.button !== 0) return;
    var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a || a.hasAttribute('download')) return;
    var t = (a.getAttribute('target') || '').toLowerCase();
    if (!(aux || e.ctrlKey || e.metaKey || e.shiftKey || t === '_blank' || t === '_new')) return;
    var href = a.href;
    if (typeof href !== 'string' || !/^https?:/i.test(href)) return;
    e.preventDefault();
    ipc('content_shortcut', { name: 'link.open', url: href, background: aux || ((e.ctrlKey || e.metaKey) && !e.shiftKey) },
      function () { window.open(href, '_blank', 'noopener'); }); // never a dead link
  }
  document.addEventListener('click', onLinkClick, false);
  document.addEventListener('auxclick', onLinkClick, false);

  /* ── 5. Synchronised scrolling between AI panes ─────────────────────── */
  var applying = 0, scrollTimer = 0, lastScroller = null;
  document.addEventListener('scroll', function (ev) {
    if (!state.sync || applying) return;
    var el = ev.target === document ? document.scrollingElement : ev.target;
    if (!el || el.nodeType !== 1) return;
    var max = el.scrollHeight - el.clientHeight;
    if (max < 200) return; // ignore tiny scrollers (code blocks, textareas…)
    lastScroller = el;
    if (scrollTimer) return;
    scrollTimer = requestAnimationFrame(function () {
      scrollTimer = 0;
      var m = el.scrollHeight - el.clientHeight;
      if (m > 0) ipc('content_scroll', { ratio: Math.max(0, Math.min(1, el.scrollTop / m)) });
    });
  }, true);
  function findScroller() {
    if (lastScroller && document.contains(lastScroller)) return lastScroller;
    var best = null, bestScore = 0;
    var nodes = document.querySelectorAll('main, section, article, div');
    for (var i = 0; i < nodes.length && i < 4000; i++) {
      var n = nodes[i], span = n.scrollHeight - n.clientHeight;
      if (span < 200 || n.clientHeight < 200) continue;
      var oy = getComputedStyle(n).overflowY;
      if (oy !== 'auto' && oy !== 'scroll') continue;
      var score = n.clientHeight * n.clientWidth;
      if (score > bestScore) { best = n; bestScore = score; }
    }
    var root = document.scrollingElement;
    if (!best && root && root.scrollHeight - root.clientHeight > 50) best = root;
    lastScroller = best;
    return best;
  }

  /* ── API used by Rust via webview.eval() ────────────────────────────── */
  window.__tx = Object.freeze({
    config: function (c) { if (!c) return; if ('block' in c) { state.block = !!c.block; maybeInstallBlocking(); } if ('gpc' in c) state.gpc = !!c.gpc; if ('sync' in c) state.sync = !!c.sync; },
    closePopups: closePopups,
    scrollTo: function (ratio) {
      var el = findScroller(); if (!el) return;
      var max = el.scrollHeight - el.clientHeight; if (max <= 0) return;
      // at once, even on a page that animates its scrolling: the animation would be sent back as a new scroll
      clearTimeout(applying);
      applying = setTimeout(function () { applying = 0; }, 140);
      if (el.scrollTo) el.scrollTo({ top: ratio * max, behavior: 'instant' }); else el.scrollTop = ratio * max;
    }
  });
})();
