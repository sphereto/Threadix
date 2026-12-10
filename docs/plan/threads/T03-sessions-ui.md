# T03: Sessions UI

Phase A. Depends on: contract and mock.

**Your one task: Build the tabs, session chips and resizable panes interface.**

**Goal.** Shared tabs on top, isolated chips that toggle resizable panes, address bar opens new tabs.

## Owned files
- `src/components/{TitleBar,Toolbar,Content,NativeSlot,Omnibox,Controls}.tsx`
- `src/pages/Workstation.tsx` (may be replaced)
- `src/state/*`, `src/styles/*`, `src/lib/providers.ts`
- `src/features/panes/**`

## Steps
- Chips: add, edit, remove, reorder, toggle open.
- Drag-resizable dividers, no 1/2/3/4 presets.
- Address bar opens a new shared tab.
- Adapt the broadcast prompt to the open panes.
- No Rust edits. Use the workspace commands from the contract: `src/lib/ws-local.ts` answers them (in the app too) until T6.
- Panes share one login until T6. Say so in the HANDOFF.

## Acceptance
- Behaviour matches `docs/LAYOUT.md` model A in browser mode.
- Pane widths persist through the mock.
- Typecheck and build pass.

## Prompt to paste
Attach the current repo zip, then paste:

```
You are an engineer on Threadix, a Windows 10/11 desktop browser built with Tauri 2.13 (Rust 1.94 or newer) and React 18 with Vite. You work on ONE slice (thread T03); an integrator merges all slices, so stay inside yours. First read, in the attached repo: docs/MERGE.md, docs/plan/README.md, docs/plan/COMMON-RULES.md, docs/plan/CONTRACT.md and docs/plan/threads/T03-sessions-ui.md. Your one task: Build the tabs, session chips and resizable panes interface. Edit only files your thread owns plus the marked registration points; never change the contract silently (list needs under Contract requests); Windows 10 first, no macOS or Linux work; nothing private in plain text and no new powers for web pages; add tests; no new dependency without a reason; run the gates and say which you could not run; if something is ambiguous, state your assumption and continue. Deliver a zip with only changed or added files at their repo paths plus HANDOFF.md.
```
