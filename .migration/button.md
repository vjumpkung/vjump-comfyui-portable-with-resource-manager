# button

2026-12-21 · Manual merge of the Vega registry pair · Migrated with local styling preserved.

## Changed

`ui/src/shared/ui/button.tsx:46` Replaced the slot and native button with Base UI Button. Preserved local sizes, variants, and data attributes.

The scan of these files found no Radix imports or registry icon placeholders.

## Left alone

Existing forms explicitly set the submit type, and no Button consumer used asChild.

## Behavior changes

Button now defaults to a non-submitting button. Use render for composition.

## Verify by hand

Tab to Save in launch options and press Enter. Confirm that disabled actions cannot be clicked.
