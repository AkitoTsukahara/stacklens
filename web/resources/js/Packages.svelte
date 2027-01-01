<script module lang="ts">
  export type PackageCheck = {
    scope: string, position: string, name: string, version: string | null,
    source: string, observed: number, inactive: boolean, revision: string | null,
    complete: boolean, hits: string[]
  }
</script>
<script lang="ts">
  let { packages }: { packages: PackageCheck[] | null } = $props()
  let filter = $state('')
  let all = $state(false)
  const visible = $derived((packages ?? []).filter(p => (all || p.hits.length) &&
    [p.name,p.scope,p.position,...p.hits].join(' ').toLowerCase().includes(filter.trim().toLowerCase())))
</script>
<section>
  <h2>Package checks</h2>
  <p>GitHub advisories in saved OSV feeds · stable releases only</p>
  {#if !packages}<p role="alert">Cannot read package inventory.</p>
  {:else if !packages.length}<p>No recorded packages. Check the scan results for gaps.</p>
  {:else}
    <p>{packages.filter(p => p.hits.length).length} with matches · {packages.filter(p => !p.complete).length} unverified or incomplete · {packages.length} total</p>
    <label>Filter packages <input type="search" bind:value={filter} /></label>
    <label><input type="checkbox" bind:checked={all} /> Show all packages</label>
    <ul>
      {#each visible.slice(0,200) as p}
        <li><strong>{p.name} {p.version ?? '· Unknown version'}</strong>
          {#each p.hits as id}<a href={'https://osv.dev/vulnerability/'+id} target="_blank" rel="noreferrer">{id}</a> {/each}
          {#if !p.complete} · Unverified or incomplete{:else if !p.hits.length} · No match in saved ranges{/if}
          <p>{p.scope} {p.inactive ? '· Inactive' : ''} · {p.position}</p>
          <small>{new Date(p.observed*1000).toLocaleString()} · {p.revision ?? 'Revision unknown'} · <a href={'#source-'+p.source}>{p.source} source and last sync</a></small>
        </li>
      {/each}
    </ul>
    {#if visible.length > 200}Showing 200 of {visible.length}. Refine the filter.{/if}
  {/if}
</section>
<style>
  section {overflow-wrap:anywhere}
  li {margin-block:1rem}
  label {margin-right:1rem}
</style>
