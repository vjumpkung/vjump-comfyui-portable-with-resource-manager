# dialog

2026-12-21 · Vega golden pair, manual merge. Migrated the shared modal and progress focus behavior.

## Changed

- `ui/src/shared/ui/dialog.tsx` uses the Base UI backdrop, popup and close controls. The close controls render the project Button and retain the localized accessible names, border, overlay and reduced motion styles.
- `ui/src/features/custom-nodes/update-progress-dialog.tsx:92` gives initial focus to the popup through a ref. This keeps the cancellation button out of the initial focus path.
- Scanned both files for Radix imports, icon placeholders and legacy composition props. No matches remain.

## Left alone

Other dialog consumers already use the shared controlled open state and compatible callbacks. The page decides whether a running operation can be dismissed.

## Behavior changes

Base UI defaults to focusing the popup on touch and the first tabbable control on keyboard or mouse activation. The progress dialog explicitly focuses the popup for all inputs.

## Verify by hand

1. Open an ordinary dialog with the keyboard. Tab through its controls, press Escape and check that focus returns.
2. Apply a node update. Confirm initial focus stays off Cancel, Escape leaves the running operation open, and Close receives focus on completion.
