# checkbox

2026-12-21. Compared the Vega registry pair and manually merged the Base UI primitive changes into the customized wrapper.

## Changed

Replaced the primitive import in `ui/src/shared/ui/checkbox.tsx:3`. The root renders a native button so labels, disabled states and check marks keep working.

The component scan found no Radix imports or icon placeholders.

## Left alone

Existing checkbox consumers already pass boolean values. No indeterminate values were found.

## Behavior changes

Base UI passes a boolean and event details to the change handler. Indeterminate state uses a separate prop.

## Verify by hand

Click the label of an enabled setup option. Press Space twice and confirm its checked state returns to the original. Try a disabled option.
