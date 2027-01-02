import type { Group } from './DependencyOverview.svelte'
import type { PackageCheck } from './Packages.svelte'
import type { Impact } from './Impact.svelte'
import type { Entry, PackageEntry } from './Decision.svelte'
import type { Recheck } from './Rechecks.svelte'

export function needsFeed({reason}: Pick<PackageCheck,'reason'>) {
  return reason === 'notSynced' || reason === 'unavailable'
}

type Release = { version: string, builds: string[] }
export type Checks = {
  registryAllowed?: boolean
  impact: Impact
  packages: PackageCheck[] | null
  overview: Group[]
  os: { incomplete: boolean, reason: string, sameSeries: Release | null, migration: Release | null } | null
  epssDate: string | null
  kevDate: string | null
  cooldown?: { days:number, bypass:boolean, unavailable:boolean }
  updateHoldsUnavailable?:boolean
  deferred?: Checks['priorities']
  priorities: {
    device?: { scan:string, generation:string }
    hold?: {reason:string,review:string}
    timing?: 'ready' | 'security' | 'hold' | 'unknown'
    until?: number | null
    package: number | null,
    name: string, path: string, kind: string, reason: string, source: string,
    severity: string | null, advisory: string | null
  }[]
  versions: Record<'brew' | 'phar', string[] | null>
  decisions: Entry[] | null
  packageDecisions: PackageEntry[] | null
  rechecks: Recheck[] | null
  checkedAt: number
  runtimes: {
    name: string, version: string | null, path: string, series: string | null, status: string,
    source: 'php' | 'node', transition: string | null, end: string | null
  }[]
  sources: {
    id: string, title: string, url: string, attemptedAt: number | null,
    syncedAt: number | null, stale: boolean, error: string | null, generation: string | null
  }[]
  composer: {
    path: string, scan: string, generation: string | null, status: string, reason: string,
    guidance: { source: 'brew' | 'phar', command: string | null, url: string, steps: string } | null
    findings: {
      id: string, aliases: string[], url: string,
      cvss: number | null, updated: string | null,
      evidence: { cve: string, epss: number | null, listedOn: string | null }[],
      start: string | null, end: string | null, fixed: string | null
    }[]
  }[]
}
export type Priority = Checks['priorities'][number]

// Keep the first occurrence in the server's priority order. Only group the
// display. Every advisory still points to its original row and installation.
export function reviewGroups(checks: Checks) {
  const groups = new Map<string, Priority[]>()
  for (const item of checks.priorities) {
    if (item.hold) continue
    const pkg = item.package != null ? checks.packages?.[item.package] : null
    const key = JSON.stringify([item.source, pkg?.scope ?? item.path,
      pkg || item.source === 'composer' ? null : item.name])
    const rows = groups.get(key)
    if (rows) rows.push(item)
    else groups.set(key, [item])
  }
  return Array.from(groups, ([key, rows]) => ({key, rows}))
}
