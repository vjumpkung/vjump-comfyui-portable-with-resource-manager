# select

2026-12-21 · Manual merge of the Vega registry pair. Migrated the shared select and verified trigger alignment.

## Changed

- `ui/src/shared/ui/select.tsx:88` sizes the popup border box to the anchor width. The list fits inside the padding. Long option labels wrap.
- `ui/src/shared/ui/options-select.tsx:39` supplies translated labels and maps the empty selection to null.
- `ui/src/shared/testing/select.ts:11` simulates pointer-down before clicking an option. Updated the browser shim comment in `ui/src/shared/testing/dom-polyfills.ts`.
- `ui/src/app/App.test.tsx:248` waits for the localized selector after language synchronization.

The scan of these files found no Radix imports or icon placeholders.

## Left alone

Existing callers continue to pass string values and localized labels. Native select elements retain their browser behavior.

## Behavior changes

Base UI can report null. The shared options wrapper forwards only valid selections. Mouse selection starts on pointer-down.

## Verify by hand

Open Attention backend. Check both edges against the trigger and use arrow keys, typeahead and Enter to choose a value. Reopen and press Escape. Check the language selector shows the translated name.
