import {
  Ban,
  Check,
  CircleX,
  Clock,
  LoaderCircle,
  Square,
  Trash2,
  type LucideIcon,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import { t as translate, useTranslation } from '@/shared/i18n'
import {
  gateway,
  IpcClientError,
  type CommitInput,
  type InstalledNodeDto,
  type PlanReviewDto,
} from '@/shared/ipc/gateway'
import { Alert, AlertDescription, AlertTitle } from '@/shared/ui/alert'
import { Button } from '@/shared/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/shared/ui/dialog'

import {
  gitRefusalKeys,
  nodeText,
  type NodeText,
  type NodeTextKey,
  chunk,
  failureKind,
  MAX_BATCH,
  NEEDS_TARGET_SKIP,
  newRequestId,
  updateUnavailableKey,
} from './model'
import { ReviewDialog } from './review-dialog'
import { Chip, type ChipVariant } from './status-chips'
import { linesSince, UpdateLog, UpdateProgressDialog } from './update-progress-dialog'
import type { NodeLogEntry } from './use-nodes'

/** The cancellation key of a batch execution. */
export const UPDATE_ALL_KEY = 'update-all'

type Entry =
  | { state: 'pending' }
  | { state: 'preparing' }
  | { state: 'prepared' }
  | { state: 'applying' }
  | { state: 'skipped'; reasons: NodeText[] }
  | { state: 'prepare_failed'; message: string | NodeText }
  | { state: 'updated'; cleanupPending: boolean }
  | { state: 'up_to_date' }
  | { state: 'failed'; message: string | NodeText; uncertain?: boolean }
  | { state: 'cancelled' }
  | { state: 'discarded' }
  | { state: 'not_run' }

type Stage = 'intro' | 'preparing' | 'review' | 'result'

const CHIPS: Record<
  Entry['state'],
  { labelKey: NodeTextKey; icon: LucideIcon; variant: ChipVariant; spin?: boolean }
> = {
  pending: { labelKey: 'customNodes.batch.status.waiting', icon: Clock, variant: 'muted' },
  preparing: {
    labelKey: 'customNodes.batch.status.preparing',
    icon: LoaderCircle,
    variant: 'outline',
    spin: true,
  },
  prepared: { labelKey: 'common.prepared', icon: Clock, variant: 'muted' },
  applying: {
    labelKey: 'customNodes.batch.status.applying',
    icon: LoaderCircle,
    variant: 'outline',
    spin: true,
  },
  skipped: { labelKey: 'common.skipped', icon: Ban, variant: 'muted' },
  prepare_failed: {
    labelKey: 'customNodes.batch.status.prepareFailed',
    icon: CircleX,
    variant: 'destructive',
  },
  updated: {
    labelKey: 'customNodes.batch.status.updated',
    icon: Check,
    variant: 'default',
  },
  up_to_date: { labelKey: 'customNodes.batch.status.upToDate', icon: Check, variant: 'muted' },
  failed: { labelKey: 'common.failed', icon: CircleX, variant: 'destructive' },
  cancelled: { labelKey: 'common.cancelled', icon: Square, variant: 'accent' },
  discarded: { labelKey: 'customNodes.batch.status.discarded', icon: Trash2, variant: 'muted' },
  not_run: { labelKey: 'customNodes.batch.status.notRun', icon: Clock, variant: 'muted' },
}

/** Failures that would refuse every remaining node the same way. */
const GLOBAL_REFUSALS = new Set([
  'comfyui_running',
  'maintenance_busy',
  'node_operation_running',
  'node_recovery_required',
  'environment_not_usable',
  'transport',
])

/** Refused before anything ran: the review stays open so the same batch can be applied again. */
const BEFORE_RUN = new Set([
  'comfyui_running',
  'environment_process_running',
  'maintenance_busy',
  'node_operation_running',
  'node_consent_required',
])

const RETRYABLE: readonly Entry['state'][] = [
  'prepare_failed',
  'failed',
  'not_run',
  'cancelled',
  'discarded',
]

function ipc(error: unknown): { code: string; message: string | NodeText } {
  return error instanceof IpcClientError
    ? { code: error.code, message: error.message }
    : { code: 'other', message: { key: 'common.operationError' } }
}

function describe(entry: Entry): string | null {
  switch (entry.state) {
    case 'skipped':
      return entry.reasons.map(nodeText).join(' ')
    case 'prepare_failed':
      return nodeText(entry.message)
    case 'failed':
      return entry.uncertain
        ? translate('customNodes.batch.uncertain', { error: nodeText(entry.message) })
        : nodeText(entry.message)
    case 'updated':
      return entry.cleanupPending ? translate('customNodes.batch.cleanupHint') : null
    case 'up_to_date':
      return translate('customNodes.batch.upToDateHint')
    case 'cancelled':
      return translate('customNodes.batch.cancelledHint')
    case 'discarded':
      return translate('customNodes.batch.discardedHint')
    case 'not_run':
      return translate('customNodes.batch.notRunHint')
    default:
      return null
  }
}

/**
 * Prepares each eligible node one at a time, shows every exact plan in the shared review, and
 * applies it through one batch command. More than 128 targets run as successive reviewed groups.
 * A partially executed batch is never replayed: failed and unrun targets are prepared again.
 */
export function UpdateAllDialog({
  nodes,
  logs,
  onStopComfy,
  onSettled,
  onClose,
}: {
  nodes: readonly InstalledNodeDto[]
  /** The live node log, shown while a reviewed group is applied. */
  logs: readonly NodeLogEntry[]
  onStopComfy: () => Promise<void>
  /** Backend state may have changed; `updated` counts the nodes updated so far. */
  onSettled: (updated: number) => void
  onClose: () => void
}) {
  const { t } = useTranslation()
  const [stage, setStage] = useState<Stage>('intro')
  const [entries, setEntries] = useState<Record<string, Entry>>({})
  const [plans, setPlans] = useState<PlanReviewDto[]>([])
  const [applying, setApplying] = useState(false)
  const [progress, setProgress] = useState<NodeText | null>(null)
  const [stopReason, setStopReason] = useState<string | NodeText | null>(null)
  const [refusal, setRefusal] = useState<ReturnType<typeof ipc> | null>(null)
  const [stoppingComfy, setStoppingComfy] = useState(false)
  // Set when a group is applied: the newest log entry at that moment. Null: nothing applied yet.
  const [applied, setApplied] = useState<{ since: NodeLogEntry | null } | null>(null)
  const [cancelRequested, setCancelRequested] = useState(false)
  const alive = useRef(true)
  const stopRequested = useRef(false)
  const userCancelled = useRef(false)
  const requestId = useRef<string | null>(null)
  const planNodes = useRef(new Map<string, string>())
  const decided = useRef<(() => void) | null>(null)
  const updated = useRef(0)

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])

  const patch = (id: string, entry: Entry) => setEntries((current) => ({ ...current, [id]: entry }))
  const markNotRun = (targets: readonly InstalledNodeDto[]) =>
    setEntries((current) => {
      const next = { ...current }
      for (const node of targets) {
        const state = next[node.id]?.state
        if (state === 'pending' || state === 'preparing' || state === 'prepared') {
          next[node.id] = { state: 'not_run' }
        }
      }
      return next
    })

  async function prepareGroup(group: readonly InstalledNodeDto[]): Promise<PlanReviewDto[]> {
    const prepared: PlanReviewDto[] = []
    setStage('preparing')
    for (let index = 0; index < group.length; index += 1) {
      const node = group[index]
      if (stopRequested.current || !alive.current) {
        markNotRun(group.slice(index))
        break
      }
      setProgress({
        key: 'customNodes.batch.preparingProgress',
        values: { current: index + 1, total: group.length, name: node.name },
      })
      patch(node.id, { state: 'preparing' })
      if (node.source.kind === 'git') {
        try {
          const status = await gateway.nodeGitStatus(node.id)
          const refusals = gitRefusalKeys(status)
          if (refusals.length > 0) {
            patch(node.id, { state: 'skipped', reasons: refusals.map((key) => ({ key })) })
            continue
          }
          if (status.branch === null || !status.hasUpstream) {
            patch(node.id, { state: 'skipped', reasons: [{ key: NEEDS_TARGET_SKIP }] })
            continue
          }
        } catch (error) {
          const failure = ipc(error)
          patch(node.id, { state: 'prepare_failed', message: failure.message })
          if (GLOBAL_REFUSALS.has(failure.code)) {
            stopRequested.current = true
            setStopReason(failure.message)
          }
          continue
        }
      }
      const id = newRequestId()
      requestId.current = id
      try {
        const plan = await gateway.nodePrepareUpdate({
          requestId: id,
          nodeId: node.id,
          reference: null,
        })
        if (stopRequested.current) {
          // An explicit cancellation raced with a prepared plan: discard what came back.
          await gateway.nodeCancel(plan.id).catch(() => undefined)
          patch(node.id, { state: 'cancelled' })
          continue
        }
        planNodes.current.set(plan.id, node.id)
        prepared.push(plan)
        patch(node.id, { state: 'prepared' })
      } catch (error) {
        const failure = ipc(error)
        if (failure.code === 'node_up_to_date') {
          patch(node.id, { state: 'up_to_date' })
        } else if (failure.code === 'cancelled') {
          patch(node.id, { state: 'cancelled' })
          stopRequested.current = true
        } else {
          patch(node.id, { state: 'prepare_failed', message: failure.message })
          if (GLOBAL_REFUSALS.has(failure.code)) {
            stopRequested.current = true
            setStopReason(failure.message)
          }
        }
      } finally {
        requestId.current = null
      }
    }
    return prepared
  }

  function review(group: PlanReviewDto[]): Promise<void> {
    return new Promise((resolve) => {
      decided.current = resolve
      setRefusal(null)
      setPlans(group)
      setStage('review')
    })
  }

  async function start(targets: readonly InstalledNodeDto[]) {
    setApplied(null)
    stopRequested.current = false
    userCancelled.current = false
    setStopReason(null)
    const eligible: InstalledNodeDto[] = []
    const initial: Record<string, Entry> = {}
    for (const node of targets) {
      const reason = updateUnavailableKey(node, false)
      if (reason !== null) {
        initial[node.id] = { state: 'skipped', reasons: [{ key: reason }] }
      } else {
        initial[node.id] = { state: 'pending' }
        eligible.push(node)
      }
    }
    setEntries((current) => ({ ...current, ...initial }))
    const groups = chunk(eligible, MAX_BATCH)
    for (let index = 0; index < groups.length; index += 1) {
      const prepared = await prepareGroup(groups[index])
      if (!alive.current) return
      if (userCancelled.current) await discardPlans(prepared)
      else if (prepared.length > 0) await review(prepared)
      if (!alive.current) return
      if (stopRequested.current) {
        markNotRun(groups.slice(index + 1).flat())
        break
      }
    }
    setStage('result')
    onSettled(updated.current)
  }

  function cancelPreparation() {
    stopRequested.current = true
    userCancelled.current = true
    setProgress({ key: 'customNodes.batch.cancelling' })
    if (requestId.current !== null) {
      void gateway.nodeCancel(requestId.current).catch(() => undefined)
    }
  }

  function requestCancelApply() {
    stopRequested.current = true
    setCancelRequested(true)
    void gateway.nodeCancel(UPDATE_ALL_KEY).catch(() => undefined)
  }

  async function commit(items: CommitInput[]) {
    setApplied({ since: logs.at(-1) ?? null })
    setCancelRequested(false)
    setApplying(true)
    setRefusal(null)
    for (const plan of plans) {
      const id = planNodes.current.get(plan.id)
      if (id) patch(id, { state: 'applying' })
    }
    try {
      const batch = await gateway.nodeUpdateAll(items)
      const seen = new Set<string>()
      for (const item of batch.items) {
        const id = planNodes.current.get(item.planId)
        if (!id) continue
        seen.add(item.planId)
        if (item.outcome) {
          updated.current += 1
          patch(id, { state: 'updated', cleanupPending: item.outcome.cleanupPending })
        } else if (item.error?.code === 'node_up_to_date') {
          patch(id, { state: 'up_to_date' })
        } else if (item.error?.code === 'cancelled') {
          patch(id, { state: 'cancelled' })
          stopRequested.current = true
        } else {
          patch(id, {
            state: 'failed',
            message: item.error?.message ?? { key: 'customNodes.batch.incomplete' },
          })
        }
      }
      for (const plan of plans) {
        const id = planNodes.current.get(plan.id)
        if (id && !seen.has(plan.id)) patch(id, { state: 'not_run' })
      }
      if (batch.stoppedForRepair) {
        stopRequested.current = true
        setStopReason({ key: 'customNodes.batch.repairStop' })
      }
      setPlans([])
      setApplying(false)
      decided.current?.()
    } catch (error) {
      const failure = ipc(error)
      setApplying(false)
      if (BEFORE_RUN.has(failure.code)) {
        for (const plan of plans) {
          const id = planNodes.current.get(plan.id)
          if (id) patch(id, { state: 'prepared' })
        }
        setRefusal(failure)
        return
      }
      // Anything else leaves the outcome uncertain: never replay, prepare again after refreshing.
      for (const plan of plans) {
        const id = planNodes.current.get(plan.id)
        if (id) patch(id, { state: 'failed', message: failure.message, uncertain: true })
      }
      stopRequested.current = true
      setStopReason(failure.message)
      setPlans([])
      decided.current?.()
    }
  }

  /** Explicit discard of reviewed plans: nothing was applied, so the run ends here. */
  async function discardPlans(current: readonly PlanReviewDto[]) {
    await Promise.all(current.map((plan) => gateway.nodeCancel(plan.id).catch(() => undefined)))
    for (const plan of current) {
      const id = planNodes.current.get(plan.id)
      if (id) patch(id, { state: 'discarded' })
    }
    stopRequested.current = true
  }

  async function discard() {
    const current = plans
    setPlans([])
    await discardPlans(current)
    decided.current?.()
  }

  async function stopComfy() {
    setStoppingComfy(true)
    try {
      await onStopComfy()
      setRefusal(null)
    } catch (error) {
      setRefusal(ipc(error))
    } finally {
      setStoppingComfy(false)
    }
  }

  const eligibleCount = nodes.filter((node) => updateUnavailableKey(node, false) === null).length
  const retryTargets = nodes.filter((node) => {
    const state = entries[node.id]?.state
    return state !== undefined && RETRYABLE.includes(state)
  })

  if (stage === 'review') {
    const notice = refusal && (
      <Alert variant="destructive">
        <AlertTitle>{t('customNodes.batch.refusedTitle')}</AlertTitle>
        <AlertDescription>
          <p>{nodeText(refusal.message)}</p>
          <p>{t('customNodes.batch.retryHint')}</p>
          {failureKind(refusal.code) === 'comfyui_running' && (
            <div className="mt-3 flex flex-wrap gap-2">
              <Button size="sm" disabled={stoppingComfy} onClick={() => void stopComfy()}>
                {stoppingComfy ? t('customNodes.stoppingComfy') : t('customNodes.stopComfy')}
              </Button>
            </div>
          )}
        </AlertDescription>
      </Alert>
    )
    return (
      <>
        <ReviewDialog
          plans={plans}
          busy={applying}
          notice={notice}
          onCommit={(items) => void commit(items)}
          onClose={() => void discard()}
          onCancel={applying ? requestCancelApply : null}
        />
        {applying && (
          <UpdateProgressDialog
            title={t('customNodes.updateProgress.batchTitle', { count: plans.length })}
            description={t('customNodes.updateProgress.batchRunning')}
            logs={logs}
            since={applied?.since ?? null}
            cancelRequested={cancelRequested}
            onCancel={requestCancelApply}
          >
            <ul
              aria-label={t('customNodes.updateProgress.nodes')}
              className="flex max-h-32 flex-col gap-1 overflow-y-auto text-sm"
            >
              {plans.map((plan) => (
                <li key={plan.id} className="min-w-0 [overflow-wrap:anywhere] break-words">
                  {plan.name}
                </li>
              ))}
            </ul>
          </UpdateProgressDialog>
        )}
      </>
    )
  }

  const counts = Object.values(entries).reduce<Record<string, number>>((total, entry) => {
    total[entry.state] = (total[entry.state] ?? 0) + 1
    return total
  }, {})
  const appliedLines = applied ? linesSince(logs, applied.since) : []

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && stage !== 'preparing') onClose()
      }}
    >
      <DialogContent
        className="max-h-[85vh] overflow-y-auto sm:max-w-2xl"
        showCloseButton={stage !== 'preparing'}
      >
        <DialogHeader>
          <DialogTitle>
            {stage === 'result' ? t('customNodes.batch.results') : t('customNodes.batch.title')}
          </DialogTitle>
          <DialogDescription>
            {stage === 'intro' &&
              t(
                eligibleCount > MAX_BATCH
                  ? 'customNodes.batch.introGroups'
                  : 'customNodes.batch.intro',
                { count: eligibleCount, total: nodes.length, max: MAX_BATCH },
              )}
            {stage === 'preparing' && progress && nodeText(progress)}
            {stage === 'result' && t('customNodes.batch.resultHint')}
          </DialogDescription>
        </DialogHeader>
        {stage === 'result' && stopReason && (
          <Alert>
            <AlertTitle>{t('customNodes.batch.earlyStop')}</AlertTitle>
            <AlertDescription>{nodeText(stopReason)}</AlertDescription>
          </Alert>
        )}
        {stage !== 'intro' && (
          <ul
            aria-label={t('customNodes.batch.results')}
            className="flex max-h-80 flex-col gap-2 overflow-y-auto"
          >
            {nodes.map((node) => {
              const entry = entries[node.id]
              if (!entry) return null
              const chip = CHIPS[entry.state]
              const note = describe(entry)
              return (
                <li key={node.id} className="flex flex-col gap-1 rounded-lg border p-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="min-w-0 font-medium [overflow-wrap:anywhere] break-words">
                      {node.name}
                    </span>
                    <Chip icon={chip.icon} variant={chip.variant} spin={chip.spin}>
                      {t(chip.labelKey)}
                    </Chip>
                  </div>
                  {note && (
                    <p className="text-xs [overflow-wrap:anywhere] break-words text-muted-foreground">
                      {note}
                    </p>
                  )}
                </li>
              )
            })}
          </ul>
        )}
        {stage === 'result' && (
          <p className="text-sm text-muted-foreground tabular-nums">
            {t('customNodes.batch.summary', {
              updated: counts.updated ?? 0,
              current: counts.up_to_date ?? 0,
              skipped: counts.skipped ?? 0,
              failed: (counts.prepare_failed ?? 0) + (counts.failed ?? 0),
              notRun: counts.not_run ?? 0,
            })}
          </p>
        )}
        {stage === 'result' && appliedLines.length > 0 && (
          <div className="flex min-w-0 flex-col gap-2">
            <h3 className="text-sm font-semibold text-foreground">
              {t('customNodes.updateProgress.output')}
            </h3>
            <UpdateLog lines={appliedLines} />
          </div>
        )}
        <DialogFooter>
          {stage === 'intro' && (
            <>
              <Button variant="outline" onClick={onClose}>
                {t('common.cancel')}
              </Button>
              <Button disabled={eligibleCount === 0} onClick={() => void start(nodes)}>
                {t('customNodes.batch.prepareCount', { count: eligibleCount })}
              </Button>
            </>
          )}
          {stage === 'preparing' && (
            <Button variant="outline" onClick={cancelPreparation}>
              {t('customNodes.cancelPreparation')}
            </Button>
          )}
          {stage === 'result' && (
            <>
              {retryTargets.length > 0 && (
                <Button variant="outline" onClick={() => void start(retryTargets)}>
                  {t('customNodes.batch.prepareAgain', { count: retryTargets.length })}
                </Button>
              )}
              <Button onClick={onClose}>{t('common.close')}</Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
