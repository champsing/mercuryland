---
name: verify-ui
description: Batch UI verification for this repo. Run once at the end of a UI milestone, not after every edit. Covers formatting, types, tests, and the touched pages at 390/768/1440.
---

# Verify UI

Run this only when a coherent UI segment is finished. Do **not** capture
screenshots after each small edit — batch them here.

## 1. Static gate

```sh
npx prettier --check <changed files>
npx vue-tsc --noEmit
npm test
```

Add `cargo fmt --check` / `cargo test` only when Rust files changed.

## 2. Visual gate — one batch

- Serve the frontend on **`http://localhost:5173`** (`npm run dev -- --host
  localhost --port 5173`). The backend allows that origin; `127.0.0.1:5173`
  is not in the CORS allowlist.
- Use one headless Edge session with CDP. Set device metrics through CDP;
  `--window-size=390,844` alone crops the layout instead of reflowing it.
- Capture only the pages that changed, at most these widths:
  - **390** — mobile header, tab row, no horizontal overflow.
  - **768** — tablet header, filter row, stacked/side-by-side breakpoints.
  - **1440** — desktop header, page content, full-width image.
- Delete the temp profile/screenshots when done.

## 3. Checklist

For each captured page:

- [ ] No horizontal overflow; tabs, filters, and cards fit the viewport.
- [ ] Header: title, count scope, tabs, and action cluster match the spec.
- [ ] Mobile actions are icon-only where expected; labels show at `lg`.
- [ ] List rows and last item are not hidden behind the fixed footer.
- [ ] Legend: vertical tab rail, panel at the right, keyboard navigation works.
- [ ] Diagram: text is legible at the chosen breakpoint; chips are centered.
- [ ] Statistics layout stays on its original data-first layout unless requested.
- [ ] Click the changed tabs once and confirm the panel content updates.

## 4. Note the result

Report which widths were checked and any known limitation. Do not re-capture
the same page for a later one-line copy change.
