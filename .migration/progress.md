# progress

2026-12-21 · Manual merge of the Vega registry pair · Migrated with local styling preserved.

## Changed

`ui/src/shared/ui/progress.tsx:4` Added the Base UI Track and let Indicator calculate its width. Preserved the rounded track and secondary fill.

`ui/src/features/downloads/queue-table.tsx:120` targets the nested indicator so a paused job colors only its completed portion.

The scan of these files found no Radix imports or registry icon placeholders.

## Left alone

Setup and update progress already supply numeric values. No changes to download state or calculations were needed.

## Behavior changes

Base UI sets the fill width directly and supplies its own progress accessibility attributes.

## Verify by hand

Inspect a partially complete download, pause it, and verify that only the fill changes color. Check that a completed bar reaches the right edge.
