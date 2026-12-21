import { Check, CircleX, LoaderCircle } from 'lucide-react'
import { lazy, Suspense, useMemo, type ReactNode } from 'react'

import { t as translate, useTranslation } from '@/shared/i18n'
import { Button } from '@/shared/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from '@/shared/ui/dialog'

import { nodeText } from './model'
import type { FinishedCommit } from './use-node-actions'
import type { NodeLogEntry } from './use-nodes'

const LogView = lazy(() =>
  import('@/shared/ui/log-view').then((module) => ({ default: module.LogView })),
)

/** Lines logged after `since`, the newest entry when Apply was pressed. Node operations are
 * serialized and the review modal blocks other actions, so every later line belongs to this
 * update. A marker evicted from the capped buffer means every remaining line is newer. */
export function linesSince(logs: readonly NodeLogEntry[], since: NodeLogEntry | null): string[] {
  return logs.slice(since === null ? 0 : logs.indexOf(since) + 1).map((entry) => entry.line)
}

/** What a finished update shows in place of the running state. */
export interface UpdateProgressResult {
  tone: 'success' | 'failure'
  title: string
  message: string
}

export function updateResult(finished: FinishedCommit): UpdateProgressResult {
  const { name, failure } = finished
  if (failure === null) {
    return {
      tone: 'success',
      title: translate('customNodes.updateProgress.succeeded', { name }),
      message: finished.cleanupPending
        ? translate('customNodes.cleanupHint')
        : translate('customNodes.updateProgress.succeededHint'),
    }
  }
  return {
    tone: 'failure',
    title: translate(
      failure.kind === 'cancelled'
        ? 'customNodes.updateProgress.cancelled'
        : 'customNodes.updateProgress.failed',
      { name },
    ),
    message: `${nodeText(failure.message)} ${translate('customNodes.updateProgress.nextStep')}`,
  }
}

/** The log viewer loads on demand: it pulls in the terminal emulator. */
export function UpdateLog({ lines }: { lines: string[] }) {
  const { t } = useTranslation()
  return (
    <Suspense
      fallback={
        <p className="text-sm text-muted-foreground">{t('customNodes.operation.loadingLog')}</p>
      }
    >
      <LogView lines={lines} />
    </Suspense>
  )
}

/**
 * A blocking progress dialog stacked on top of the still-mounted review while an update is
 * applied. It cannot be dismissed while running. With a `result` it stays open to show the
 * outcome and the log until the user closes it.
 */
export function UpdateProgressDialog({
  title,
  description,
  logs,
  since,
  cancelRequested,
  onCancel,
  result,
  onClose,
  children,
}: {
  title: string
  description: string
  logs: readonly NodeLogEntry[]
  since: NodeLogEntry | null
  cancelRequested: boolean
  onCancel: () => void
  result?: UpdateProgressResult | null
  onClose?: () => void
  children?: ReactNode
}) {
  const { t } = useTranslation()
  const lines = useMemo(() => linesSince(logs, since), [logs, since])
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && result) onClose?.()
      }}
    >
      <DialogContent
        className="max-h-[85vh] overflow-y-auto sm:max-w-3xl"
        showCloseButton={false}
        onOpenAutoFocus={(event) => {
          // Keep focus off the cancel button so a stray key press cannot request it.
          event.preventDefault()
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus()
        }}
      >
        <div className="flex min-w-0 items-start gap-3">
          {result?.tone === 'success' ? (
            <Check className="mt-1 size-5 shrink-0 text-primary" aria-hidden="true" />
          ) : result ? (
            <CircleX className="mt-1 size-5 shrink-0 text-destructive-ink" aria-hidden="true" />
          ) : (
            <LoaderCircle
              className="mt-1 size-5 shrink-0 text-primary motion-safe:animate-spin"
              aria-hidden="true"
            />
          )}
          <div className="min-w-0 space-y-2">
            <DialogTitle className="[overflow-wrap:anywhere]">{result?.title ?? title}</DialogTitle>
            <DialogDescription role="status">
              {result
                ? result.message
                : cancelRequested
                  ? t('customNodes.cancelRequested')
                  : description}
            </DialogDescription>
          </div>
        </div>
        {children}
        {lines.length > 0 ? (
          <UpdateLog lines={lines} />
        ) : result ? null : (
          <p className="text-sm text-muted-foreground">{t('customNodes.updateProgress.waiting')}</p>
        )}
        <DialogFooter>
          {/* The keys remount the button: React applies autoFocus only to a newly mounted element. */}
          {result ? (
            <Button key="close" autoFocus onClick={onClose}>
              {t('common.close')}
            </Button>
          ) : (
            <Button key="cancel" variant="outline" disabled={cancelRequested} onClick={onCancel}>
              {t('customNodes.review.requestCancel')}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
