<script module lang="ts">
  export type Recheck = {
    id: string
    observations: {
      scan: string, generation: string | null, status: string, version: string | null,
      path: string, fixed: string | null
    }[]
  }
</script>

<script lang="ts">
  import { tr, describe } from './i18n.svelte'
  import { labels, type Entry } from './Decision.svelte'
  let { rechecks, decisions }: { rechecks: Recheck[], decisions: Entry[] | null } = $props()
  const rows = $derived(rechecks.map(({ id, observations }) => ({
    id, observations, latest: observations[0], initial: observations[observations.length - 1],
    decision: decisions?.find(d => d.advisory === id && observations.some(o =>
      o.scan === d.scan && o.generation === d.generation && o.path === d.path))
  })))
</script>

<p>{tr('Listed by installation. A match refers to the upstream version range. Distribution patches may differ.')}</p>
{#each rows as row}
  <details>
    <summary>{describe(row.latest.status)} · {row.id} · {row.latest.version ?? tr('Version unknown')}</summary>
    {#if row.decision}
      <p>{tr('Last decision ·')} {describe(labels[row.decision.status])}{row.decision.due ? tr(' · Review due') : ''}</p>
    {/if}
    {#if row.initial.scan !== row.latest.scan}
      <a href={'/?before=' + row.initial.scan + '&after=' + row.latest.scan + '#changes'}>{tr('Compare scans #')}{row.initial.scan} {tr('and #')}{row.latest.scan}</a>
    {:else}
      <p>{tr('Same scan · only public data changed')}</p>
    {/if}
    <ol>
      {#each row.observations as observation}
        <li>
          <strong>{describe(observation.status)}</strong> {tr('· Scan #')}{observation.scan} {tr('· Generation')} {observation.generation ?? tr('unknown')}
          <p>{tr('Observed')} {observation.version ?? tr('unknown')} {tr('· Tracked fix')} {observation.fixed ?? tr('unknown')}</p>
          <code>{observation.path}</code>
        </li>
      {/each}
    </ol>
  </details>
  <code>{row.latest.path}</code>
{/each}

<style>
  details { border-top: 1px solid #e3e8ed; margin-top: 1rem; padding-top: .75rem; }
  summary, a { color: #006859; cursor: pointer; }
  summary { overflow-wrap: anywhere; font-weight: 600; }
  p { margin: .3rem 0; font-size: .9rem; }
  code { display: block; font-size: .875rem; color: #405564; overflow-wrap: anywhere; margin: .25rem 0; }
  ol { padding-left: 1.5rem; }
  li { margin: .75rem 0; font-size: .9rem; }
</style>
