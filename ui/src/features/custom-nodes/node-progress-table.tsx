import { type ReactNode } from 'react'

import { useTranslation } from '@/shared/i18n'

interface ProgressRow {
  id: string
  name: string
  status: ReactNode
  note?: string | null
}

export function NodeProgressTable({ rows }: { rows: ProgressRow[] }) {
  const { t } = useTranslation()
  return (
    <div
      role="region"
      aria-label={t('customNodes.updateProgress.nodes')}
      tabIndex={0}
      className="max-h-[60vh] min-h-0 min-w-0 overflow-y-auto rounded-lg border focus-visible:ring-2 focus-visible:ring-ring"
    >
      <table
        aria-label={t('customNodes.updateProgress.nodes')}
        className="w-full table-fixed text-left text-sm"
      >
        <thead className="sticky top-0 z-10 bg-muted text-xs text-muted-foreground">
          <tr>
            <th className="px-3 py-2 font-medium">{t('common.name')}</th>
            <th className="w-48 px-3 py-2 font-medium">{t('common.status')}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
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
  )
}
