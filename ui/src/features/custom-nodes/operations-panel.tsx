import { Dialog, DialogContent, DialogTitle } from '@/shared/ui/dialog'
import { LoaderCircle, RefreshCw, TriangleAlert } from 'lucide-react'
import { lazy, Suspense } from 'react'

import { t as translate, useTranslation } from '@/shared/i18n'
import type { OperationDto } from '@/shared/ipc/gateway'
import { errorMessage } from '@/shared/lib/display'
import { Alert, AlertDescription, AlertTitle } from '@/shared/ui/alert'
import { Button } from '@/shared/ui/button'

import { trashName } from './model'
import { Chip, PhaseChip } from './status-chips'
import { useNodeOperation, type NodeLogEntry } from './use-nodes'

const LogView = lazy(() =>
  import('@/shared/ui/log-view').then((module) => ({ default: module.LogView })),
)

export const KIND_LABEL = {
  install: 'common.install',
  update: 'common.update',
  retry_dependencies: 'customNodes.retryDependencies',
  enable: 'common.enable',
  disable: 'common.disable',
  uninstall: 'common.uninstall',
} as const satisfies Record<
  OperationDto['kind'],
  keyof typeof import('@/shared/i18n/translations.json').en
>

/** An authoritative `logTail` replaces the live buffer: the two overlap and are never merged. */
export function operationLines(
  status: OperationDto | undefined,
  logs: readonly NodeLogEntry[],
  operationId: string,
): string[] {
  if (status) return status.logTail
  return logs.filter((entry) => entry.operationId === operationId).map((entry) => entry.line)
}

function phaseNote(operation: OperationDto): string | null {
  if (operation.phase === 'cleanup_pending') {
    return translate('customNodes.operation.cleanupHint', { trash: trashName() })
  }
  if (operation.phase === 'verified') return translate('customNodes.operation.verifiedCleanup')
  return null
}

function OperationDetail({
  operationId,
  logs,
}: {
  operationId: string
  logs: readonly NodeLogEntry[]
}) {
  const { t } = useTranslation()
  const status = useNodeOperation(operationId)
  const lines = operationLines(status.data, logs, operationId)
  const operation = status.data
  return (
    <DialogContent
      className="max-h-[85vh] overflow-y-auto sm:max-w-3xl"
      aria-describedby={undefined}
    >
      <DialogTitle className="pr-8">{t('customNodes.operation.selected')}</DialogTitle>
      {status.isPending && (
        <p role="status" className="text-sm text-muted-foreground">
          {t('customNodes.operation.loading')}
        </p>
      )}
      {status.isError && (
        <p role="alert" className="text-sm text-destructive-ink">
          {errorMessage(status.error)}
        </p>
      )}
      {operation && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-semibold">{operation.nodeName}</span>
          <span className="text-xs text-muted-foreground">{t(KIND_LABEL[operation.kind])}</span>
          <PhaseChip phase={operation.phase} />
        </div>
      )}
      {operation?.failure && (
        <p className="text-sm [overflow-wrap:anywhere] break-words text-destructive-ink">
          {operation.failure}
        </p>
      )}
      {lines.length > 0 ? (
        <Suspense
          fallback={
            <p className="text-sm text-muted-foreground">{t('customNodes.operation.loadingLog')}</p>
          }
        >
          <LogView key={operationId} lines={lines} />
        </Suspense>
      ) : status.isSuccess ? (
        <p className="text-sm text-muted-foreground">{t('customNodes.operation.noLogs')}</p>
      ) : null}
    </DialogContent>
  )
}

