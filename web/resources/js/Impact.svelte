<script module lang="ts">
  type Evidence = {
    scope: string, position: string, revision: string | null, version: string | null,
    source: string, status: string, observed: number, synced: number | null,
    inactive: boolean, failed: boolean, stale: boolean
  }
  export type Impact = {
    githubUnreadable: boolean,
    github?:Record<string,import('./GitHubFindings.svelte').Review>,
    products: {
      name: string, ecosystem: string,
      groups: { ids: string[], evidence: Evidence[] }[], other: Evidence[]
    }[]
  }
</script>
<script lang="ts">
  import { locationLabel, revisionLabel, impactSource, tr, describe, language } from './i18n.svelte'
  let { impact }: { impact: Impact } = $props()
  const date = (at: number) => new Date(at*1000).toLocaleString(language.code)
</script>
{#snippet evidence(rows: Evidence[])}
  <ul>
    {#each rows as row}
      <li>
        <strong>{describe(row.status)}</strong> · {row.scope === 'Composer executable' ? describe(row.scope) : locationLabel(row.scope)} {row.version ?? ''}
        {#if row.inactive}<b> {tr('· Inactive')}</b>{/if}
        <p>{row.position} · {revisionLabel(row.revision)}</p>
        <small>{impactSource(row.source)} {tr('· Observed')} {date(row.observed)}
          {#if row.synced !== null} {tr('· Feed synced')} {date(row.synced)}{/if}
          {#if row.failed} {tr('· Last refresh failed, showing previous data')}{/if}
          {#if row.stale} {tr('· Stale feed')}{/if}
        </small>
      </li>
    {/each}
  </ul>
{/snippet}
<section>
  <h2 id="impact" tabindex="-1">{tr('Impact by product')}</h2>
  <p>{tr('Related advisories across saved snapshots. Dates and revisions can differ. Each status applies to its own source.')}</p>
  {#if impact.githubUnreadable}<p role="alert">{tr('GitHub history is incomplete.')}</p>{/if}
  {#each impact.products as product}
    <article>
      <h3>{product.ecosystem} · {product.name}</h3>
      {#each product.groups as group}
        <details>
          <summary>{group.ids.join(' · ')} · {group.evidence.length} {tr('records')}</summary>
          {@render evidence(group.evidence)}
        </details>
      {/each}
      {#if product.other.length}
        <details>
          <summary>{tr('Other observations of this product ·')} {product.other.length}</summary>
          {@render evidence(product.other)}
        </details>
      {/if}
    </article>
  {:else}
    <p>{tr('No recorded matches or alerts. Check scan coverage and public data.')}</p>
  {/each}
</section>
<style>
  section {overflow-wrap:anywhere}
  article,li {margin-block:1rem}
  summary {cursor:pointer}
  details {margin-block:.5rem}
  small {line-height:1.5}
</style>
