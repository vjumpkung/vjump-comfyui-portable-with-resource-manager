# toggle

2026-12-21. Compared the Vega registry pair and manually merged the Base UI primitive changes into the customized wrapper.

## Changed

Updated `ui/src/shared/ui/toggle.tsx:3` to render the callable Toggle primitive and style its pressed state with `data-pressed`.

The component scan found no Radix imports or icon placeholders.

## Left alone

The original size, outline and color variants remain in place. No standalone toggle consumers were found.

## Behavior changes

Pressed state is exposed through the presence of `data-pressed` and the value of `aria-pressed`.

## Verify by hand

Switch gallery areas and check that the selected button retains its fill during hover and focus.
