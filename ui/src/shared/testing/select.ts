import { fireEvent, screen } from '@testing-library/react'

/** Opens a Select the way a keyboard user does. */
export function openSelect(trigger: HTMLElement) {
  fireEvent.keyDown(trigger, { key: 'ArrowDown' })
}

/** Opens the select and picks the option with the given accessible name. */
export async function chooseOption(trigger: HTMLElement, name: string | RegExp) {
  openSelect(trigger)
  const option = await screen.findByRole('option', { name })
  fireEvent.pointerDown(option, { pointerType: 'mouse' })
  fireEvent.click(option)
}
