// @vitest-environment jsdom
import { cleanup, configure, fireEvent, render, screen, waitFor } from '@testing-library/react'
import type { ComponentProps } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  UpdateProgressDialog,
  updateResult,
  type UpdateProgressResult,
} from './update-progress-dialog'
import type { FinishedCommit } from './use-node-actions'
configure({ asyncUtilTimeout: 5000 })

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

type Props = ComponentProps<typeof UpdateProgressDialog>

function mount(overrides: Partial<Props> = {}) {
  const onCancel = vi.fn()
  const onClose = vi.fn()
  const props: Props = {
    title: 'Updating Pack',
    description: 'Applying the update.',
    nodes: [{ id: 'pack', name: 'Pack' }],
    cancelRequested: false,
    onCancel,
    onClose,
    ...overrides,
  }
  const view = render(<UpdateProgressDialog {...props} />)
  /** Rerenders the same dialog, the way the page switches it from running to finished. */
  const update = (next: Partial<Props>) =>
    view.rerender(<UpdateProgressDialog {...props} {...next} />)
  return { onCancel, onClose, update, ...view }
}

const failedCommit = (kind: 'dependencies' | 'cancelled', message: string): FinishedCommit => ({
  kind: 'update',
  name: 'Pack',
  cleanupPending: false,
  failure: {
    code: kind === 'cancelled' ? 'cancelled' : 'node_dependencies_failed',
    message,
    kind,
    context: { kind: 'apply', name: 'Pack' },
    nodeId: null,
    retry: null,
    prepare: null,
  },
})

describe('updateResult', () => {
  const succeeded: FinishedCommit = {
    kind: 'update',
    name: 'Pack',
    failure: null,
    cleanupPending: false,
  }

  it('reports a success', () => {
    expect(updateResult(succeeded)).toEqual({
      tone: 'success',
      title: 'Updated Pack',
      message: 'The update was applied and verified.',
    })
  })

  it('reports the pending cleanup of a retained backup instead of the plain success', () => {
    const result = updateResult({ ...succeeded, cleanupPending: true })
    expect(result.tone).toBe('success')
    expect(result.title).toBe('Updated Pack')
    expect(result.message).toMatch(/retained backup could not be moved/)
  })

  it('reports a failure and points to the next step', () => {
    expect(
      updateResult(failedCommit('dependencies', 'Installing the dependencies failed.')),
    ).toEqual({
      tone: 'failure',
      cancelled: false,
      title: 'Update failed: Pack',
      message: 'Installing the dependencies failed. Close this dialog to see what to do next.',
    })
  })

  it('titles a cancellation separately from a failure', () => {
    const result = updateResult(failedCommit('cancelled', 'The operation was cancelled.'))
    expect(result.tone).toBe('failure')
    expect(result.title).toBe('Update cancelled: Pack')
    expect(result.message).toBe(
      'The operation was cancelled. Close this dialog to see what to do next.',
    )
  })
})

const finished: UpdateProgressResult = {
  tone: 'success',
  title: 'Updated Pack',
  message: 'The update was applied and verified.',
}

describe('UpdateProgressDialog', () => {
  it('shows the node and status without a log pane', () => {
    mount()
    const dialog = screen.getByRole('dialog', { name: 'Updating Pack' })
    expect(dialog.className).not.toContain('overflow-y-auto')
    expect(screen.getByRole('status').textContent).toBe('Applying the update.')
    expect(screen.getByRole('rowheader').textContent).toBe('Pack')
    expect(screen.getByRole('cell').textContent).toBe('Applying')
  })

  it('takes the focus itself instead of the cancel button', async () => {
    mount()
    const dialog = screen.getByRole('dialog')
    await waitFor(() => expect(document.activeElement).toBe(dialog))
  })

  it('cannot be dismissed with Escape while the update runs', () => {
    const { onClose } = mount()
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' })
    expect(screen.getByRole('dialog')).toBeTruthy()
    expect(onClose).not.toHaveBeenCalled()
    expect(screen.queryByRole('button', { name: 'Close' })).toBeNull()
  })

  it('shows the result in place of the running state and moves the focus to Close', async () => {
    const { update } = mount()
    expect(screen.getByRole('button', { name: 'Request cancellation' })).toBeTruthy()
    update({ result: finished })
    const dialog = screen.getByRole('dialog', { name: 'Updated Pack' })
    expect(screen.getByRole('status').textContent).toBe('The update was applied and verified.')
    expect(screen.queryByRole('button', { name: 'Request cancellation' })).toBeNull()
    expect(screen.getAllByRole('button', { name: 'Close' })).toHaveLength(1)
    expect(screen.getByRole('cell').textContent).toBe('Completed')
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close' })),
    )
    expect(dialog.contains(document.activeElement)).toBe(true)
  })

  it('closes from the Close button once finished', () => {
    const { onClose } = mount({ result: finished })
    fireEvent.click(screen.getByRole('button', { name: 'Close' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('closes with Escape once finished', () => {
    const { onClose } = mount({ result: finished })
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' })
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('shows a failed result with its message', () => {
    mount({
      result: updateResult(failedCommit('dependencies', 'Installing the dependencies failed.')),
    })
    expect(screen.getByRole('dialog', { name: 'Update failed: Pack' })).toBeTruthy()
    expect(screen.getByRole('status').textContent).toContain('Installing the dependencies failed.')
    expect(screen.getByRole('status').textContent).toContain('Close this dialog')
  })

  it('requests cancellation from the button', () => {
    const { onCancel } = mount()
    fireEvent.click(screen.getByRole('button', { name: 'Request cancellation' }))
    expect(onCancel).toHaveBeenCalledTimes(1)
  })

  it('disables the button and reports the request once cancellation was requested', () => {
    mount({ cancelRequested: true })
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Request cancellation' }).disabled,
    ).toBe(true)
    expect(screen.getByRole('status').textContent).toBe(
      'Cancellation requested. Waiting for the operation to stop.',
    )
  })
})
