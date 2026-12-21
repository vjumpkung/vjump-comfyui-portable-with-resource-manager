# Base UI migration

2026-12-21 · Migrated all 12 shared Radix wrappers on main.

## Dependencies and configuration

Switched `ui/components.json` to `base-vega`. Added `@base-ui/react` 1.10.0 and removed `radix-ui` from `ui/package.json`. Regenerated `ui/pnpm-lock.yaml` with pnpm 10.24.0. Sonner remains unchanged.

## Consumer review

Updated dialog focus, theme tooltip composition, paused download progress styling, setup and gallery selection, and package actions. The shared select supplies translated labels and maps the empty placeholder to null. Updated interaction tests and the splash test comment. A source and dependency scan found no Radix imports, registry icon placeholders or remaining asChild props.

See the individual component reports for keyboard checks and behavior changes. In particular, toggle groups expose pressed buttons and use arrays. Button defaults to a non-submitting button.

## Verification

The baseline and final Windows runs of `node scripts/check-all.mjs` passed all 13 checks, including 355 UI tests, the production UI build, desktop build and coverage gates. Verification covered the integrated UI. Linux was not run.

Headless Chrome measured the popup and trigger at matching widths of 786, 310 and 162 pixels. Simulated custom-node dialogs fit 960 × 600 and 944 × 505 viewports, including 130-node batches with errors. No live installation was used.

0 wrappers remain on Radix.
