# toggle-group

2026-12-21. Compared the Vega registry pair and manually merged the Base UI primitive changes into the customized wrapper.

## Changed

Replaced the group and item primitives in `ui/src/shared/ui/toggle-group.tsx:1`. Forwarded orientation and retained the group spacing and variant context. Updated `ui/src/features/setup/setup-wizard.tsx:421`, `ui/src/features/environment/package-changes.tsx:91` and `ui/src/features/gallery/folder-nav.tsx:20` to pass arrays and read the first value. Updated the pressed-button assertions in `ui/src/features/setup/setup-wizard.test.tsx:151` and `ui/src/features/gallery/gallery-page.test.tsx:148`.

The component scan found no Radix imports or icon placeholders.

## Left alone

Existing guards keep one option selected when the selected button is activated again.

## Behavior changes

Single selection now exposes a group of buttons with aria-pressed. An empty selection is reported as an empty array.

## Verify by hand

Switch gallery areas twice, then activate the selected area again. Check arrow-key focus and Space selection in the setup source picker. Check that package operation buttons remain disabled during maintenance.
