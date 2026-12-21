# radio-group

2026-12-21. Compared the Vega registry pair and manually merged the Base UI primitive changes into the customized wrapper.

## Changed

Changed `ui/src/shared/ui/radio-group.tsx:1` to use RadioGroup with Radio.Root and Radio.Indicator. The radio items render native buttons so labels and disabled controls retain their semantics.

The component scan found no Radix imports or icon placeholders.

## Left alone

Setup profiles and custom-node source controls already use string values and compatible callbacks.

## Behavior changes

The change callback now also receives event details.

## Verify by hand

Move through setup profiles with the arrow keys, checking that disabled profiles stay unavailable. Click the Git label in the custom node installation dialog.
