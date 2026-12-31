import { create } from "zustand";
import { toast } from "../features/panes/toast";
import { defaultHome, readHome, type Home } from "../lib/home";
import { call } from "../lib/tauri";

/** Big pictures are made smaller before they are kept. */
const MAX_SIDE = 2560;
const MAX_FILE = 60 * 1024 * 1024;

interface HomeState {
  home: Home;
  /** your own picture, as a data address */
  image: string;
  editing: boolean;
  undo: Home[];
}

export const useHome = create<HomeState>(() => ({ home: defaultHome(), image: "", editing: false, undo: [] }));

let loaded = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let lastTag = "";

export async function loadHome() {
  try {
    const [raw, image] = await Promise.all([call<string | null>("kv_get", { key: "home" }), call<string | null>("kv_get", { key: "wallpaper" })]);
    let saved: unknown = null;
    try {
      saved = raw && JSON.parse(raw);
    } catch {
      // damaged: start from the usual page
    }
    useHome.setState({ home: readHome(saved), image: image?.startsWith("data:image/") ? image : "" });
    loaded = true;
  } catch (e) {
    // Nothing is saved over what could not be read.
    console.warn("home page not loaded", e);
  }
}

function save() {
  timer = undefined;
  if (loaded) void call("kv_set", { key: "home", value: JSON.stringify(useHome.getState().home) }).catch(toast);
}
function saveSoon() {
  clearTimeout(timer);
  timer = setTimeout(save, 300);
}
/** The page is going away: do not leave the last change behind. */
export function flushHome() {
  if (timer === undefined) return;
  clearTimeout(timer);
  save();
}

/** Every change goes through here. Changes with the same `tag` in a row (typing, one drag) undo together. */
export function editHome(change: (h: Home) => Home, tag = "") {
  useHome.setState((s) => {
    const home = change(s.home);
    if (home === s.home) return s;
    const joined = tag !== "" && tag === lastTag;
    lastTag = tag;
    return { home, undo: joined ? s.undo : [...s.undo, s.home].slice(-50) };
  });
  saveSoon();
}

export function undoHome() {
  const { undo } = useHome.getState();
  if (!undo.length) return;
  lastTag = "";
  useHome.setState({ home: undo[undo.length - 1], undo: undo.slice(0, -1) });
  saveSoon();
}

export function setEditing(editing: boolean) {
  lastTag = "";
  useHome.setState({ editing, undo: [] });
  if (!editing) flushHome();
}

/** Uses a picture from this computer as the wallpaper. Throws a message to show. */
export async function ownPicture(file: File) {
  if (file.size > MAX_FILE) throw "That picture is too large.";
  const src = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.src = src;
    await img.decode().catch(() => {
      throw "That file is not a picture Threadix can read.";
    });
    const k = Math.min(1, MAX_SIDE / Math.max(img.naturalWidth, img.naturalHeight, 1));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round((img.naturalWidth || 1920) * k));
    canvas.height = Math.max(1, Math.round((img.naturalHeight || 1080) * k));
    canvas.getContext("2d")!.drawImage(img, 0, 0, canvas.width, canvas.height);
    const image = canvas.toDataURL("image/jpeg", 0.86);
    await call("kv_set", { key: "wallpaper", value: image });
    useHome.setState({ image });
    editHome((h) => ({ ...h, wallpaper: "image" }));
  } finally {
    URL.revokeObjectURL(src);
  }
}
