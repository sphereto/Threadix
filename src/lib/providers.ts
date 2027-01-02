export interface Provider {
  id: string;
  name: string;
  host: string;
  url: string;
  color: string;
  /** CSS selectors, tried in order, for the prompt box and the send button. */
  composer: string[];
  send: string[];
}

/**
 * Prompt injection is best-effort by nature: these sites change their markup
 * without notice. Selectors live here, in one place, so a fix is a one-line edit.
 * Every adapter falls back to generic heuristics (any visible textarea / textbox,
 * then Enter) if its own selectors miss.
 */
export const PROVIDERS: Provider[] = [
  {
    id: "claude", name: "Claude", host: "claude.ai", url: "https://claude.ai/new", color: "#d4a27f",
    composer: ['div[contenteditable="true"].ProseMirror', '[data-testid="chat-input"]'],
    send: ['button[aria-label="Send message"]', 'button[aria-label="Send Message"]'],
  },
  {
    id: "chatgpt", name: "ChatGPT", host: "chatgpt.com", url: "https://chatgpt.com/", color: "#7fd1b0",
    composer: ["#prompt-textarea", 'div[contenteditable="true"].ProseMirror'],
    send: ['button[data-testid="send-button"]', "#composer-submit-button", 'button[aria-label="Send prompt"]'],
  },
  {
    id: "gemini", name: "Gemini", host: "gemini.google.com", url: "https://gemini.google.com/app", color: "#9aa8ff",
    composer: ["rich-textarea .ql-editor", 'div.ql-editor[contenteditable="true"]'],
    send: ["button.send-button", 'button[aria-label*="Send"]'],
  },
  {
    id: "perplexity", name: "Perplexity", host: "perplexity.ai", url: "https://www.perplexity.ai/", color: "#6fc3d6",
    composer: ["#ask-input", 'textarea[placeholder*="Ask"]'],
    send: ['button[aria-label="Submit"]', 'button[data-testid="submit-button"]'],
  },
  {
    id: "mistral", name: "Le Chat", host: "chat.mistral.ai", url: "https://chat.mistral.ai/chat", color: "#f0a45c",
    composer: ["textarea"], send: ['button[type="submit"]'],
  },
  {
    id: "deepseek", name: "DeepSeek", host: "chat.deepseek.com", url: "https://chat.deepseek.com/", color: "#7aa6e0",
    composer: ["textarea#chat-input", "textarea"], send: [],
  },
  {
    id: "grok", name: "Grok", host: "grok.com", url: "https://grok.com/", color: "#c9c9d1",
    composer: ["textarea"], send: ['button[aria-label="Submit"]'],
  },
  {
    id: "copilot", name: "Copilot", host: "copilot.microsoft.com", url: "https://copilot.microsoft.com/", color: "#e6a1c0",
    composer: ["textarea#userInput", "textarea"], send: ['button[aria-label="Submit message"]'],
  },
];

export const providerById = (id: string): Provider | undefined => PROVIDERS.find((p) => p.id === id);

/** Match a URL to a known provider by hostname (so chips / panes get the right colour). */
export function providerForUrl(url: string): Provider | undefined {
  try {
    const h = new URL(url).hostname.replace(/^www\./, "");
    return PROVIDERS.find((p) => h === p.host || h.endsWith("." + p.host));
  } catch {
    return undefined;
  }
}

const GENERIC_COMPOSER = [
  "textarea",
  'div[contenteditable="true"][role="textbox"]',
  'div[contenteditable="true"]',
  "div.ProseMirror",
];

const bareHost = (url: string) => {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
};

/**
 * The site a prompt may be sent to in a session: a known assistant, or the session's own site. Null when a link
 * has led the pane somewhere else, where your prompt could end up in any box of any page.
 */
export function promptHost(home: string, live?: string): string | null {
  const now = bareHost(live || home);
  return now && (now === bareHost(home) || providerForUrl(live || home)) ? now : null;
}

/** JavaScript run inside a pane: find the prompt box, type the text, send it. It does nothing if the pane has
 *  moved to another site meanwhile. */
export function buildSendScript(p: Provider | undefined, text: string, host: string): string {
  const composer = [...(p?.composer ?? []), ...GENERIC_COMPOSER];
  const send = p?.send ?? [];
  return `(async () => {
  if (location.hostname.replace(/^www\\./, '') !== ${JSON.stringify(host)}) return;
  const text = ${JSON.stringify(text)};
  const composerSel = ${JSON.stringify(composer)};
  const sendSel = ${JSON.stringify(send)};
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const visible = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden'; };
  async function find(sels, timeout) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      for (const s of sels) {
        let els = []; try { els = [...document.querySelectorAll(s)].filter(visible); } catch (e) {}
        if (els.length) return els[els.length - 1];
      }
      await sleep(120);
    }
    return null;
  }
  const box = await find(composerSel, 5000);
  if (!box) return;
  box.focus();
  if (box.tagName === 'TEXTAREA' || box.tagName === 'INPUT') {
    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(box), 'value').set;
    setter.call(box, text);
    box.dispatchEvent(new Event('input', { bubbles: true }));
  } else {
    const sel = getSelection(); const range = document.createRange();
    range.selectNodeContents(box); sel.removeAllRanges(); sel.addRange(range);
    if (!document.execCommand('insertText', false, text)) {
      box.textContent = text;
      box.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: text }));
    }
  }
  await sleep(220);
  const btn = await find(sendSel, 1500);
  if (btn && !btn.disabled && btn.getAttribute('aria-disabled') !== 'true') { btn.click(); return; }
  const ev = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true };
  box.dispatchEvent(new KeyboardEvent('keydown', ev));
  box.dispatchEvent(new KeyboardEvent('keyup', ev));
})();`;
}
