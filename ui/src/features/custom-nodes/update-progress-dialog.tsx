import { Check, CircleX, LoaderCircle } from 'lucide-react'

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
import { NodeProgressTable } from './node-progress-table'
import type { FinishedCommit } from './use-node-actions'

/** What a finished update shows in place of the running state. */
export interface UpdateProgressResult {
  tone: 'success' | 'failure'
  cancelled?: boolean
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
    cancelled: failure.kind === 'cancelled',
    title: translate(
      failure.kind === 'cancelled'
        ? 'customNodes.updateProgress.cancelled'
        : 'customNodes.updateProgress.failed',
      { name },
    ),
    message: `${nodeText(failure.message)} ${translate('customNodes.updateProgress.nextStep')}`,
  }
}

export function UpdateProgressDialog({
  title,
  description,
  nodes,
  preparing = false,
  cancelRequested,
  onCancel,
  result,
  onClose,
}: {
  title: string
  description: string
  nodes: readonly { id: string; name: string }[]
  preparing?: boolean
  cancelRequested: boolean
  onCancel: () => void
  result?: UpdateProgressResult | null
  onClose?: () => void
}) {
  const { t } = useTranslation()
  const status = result
    ? t(
        result.tone === 'success'
          ? 'common.completed'
          : result.cancelled
            ? 'common.cancelled'
            : 'common.failed',
      )
    : t(preparing ? 'customNodes.batch.status.preparing' : 'customNodes.batch.status.applying')
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && result) onClose?.()
      }}
    >
      <DialogContent
        className="gap-4 sm:max-w-2xl"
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
            <DialogTitle className="truncate" title={result?.title ?? title}>
              {result?.title ?? title}
            </DialogTitle>
            <DialogDescription
              role="status"
              className="line-clamp-4 [overflow-wrap:anywhere]"
              title={result?.message}
            >
              {result
                ? result.message
                : cancelRequested
                  ? t('customNodes.cancelRequested')
                  : description}
            </DialogDescription>
          </div>
        </div>
        <NodeProgressTable rows={nodes.map(({ id, name }) => ({ id, name, status }))} />
        <DialogFooter>
          {/* The keys remount the button: React applies autoFocus only to a newly mounted element. */}
          {result ? (
            <Button key="close" autoFocus onClick={onClose}>
              {t('common.close')}
            </Button>
          ) : (
            <Button key="cancel" variant="outline" disabled={cancelRequested} onClick={onCancel}>
              {t(preparing ? 'customNodes.cancelPreparation' : 'customNodes.review.requestCancel')}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
