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
  let { risk, context }: {risk: Risk, context: Context} = $props()
</script>
{#snippet feed(id: string, label: string)}
  <a href={'#source-'+id}>{label}</a>{context.sources.find(s => s.id === id)?.stale ? ' · Stale' : ''}{context.sources.find(s => s.id === id)?.error ? ' · Sync failed' : ''}
{/snippet}
<div class="risk">
  <span data-level={risk.severity}>{risk.severity}</span>
  CVSS v3 {risk.cvss?.toFixed(1) ?? 'unknown'} · Upstream fix <strong>{risk.fixed ?? 'unknown'}</strong>
  {#if risk.cvss === null}
    <small>{risk.severity === 'Unknown' ? 'No rating in saved data. Refresh older feeds to check.' : 'Severity reported by GitHub.'}</small>
  {/if}
  {#each risk.evidence as e}
    <p><strong>{e.cve}</strong></p>
    <small>{@render feed('epss','EPSS')} · {e.epss === null ? 'Unknown' : (e.epss * 100).toFixed(3) + '% in 30 days'} · {context.epssDate ?? 'No snapshot'}</small>
    <small>{@render feed('kev','CISA KEV')} · {e.listedOn ? 'Exploitation confirmed · listed ' + e.listedOn : context.kevDate ? 'Not listed · exploitation unknown' : 'Unknown'} · {context.kevDate ?? 'No snapshot'}</small>
  {:else}
    <small>No CVE identifier. EPSS and KEV unknown.</small>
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
