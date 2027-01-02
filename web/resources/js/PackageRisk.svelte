<script module lang="ts">
  export type Risk = {
    id: string, severity: 'Critical' | 'High' | 'Medium' | 'Low' | 'None' | 'Unknown',
    cvss: number | null, fixed: string | null,
    evidence: { cve: string, epss: number | null, listedOn: string | null }[]
  }
  export type Context = {
    sources: { id: string, error: string | null, stale: boolean }[],
    epssDate: string | null, kevDate: string | null
  }
</script>
<script lang="ts">
  import { tr, describe } from './i18n.svelte'
  let { risk, context }: {risk: Risk, context: Context} = $props()
</script>
{#snippet feed(id: string, label: string)}
  <a href={'#source-'+id}>{describe(label)}</a>{context.sources.find(s => s.id === id)?.stale ? tr(' · Stale') : ''}{context.sources.find(s => s.id === id)?.error ? tr(' · Sync failed') : ''}
{/snippet}
<div class="risk">
  <span data-level={describe(risk.severity)}>{describe(risk.severity)}</span>
  CVSS v3 {risk.cvss?.toFixed(1) ?? tr('unknown')} {tr('· Upstream fix')} <strong>{risk.fixed ?? tr('unknown')}</strong>
  {#if risk.cvss === null}
    <small>{risk.severity === 'Unknown' ? tr('No rating in saved data. Refresh older feeds to check.') : tr('Severity reported by GitHub.')}</small>
  {/if}
  {#each risk.evidence as e}
    <p><strong>{e.cve}</strong></p>
    <small>{@render feed('epss','EPSS')} · {e.epss === null ? tr('Unknown') : (e.epss * 100).toFixed(3) + tr('% in 30 days')} · {context.epssDate ?? tr('No snapshot')}</small>
    <small>{@render feed('kev','CISA KEV')} · {e.listedOn ? tr('Exploitation confirmed · listed ') + e.listedOn : context.kevDate ? tr('Not listed · exploitation unknown') : tr('Unknown')} · {context.kevDate ?? tr('No snapshot')}</small>
  {:else}
    <small>{tr('No CVE identifier. EPSS and KEV unknown.')}</small>
  {/each}
</div>
<style>
  .risk {margin:.55rem 0 .85rem;line-height:1.5}
  span {display:inline-block;border-radius:.35rem;background:#e9eff4;color:#314759;padding:.1rem .55rem;font-weight:650;margin-right:.4rem}
  span[data-level=Critical] {background:#ffe2e6;color:#951030}
  span[data-level=High] {background:#ffead8;color:#8f3609}
  span[data-level=Medium] {background:#fff3c9;color:#735400}
  span[data-level=Low] {background:#ddf5ec;color:#095c4e}
  small {display:block}
  a {color:#006859}
</style>
