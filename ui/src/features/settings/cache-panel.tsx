import { useMutation } from '@tanstack/react-query'
import { useState } from 'react'
import { useTranslation } from '@/shared/i18n'
import { gateway } from '@/shared/ipc/gateway'
import { Button } from '@/shared/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/ui/card'
import { errorMessage } from './error-message'

export function CachePanel({ maintenanceBusy }: { maintenanceBusy: boolean }) {
  const { t } = useTranslation()
  const [confirm, setConfirm] = useState(false)
  const clear = useMutation({ mutationFn: () => gateway.cacheClear(), retry: false })
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t('settings.cache.title')}</CardTitle>
        <CardDescription>{t('settings.cache.hint')}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col items-start gap-3">
        {confirm ? (
          <>
            <p className="text-sm">{t('settings.cache.confirm')}</p>
            <div className="flex flex-wrap gap-2">
              <Button variant="outline" onClick={() => setConfirm(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="destructive"
                disabled={maintenanceBusy}
                onClick={() => {
                  setConfirm(false)
                  clear.mutate()
                }}
              >
                {t('settings.cache.delete')}
              </Button>
            </div>
          </>
        ) : (
          <Button
            variant="outline"
            disabled={maintenanceBusy || clear.isPending}
            onClick={() => {
              clear.reset()
              setConfirm(true)
            }}
          >
            {clear.isPending ? t('settings.cache.pending') : t('settings.cache.clear')}
          </Button>
        )}
        {clear.isSuccess && (
          <p role="status" className="text-sm">
            {t('settings.cache.done')}
          </p>
        )}
        {clear.isError && (
          <p role="alert" className="text-sm text-destructive">
            {errorMessage(clear.error)}
          </p>
        )}
      </CardContent>
    </Card>
  )
}
