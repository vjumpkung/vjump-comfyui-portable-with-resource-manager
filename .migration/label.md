# label

2026-12-21 · Manual merge of the Vega registry pair · Migrated with local styling preserved.

## Changed

`ui/src/shared/ui/label.tsx:4` Changed the wrapper to a native label with the existing typography and disabled styles.

The scan of these files found no Radix imports or registry icon placeholders.

## Left alone

Existing htmlFor associations remain valid. No consumer passed asChild.

## Behavior changes

Native label behavior applies on double click. The existing select-none class still prevents text selection.

## Verify by hand

Click a label in Settings and verify focus moves to the associated input.
