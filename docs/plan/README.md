# Threadix: plan for multi-thread development

**Status: approved. Phase 0 is done; Phase A (T2, T3, T4) is merged; T5 is next. Each thread has one task.**

## 1. How this works

Threadix is too big for one conversation, so it is split into **slices**. Each slice (a "thread") is one AI
session working on one area, against a written contract, inside files it owns. **One integrator (the "I" thread)
merges everything**: applies each thread's delivery, resolves conflicts, runs the gates, and hands back a build
that the product owner tests on real Windows. Threads never merge into each other.

```
 owner  ──prompt + repo zip──▶  thread Txx  ──delivery zip + HANDOFF.md──▶  integrator
   ▲                                                                            │
   └──────────── merged zip → push → CI → portable build → test ◀──────────────┘
```

Files in this folder:

| file | what |
|---|---|
| `README.md` | this plan: product, features, threads, phases, integration |
| `COMMON-RULES.md` | rules every thread follows, the delivery format, the definition of done, lessons learned |
| `CONTRACT.md` | the commands and events threads agree on **before** building (draft; this is what to review hardest) |
| `threads/T02 … T12` | one file per thread: goal, scope, owned files, tasks, acceptance, and the **prompt to paste** |

## 2. The product

A fast, private **Windows 10/11 browser** with an **AI workstation**. Windows only for now (macOS and Linux are parked).

- **Tabs on top are shared sessions**: one browser profile, like Chrome (shared logins, cache, history).
- **Chips under the tabs are isolated sessions**: AI and web sites, each with its **own** profile and logins. A chip
  toggles open as a pane next to the tab's page; panes resize by dragging; there are no 1/2/3/4 layouts.
  (See `../LAYOUT.md`: tabs or sessions, never both; sessions grouped in profiles.)
- **The address bar** never changes with the isolated panes. Typing in it opens a **new tab**.
- **Locked by a PIN or passphrase.** Everything private is encrypted at rest; locking wipes working data from the PC.
  Portable (flash drive) and installed editions.

Principles every thread keeps: nothing private in plain text; web pages get no new powers; Windows 10 first;
simple over clever; every behaviour has a test or a test-plan line.

## 3. Feature inventory

Status: **have** = works in the build you tested (M1) · **core** = written and unit-tested in `crates/`, not wired
into the app · **part** = only some of it is in `crates/` · **old** = written in my earlier shell, which the app does
not use; it has to be ported · **new** = not started. "T" = the thread that delivers it.

### A. Browsing (the build you tested)
| | feature | status | T |
|---|---|---|---|
| A1 | Tabs, address bar with suggestions, search | have | T3 reshapes |
| A2 | Native page views, batched layout | have | T6 extends |
| A3 | Popout overlay (menu / downloads / settings) | have | |
| A4 | Downloads with live progress | have | T5 encrypts the list |
| A5 | Bookmarks, history, recents, new-tab page, weather, focus time | have | T5 encrypts |
| A6 | AI workstation, broadcast prompt | have | T3 reshapes |
| A7 | Injected page script (favicon, nav state, scroll, shortcuts, tracker blocking, DNT) | have | T8 hardens |
| A8 | Portable mode (`portable.txt`) | have | |
| A9 | Settings, themes, DevTools (F12) | have | |

### B. Security and privacy
| | feature | status | T |
|---|---|---|---|
| B1 | Lock screen: PIN or passphrase, lockout delays | core | **T2** |
| B2 | All personal data encrypted at rest (tabs, history, bookmarks, downloads, settings) | core | **T5** |
| B3 | Wipe working data (cache, local storage) from the PC on lock and exit | old | **T5** |
| B4 | Saved logins kept encrypted and restored on unlock (shared jar + one per isolated session) | part | **T5** |
| B5 | "Forget saved logins on exit" option | new | T5 |
| B6 | Auto-lock after idle (Windows idle timer) | old | **T7** |
| B7 | Per-page secret on the three `content_*` commands | new | **T8** |
| B8 | Navigation rules: refuse `file:` `data:` `javascript:` etc. | core | T8 |
| B9 | Network-level tracker blocking (not just script patches) | new | T8 |
| B10 | Site permission prompts: camera, mic, location, notifications, clipboard, autoplay | new | **T8** |
| B11 | Local storage / IndexedDB persisted as encrypted snapshots | new | **T10** |
| B12 | Code signing | new | T11 |

### C. Sessions and workspace
| | feature | status | T |
|---|---|---|---|
| C1 | Shared tabs (one profile) | partial | T6 |
| C2 | Isolated sessions as toolbar chips, each its own profile | part | **T6 + T3** |
| C3 | Toggle panes, drag-resizable, no presets | new | **T3** |
| C4 | Address bar opens a new tab | new | T3 |
| C5 | Workspace restored after lock or restart (tabs, panes, widths) | core | T6 |
| C6 | Plain links open as tabs; sign-in popups stay popups | new | T8 |
| C7 | Broadcast prompt across the open panes | have | T3 adapts |