function OperationRow({
  operation,
  onSelect,
  onKeepFiles,
  disabled,
}: {
  operation: OperationDto
  onSelect: () => void
  onKeepFiles?: () => void
  disabled: boolean
}) {
  const { t } = useTranslation()
  const note = phaseNote(operation)
  return (
    <li className="flex flex-col gap-1 rounded-lg border p-3">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 font-medium [overflow-wrap:anywhere] break-words">
          {operation.nodeName}
        </span>
        <span className="text-xs text-muted-foreground">{t(KIND_LABEL[operation.kind])}</span>
        <PhaseChip phase={operation.phase} />
        {operation.blocksStart && (
          <Chip icon={TriangleAlert} variant="accent">
            {t('customNodes.operation.blocksStart')}
          </Chip>
        )}
        {operation.blocksStart && onKeepFiles && (
          <Button
            variant="outline"
            size="sm"
            disabled={disabled}
            aria-label={t('customNodes.operation.keepFilesOf', { name: operation.nodeName })}
            onClick={onKeepFiles}
          >
            {t('customNodes.operation.keepFiles')}
          </Button>
        )}
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto"
          aria-haspopup="dialog"
          aria-label={t('customNodes.operation.showDetailsOf', {
            action: t(KIND_LABEL[operation.kind]).toLowerCase(),
            name: operation.nodeName,
          })}
          onClick={onSelect}
        >
          {t('customNodes.operation.details')}
        </Button>
      </div>
      {operation.failure && (
        <p className="text-sm [overflow-wrap:anywhere] break-words text-destructive-ink">
          {operation.failure}
        </p>
      )}
      {note && <p className="text-xs text-muted-foreground">{note}</p>}
    </li>
  )
}

export function OperationsPanel({
  unresolved,
  recent,
  logs,
  selectedId,
  onSelect,
  rescanning,
  refreshing,
  rescanError,
  onRescan,
  onKeepFiles,
  resolving,
  resolveError,
}: {
  unresolved: readonly OperationDto[]
  recent: readonly OperationDto[]
  logs: readonly NodeLogEntry[]
  selectedId: string | null
  onSelect: (operationId: string | null) => void
  rescanning: boolean
  /** A background scan is queued or running; only Rescan waits for it. */
  refreshing: boolean
  rescanError: unknown
  onRescan: () => void
  onKeepFiles: (operation: OperationDto) => void
  resolving: boolean
  resolveError: unknown
}) {
  const { t } = useTranslation()
  const blocking = unresolved.filter((operation) => operation.blocksStart)
  return (
    <section aria-label={t('customNodes.operation.title')} className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-xl font-bold">{t('customNodes.operation.title')}</h2>
        <Button
          variant="outline"
          disabled={rescanning || refreshing || resolving}
          onClick={onRescan}
        >
          {rescanning || refreshing ? (
            <LoaderCircle className="motion-safe:animate-spin" aria-hidden="true" />
          ) : (
            <RefreshCw aria-hidden="true" />
          )}
          {t('customNodes.operation.rescanRecovery')}
        </Button>
      </div>
      {blocking.length > 0 && (
        <Alert variant="destructive">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{t('customNodes.operation.blockedTitle')}</AlertTitle>
          <AlertDescription>
            {t('customNodes.operation.recoveryHint', {
              names: blocking.map((operation) => operation.nodeName).join(', '),
            })}
          </AlertDescription>
        </Alert>
      )}
      {rescanError !== null && rescanError !== undefined && (
        <Alert variant="destructive">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{t('customNodes.operation.rescanFailed')}</AlertTitle>
          <AlertDescription>{errorMessage(rescanError)}</AlertDescription>
        </Alert>
      )}
      {resolveError !== null && resolveError !== undefined && (
        <Alert variant="destructive">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{t('customNodes.resolve.failed')}</AlertTitle>
          <AlertDescription>{errorMessage(resolveError)}</AlertDescription>
        </Alert>
      )}
      {unresolved.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="text-sm font-semibold text-foreground">
            {t('customNodes.operation.unfinished')}
          </h3>
          <ul className="flex flex-col gap-2">
            {unresolved.map((operation) => (
              <OperationRow
                key={operation.id}
                operation={operation}
                onKeepFiles={() => onKeepFiles(operation)}
                disabled={resolving || rescanning}
                onSelect={() => onSelect(operation.id)}
              />
            ))}
          </ul>
        </div>
      )}
      {recent.length > 0 ? (
        <div className="flex flex-col gap-2">
          <h3 className="text-sm font-semibold text-foreground">
            {t('customNodes.operation.recent')}
          </h3>
          <ul className="flex flex-col gap-2">
            {recent.map((operation) => (
              <OperationRow
                key={operation.id}
                operation={operation}
                onKeepFiles={() => onKeepFiles(operation)}
                disabled={resolving || rescanning}
                onSelect={() => onSelect(operation.id)}
              />
            ))}
          </ul>
        </div>
      ) : unresolved.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t('customNodes.operation.empty')}</p>
      ) : null}
      {selectedId !== null && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) onSelect(null)
          }}
        >
          <OperationDetail operationId={selectedId} logs={logs} />
        </Dialog>
      )}
    </section>
  )
}
