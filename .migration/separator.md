# separator

2026-12-21 · Manual merge of the Vega registry pair · Migrated with local styling preserved.

## Changed

`ui/src/shared/ui/separator.tsx:4` Replaced the Radix root with Base UI Separator. Retained the existing orientation styles.

The scan of these files found no Radix imports or registry icon placeholders.

## Left alone

The field and credentials panel use default horizontal rules and need no prop changes.

## Behavior changes

Rules now have the separator role. The previous decorative default is gone.

## Verify by hand

Check the horizontal lines between credentials in Settings and inspect the separator role in the accessibility tree.
