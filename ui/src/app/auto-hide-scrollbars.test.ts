// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { installAutoHideScrollbars } from './auto-hide-scrollbars'

let uninstall: () => void

beforeEach(() => {
  vi.useFakeTimers()
  uninstall = installAutoHideScrollbars()
})

afterEach(() => {
  uninstall()
  vi.useRealTimers()
  document.body.replaceChildren()
})

it('shows only the scrolling area and resets its idle delay independently', () => {
  const panel = document.createElement('main')
  const list = document.createElement('ul')
  panel.append(list)
  document.body.append(panel)

  list.dispatchEvent(new Event('mouseover'))
  expect(list.hasAttribute('data-scrolling')).toBe(false)
  list.dispatchEvent(new Event('scroll'))
  expect(list.hasAttribute('data-scrolling')).toBe(true)
  expect(panel.hasAttribute('data-scrolling')).toBe(false)

  panel.dispatchEvent(new Event('scroll'))
  vi.advanceTimersByTime(300)
  list.dispatchEvent(new Event('scroll'))
  vi.advanceTimersByTime(300)
  expect(panel.hasAttribute('data-scrolling')).toBe(false)
  expect(list.hasAttribute('data-scrolling')).toBe(true)
  vi.advanceTimersByTime(200)
  expect(list.hasAttribute('data-scrolling')).toBe(false)
})

it('handles page scrolling and clears pending work on unmount', () => {
  document.dispatchEvent(new Event('scroll'))
  expect(document.documentElement.hasAttribute('data-scrolling')).toBe(true)
  uninstall()
  expect(vi.getTimerCount()).toBe(0)
  document.dispatchEvent(new Event('scroll'))
  expect(document.documentElement.hasAttribute('data-scrolling')).toBe(false)
})
