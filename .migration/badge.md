# badge

2026-12-21 · Manual merge of the Vega registry pair · Migrated with local styling preserved.

## Changed

`ui/src/shared/ui/badge.tsx:28` Replaced the slot with Base UI useRender and mergeProps. Preserved the local variants and span default.

The scan of these files found no Radix imports or registry icon placeholders.

## Left alone

No consumer passed asChild. Existing status chips continue to supply their own icons and text.

## Behavior changes

Composition uses render in place of asChild.

## Verify by hand

Open Custom nodes and inspect the colors and icon alignment of the status chips.
