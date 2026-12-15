// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const { open, observe, write } = vi.hoisted(() => ({
  write: vi.fn(),
  open: vi.fn(),
  observe: vi.fn(),
}))
vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    open = open
    loadAddon = vi.fn()
    write = write
    dispose = vi.fn()
  },
}))
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: class {
    fit = vi.fn()
  },
}))
import { LogView, plainLog, StreamLogView } from './log-view'

beforeEach(() => {
  vi.clearAllMocks()
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe = observe
      disconnect = vi.fn()
    },
  )
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

function expectTerminalFrame(label: string, height: string) {
  const host = screen.getByLabelText(label)
  expect(open).toHaveBeenCalledWith(host)
  expect(host.className).toBe('h-full min-w-0')
  const frame = host.parentElement!
  for (const name of [
    'border',
    'border-transparent',
    'rounded-xl',
    'bg-code-bg',
    'p-4',
    'overflow-hidden',
    height,
  ]) {
    expect(frame.classList.contains(name)).toBe(true)
  }
  expect(observe).toHaveBeenCalledWith(host)
}

it('log_view_terminal_host_has_no_frame_padding', () => {
  render(<LogView lines={['ready']} />)
  expectTerminalFrame('Sanitized setup log', 'h-72')
})

it('stream_log_view_terminal_host_has_no_frame_padding', () => {
  render(<StreamLogView text="ready" end={5} label="ComfyUI log" />)
  expectTerminalFrame('ComfyUI log', 'h-80')
})

it('appends only new stream text when the buffer rolls, including identical chunks', () => {
  const text = 'x'.repeat(256 * 1024)
  const view = render(<StreamLogView text={text} end={text.length} label="log" />)
  write.mockClear()
  view.rerender(<StreamLogView text={text} end={text.length + 2} label="log" />)
  view.rerender(<StreamLogView text={text.slice(4) + '\r10%'} end={text.length + 6} label="log" />)
  expect(write.mock.calls).toEqual([['xx'], ['\r\x1b[36m10%\x1b[0m']])
  expect(open).toHaveBeenCalledTimes(1)
})

it('appends repeated setup lines and overlapping node tails without clearing', () => {
  const view = render(<LogView lines={['a', 'a']} total={500} />)
  view.rerender(<LogView lines={['a', 'a']} total={501} />)
  expect(write.mock.calls).toEqual([['a\r\na'], ['\r\na']])
  view.unmount()
  write.mockClear()
  const node = render(<LogView lines={['a', 'b']} />)
  node.rerender(<LogView lines={['b', 'c']} />)
  node.rerender(<LogView lines={['b', 'c']} />)
  node.rerender(<LogView lines={['replacement']} />)
  expect(write.mock.calls).toEqual([['a\r\nb'], ['\r\nc'], ['\x1bcreplacement']])
})

it('colors status words after stripping untrusted escape sequences', () => {
  render(<LogView lines={['\x1b[2JERROR warning done\x1b]0;bad\x07']} />)
  expect(write).toHaveBeenCalledWith(
    '\x1b[31mERROR\x1b[0m \x1b[33mwarning\x1b[0m \x1b[32mdone\x1b[0m',
  )
})

it('removes terminal commands and controls without damaging Unicode log text', () => {
  expect(plainLog('\x1b[31mError\x1b[0m: โมเดล\r\n')).toBe('Error: โมเดล\n')
  expect(plainLog('\x1b]0;malicious title\x07package installed\x00')).toBe('package installed')
  expect(plainLog('\x1b]8;;https://untrusted.example\x1b\\click\x1b]8;;\x1b\\')).toBe('click')
})
