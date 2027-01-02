import { router } from '@inertiajs/svelte'
import type { Checks } from './checks'

type SyncResult = 'success' | 'failed' | 'interrupted'

// A failed download also returns a redirect. Read the refreshed source, not just the HTTP result.
export function syncSource(id: string): Promise<SyncResult> {
  return new Promise(resolve => {
    let result: SyncResult = 'interrupted'
    router.post('/sync/' + encodeURIComponent(id), {}, {
      preserveScroll: true, preserveUrl:true,
      preserveState: true,
      onSuccess: ({props}) => {
        const checks = props.checks as Checks | null
        const source = checks?.sources.find(s => s.id === id)
        result = !props.syncFailed && source?.syncedAt != null && !source.error ? 'success' : 'failed'
      },
      onFinish: () => resolve(result),
    })
  })
}
