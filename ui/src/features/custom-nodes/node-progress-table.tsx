import { useState, type ReactNode } from 'react'

import { useTranslation } from '@/shared/i18n'
import { Button } from '@/shared/ui/button'

interface ProgressRow {
  id: string
  name: string
  status: ReactNode
  note?: string | null
}

export function NodeProgressTable({
  rows,
  pageSize = 5,
}: {
  rows: ProgressRow[]
  pageSize?: number
}) {
  const { t } = useTranslation()
  const [page, setPage] = useState(0)
  const pages = Math.ceil(rows.length / pageSize)
  const start = page * pageSize

  return (
    <div className="min-w-0 space-y-2">
      <div className="rounded-lg border">
        <table
          aria-label={t('customNodes.updateProgress.nodes')}
          className="w-full table-fixed text-left text-sm"
        >
          <thead className="bg-muted text-xs text-muted-foreground">
            <tr>
              <th className="px-3 py-2 font-medium">{t('common.name')}</th>
              <th className="w-48 px-3 py-2 font-medium">{t('common.status')}</th>
            </tr>
          </thead>
          <tbody>
            {rows.slice(start, start + pageSize).map((row) => (
              <tr key={row.id} className="border-t">
                <th scope="row" className="px-3 py-1.5 font-medium">
                  <div className="truncate" title={row.name}>
                    {row.name}
                  </div>
                  {row.note && (
                    <p
                      title={row.note}
                      className="truncate text-xs font-normal text-muted-foreground"
                    >
                      {row.note}
                    </p>
                  )}
                </th>
                <td className="px-3 py-1.5">{row.status}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {pages > 1 && (
        <div className="flex items-center justify-end gap-2">
          <select
            className="mr-auto rounded-md border bg-background px-2 py-1 text-xs tabular-nums"
            aria-label={t('customNodes.updateProgress.nodes')}
            value={page}
            onChange={(event) => setPage(Number(event.target.value))}
          >
            {Array.from({ length: pages }, (_, index) => (
              <option key={index} value={index}>
                {t('customNodes.registry.pageOf', { page: index + 1, total: pages })}
              </option>
            ))}
          </select>
          <Button
            size="sm"
            variant="outline"
            disabled={page === 0}
            onClick={() => setPage(page - 1)}
          >
            {t('common.previous')}
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={page === pages - 1}
            onClick={() => setPage(page + 1)}
          >
            {t('common.next')}
          </Button>
        </div>
      )}
    </div>
  )
}
