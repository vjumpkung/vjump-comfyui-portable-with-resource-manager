# tooltip

2026-12-21 · Vega golden pair, manual merge. Migrated the shared tooltip and theme trigger.

## Changed

- `ui/src/shared/ui/tooltip.tsx` uses the Base UI provider, positioner, popup and arrow. Placement props reach the positioner. The project keeps its zero opening delay, color tokens and reduced motion styles.
- `ui/src/app/shell/theme-toggle.tsx:39` composes the theme button through the trigger render prop to keep one interactive element.
- Scanned both files for Radix imports, icon placeholders and legacy composition props. No matches remain.

## Left alone

The app and setup wizard tests use the default provider without delay overrides. Theme persistence and Sonner notifications are unrelated to the tooltip.

## Behavior changes

The Vega Base UI positioner offsets the popup by four pixels to leave room for the arrow.

## Verify by hand

1. Hover the theme button, then focus it with Tab. Check that the localized tooltip opens immediately and its arrow points to the button.
2. Press Escape to dismiss the tooltip. Activate the theme button once and confirm the theme toggles once.