### D. Chrome-like
| | feature | status | T |
|---|---|---|---|
| D1 | Find in page (Ctrl+F) | new | T9 |
| D2 | Zoom per site (Ctrl +, -, 0) | new | T9 |
| D3 | Print and save as PDF | new | T9 |
| D4 | Reopen closed tab (Ctrl+Shift+T) | new | T9 |
| D5 | Tab menu: pin, mute, duplicate, close others | new | T9 |
| D6 | Security indicators: padlock, "Not secure", certificate warning page | new | T9 |
| D7 | Clear browsing data (time range) and Site data viewer | new | T10 |
| D8 | Startup page choice, bookmark folders and bar, import from Chrome/Edge | new | T9 |
| D9 | Private tab (isolated, records nothing, wiped on close) | new | T9 |

### E. Reliability and performance
| | feature | status | T |
|---|---|---|---|
| E1 | Page crash recovery | new | **T7** |
| E2 | Diagnostics: log file, "Copy diagnostics" | old | T7 |
| E3 | Hidden sessions use less memory, then suspend | old | **T7** |
| E4 | Stuck-page error panel and retry | old | T7 |
| E5 | Drive-removed / save-failed banner | old | T7 |
| E6 | Single instance per data folder; window position remembered (monitor-safe) | old | T7 |

### F. Quality and distribution
| | feature | status | T |
|---|---|---|---|
| F1 | CI gates (format, clippy, tests, version + contract guards) | have | |
| F2 | UI behaviour tests in CI | new | **T4** |
| F3 | Unit tests for the browser shell's Rust | new | T4 |
| F4 | Windows smoke test in CI (launch, window appears, no crash) | new | T4 |
| F5 | Test-build artifact on every push | have | |
| F6 | Installer, release workflow | have | T11 polishes |
| F7 | Auto-update; winget / Scoop | new | T11 |

### G. Parked (need a product decision first)
API key vault, notes and snippets, terminal, local model endpoints (the "developer station" ideas) · layout model B
(takeover) · macOS and Linux · Chrome extensions · built-in password manager · sync. See `threads/T12-parked.md`.

## 4. Threads

| thread | name | phase | depends on | size |
|---|---|---|---|---|
| **T2** | Lock and auth | A | seam from Phase 0 | M |
| **T3** | Sessions UI: chips, panes, address bar | A | CONTRACT (mock) | L |
| **T4** | Tests and CI | A | none | M |
| **T5** | Encrypted storage | B | T2 | L |
| **T6** | Workspace backend and isolation | B | T3 contract, T5 | L |
| **T7** | Power and resilience | B | T5, T6 | M |
| **T8** | Page hardening and permissions | C | T6 | L |
| **T9** | Chrome-like features | C | T3, T6 | L |
| **T10** | Site data and local storage | C | T5, T6 | M |
| **T11** | Release and distribution | C (can start earlier) | none | S |
| T12 | Parked ideas | none | decisions | n/a |

## 5. Phases and merge order

```
Phase 0  integrator prepares seams              (no thread starts before this)
Phase A  T2  T3  T4            run in parallel  → merge order: T4, T2, T3
Phase B  T5 → T6 → T7                            → T5 and T6 can overlap once T5's API is merged
Phase C  T8  T9  T10  T11      run in parallel  → merge order: T8, T10, T9, T11
```

After **every** merge: gates run, a portable test build is made, and you test it before the next merge. Never
more than four threads are active at once.

## 6. Phase 0: what I prepare before any thread starts

1. **Reference code.** Put my earlier shell (suspend, idle lock, watchdog, workspace, encrypted persistence, tests)
   under `reference/legacy-shell/` (not compiled) so T5, T6, T7 can port from it instead of starting blank.
2. **Registration points.** Mark clearly delimited sections in `lib.rs`, `build.rs`, `capabilities/ui.json` and
   split `SettingsPage.tsx` into section files with an index, so threads add lines instead of editing the same code.
3. **`CONTRACT.md` is final** and the **mock backend** in `src/lib/tauri.ts` implements every new command and
   event, so UI threads can build and test in a browser with no Rust.
4. **`scripts/check-bundle.mjs`**: given a delivery zip and a thread id, fails if it touches a file that thread
   does not own. This makes ownership mechanical, not a promise.
5. A **Windows-only note**: threads without Windows cannot compile Windows code. Such code is marked
   `// WINDOWS-ONLY` and CI is its first compile.

## 7. Black screen: closed

The random black screen on Windows 10 was a problem with the test machine, not Threadix. There is no stability thread
(so thread numbers start at T2). Crash recovery and diagnostics moved to T7.

## 8. Decisions (approved)

1. Contract approved.
2. App identifier stays `app.threadix.browser`.
3. Address-bar tabs are shared; sessions are isolated, grouped in profiles, shown instead of the tab page, never beside it.
4. Auto-lock after 30 minutes idle.
5. Weather and place search ask once before the first call.
6. First threads: T2, T3, T4. Merge order: T4, T2, T3.

When merging T2 and T3, the integrator updates `tests/ui_behaviour.py` for the lock screen and the new layout.

## 9. Risks

- **UI threads are blind to Rust and vice versa**: mitigated by the contract plus the mock, and by my integration test
  after every merge.
- **Two threads editing one file**: mitigated by ownership, registration sections and `check-bundle.mjs`.
- **Windows-only code nobody can compile locally**: CI is the check; keep that code small and isolated.
- **Scope creep**: anything not in a thread file goes to "Contract requests" in the HANDOFF and I decide.
