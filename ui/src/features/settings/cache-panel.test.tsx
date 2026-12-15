// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { gateway } from '@/shared/ipc/gateway'
import { CachePanel } from './cache-panel'

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

it('requires confirmation and blocks cleanup during maintenance', async () => {
  const clear = vi.spyOn(gateway, 'cacheClear').mockResolvedValue(null)
  const client = new QueryClient()
  const panel = (busy: boolean) => (
    <QueryClientProvider client={client}>
      <CachePanel maintenanceBusy={busy} />
    </QueryClientProvider>
  )
  const view = render(panel(true))
  const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }))
  click('Clear caches')
  expect(screen.queryByRole('button', { name: 'Delete cached files' })).toBeNull()
  view.rerender(panel(false))
  click('Clear caches')
  click('Cancel')
  expect(clear).not.toHaveBeenCalled()
  click('Clear caches')
  click('Delete cached files')
  await screen.findByText('Caches cleared.')
  expect(clear).toHaveBeenCalledTimes(1)
})
