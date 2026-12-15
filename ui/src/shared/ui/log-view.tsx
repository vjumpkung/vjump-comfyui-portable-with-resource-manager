import { useTranslation } from '@/shared/i18n'
import { useEffect, useRef } from 'react'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'

/** Logs arrive redacted by the backend. Strip terminal controls as well so subprocess
 * output cannot add links, change the title, or issue terminal escape commands. */
export function plainLog(line: string): string {
  return (
    line
      .replace(
        // eslint-disable-next-line no-control-regex -- terminal controls are intentionally removed
        /\x1b(?:\][^\x07\x1b]*(?:\x07|\x1b\\)|\[[0-?]*[ -/]*[@-~]|.)/g,
        '',
      )
      // eslint-disable-next-line no-control-regex -- exclude nonprinting control bytes from terminal output
      .replace(/[\x00-\x08\x0b-\x1f\x7f-\x9f]/g, '')
  )
}

function newTerminal() {
  return new Terminal({
    disableStdin: true,
    convertEol: true,
    scrollback: 1500,
    rows: 12,
    fontFamily: '"Geist Mono Variable", "Kanit", monospace',
    fontSize: 12,
    screenReaderMode: true,
    allowTransparency: true,
    theme: {
      background: '#00000000',
      foreground: '#e0e5ec',
      red: '#ff9e9e',
      green: '#a8f3b7',
      cyan: '#9ffaff',
      blue: '#9ffaff',
      yellow: '#fff89c',
      cursor: '#ff9fed',
      selectionBackground: '#ff9fed55',
    },
  })
}

// Only add app-controlled colors after stripping subprocess control bytes.
function coloredLog(text: string): string {
  return text
    .replace(/\b(?:errors?|failed|failure|fatal|exception|traceback)\b/gi, '\x1b[31m$&\x1b[0m')
    .replace(/\b(?:warn(?:ings?)?|deprecated)\b/gi, '\x1b[33m$&\x1b[0m')
    .replace(/\b(?:success(?:ful(?:ly)?)?|completed|done|installed)\b/gi, '\x1b[32m$&\x1b[0m')
    .replace(/\binfo\b|\b\d{1,3}(?:\.\d+)?%/gi, '\x1b[36m$&\x1b[0m')
}

function useTerminal<T>() {
  const previousRef = useRef<T | null>(null)
  const host = useRef<HTMLDivElement>(null)
  const terminal = useRef<Terminal | null>(null)
  useEffect(() => {
    if (!host.current) return
    const term = newTerminal()
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.open(host.current)
    terminal.current = term
    const observer = new ResizeObserver(() => {
      if (host.current?.clientWidth) fit.fit()
    })
    observer.observe(host.current)
    return () => {
      observer.disconnect()
      previousRef.current = null
      terminal.current = null
      term.dispose()
    }
  }, [])
  return { host, terminal, previousRef }
}

// Custom-node status reports a rolling tail without an absolute line count.
function tailOverlap(before: string[], after: string[]): number {
  for (let size = Math.min(before.length, after.length); size > 0; size--) {
    let index = 0
    while (index < size && before[before.length - size + index] === after[index]) index++
    if (index === size) return size
  }
  return 0
}

export function LogView({ lines, total }: { lines: string[]; total?: number }) {
  const { t } = useTranslation()
  const { host, terminal, previousRef } = useTerminal<{ lines: string[]; total: number }>()
  useEffect(() => {
    const term = terminal.current
    if (!term) return
    const last = previousRef.current
    const overlap = !last
      ? 0
      : total === undefined
        ? tailOverlap(last.lines, lines)
        : lines.length - (total - last.total)
    previousRef.current = { lines, total: total ?? lines.length }
    if (overlap === lines.length && lines.length > 0) return
    const append = overlap > 0 && overlap <= lines.length
    // Queue any reset with its replacement to preserve xterm write order.
    const prefix = append ? '\r\n' : last?.lines.length ? '\x1bc' : ''
    const next = append ? lines.slice(overlap) : lines
    if (prefix || next.length) term.write(prefix + coloredLog(next.map(plainLog).join('\r\n')))
  }, [lines, total, previousRef, terminal])
  return (
    <div
      data-slot="log-view"
      className="h-72 min-w-0 overflow-hidden rounded-xl border border-transparent bg-code-bg p-4 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-ring dark:border-border"
    >
      <div ref={host} aria-label={t('setup.sanitizedLog')} className="h-full min-w-0" />
    </div>
  )
}

/** The runtime store sanitizes text and keeps carriage returns for progress bars.
 * Each snapshot or explicit clear mounts a new view. */
export function StreamLogView({ text, end, label }: { text: string; end: number; label: string }) {
  const { host, terminal, previousRef } = useTerminal<number>()
  useEffect(() => {
    const term = terminal.current
    if (!term) return
    const last = previousRef.current
    previousRef.current = end
    if (last === end) return
    const added = last === null ? text.length : end - last
    if (added > text.length || added < 0) {
      // A whole buffer was lost between renders.
      term.write('\x1bc' + coloredLog(text))
    } else if (added) {
      term.write(coloredLog(text.slice(-added)))
    }
  }, [text, end, previousRef, terminal])
  return (
    <div
      data-slot="log-view"
      className="h-80 min-w-0 overflow-hidden rounded-xl border border-transparent bg-code-bg p-4 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-ring dark:border-border"
    >
      <div ref={host} aria-label={label} className="h-full min-w-0" />
    </div>
  )
}
