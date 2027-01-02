<script module lang="ts">
  const reasons = {
    notSynced: 'Not synced. Sync the public feed to check this package.',
    unavailable: 'No usable feed. Review the sync error and retry.',
    version: 'Version unverified. Check the recorded version against a stable three-part release.',
    identity: 'Package identity unverified. Check the package name and ecosystem.',
    ranges: 'Some advisory ranges could not be evaluated. Review the upstream advisories.',
  }
  export type PackageCheck = {
    scope: string, position: string, name: string, version: string | null,
    source: string, observed: number, inactive: boolean, revision: string | null,
    complete: boolean, hits: string[], reason: keyof typeof reasons | null
  }
</script>
<script lang="ts">
  let { packages }: { packages: PackageCheck[] | null } = $props()
  let filter = $state('')
  let mode = $state('matches')
  const query = $derived(filter.trim().toLowerCase())
  const found = $derived((packages ?? []).filter(p =>
    [p.name,p.version,p.scope,p.position,...p.hits].join(' ').toLowerCase().includes(query)))
  const matches = $derived(found.filter(p => p.hits.length))
  const incomplete = $derived(found.filter(p => !p.complete))
  const visible = $derived(mode === 'all' ? found : mode === 'incomplete' ? incomplete : matches)
  const missing = $derived([...new Set(found.filter(p => p.reason === 'notSynced' || p.reason === 'unavailable').map(p => p.source))])
</script>
<section>
  <h2 id="packages" tabindex="-1">Package checks</h2>
  <p>GitHub advisories in saved OSV feeds · stable releases only</p>
  {#if !packages}<p role="alert">Cannot read package inventory.</p>
  {:else if !packages.length}<p>No recorded packages. Check the scan results for gaps.</p>
  {:else}
    <label>Filter packages <input type="search" bind:value={filter} /></label>
    <fieldset>
      <legend>Results for this filter</legend>
      <label><input type="radio" bind:group={mode} value="matches" /> Advisory matches ({matches.length})</label>
      <label><input type="radio" bind:group={mode} value="incomplete" /> Unverified or incomplete ({incomplete.length})</label>
      <label><input type="radio" bind:group={mode} value="all" /> Show all packages ({found.length})</label>
    </fieldset>
    <div role="status">
      {#if !found.length}
        <p>No packages match this search. Try another name, version or location.</p>
      {:else}
        {#if missing.length}
          <p>Public data needed · {#each missing as source}<a href={'#source-'+source}>Review {source} sync</a> {/each}</p>
        {/if}
        {#if !visible.length}
          <p>{mode === 'matches' ? 'No advisory matches in the available checks.' : 'No incomplete checks.'}</p>
        {/if}
        {#if visible.length < found.length}
          <p>{found.length - visible.length} hidden by the selected view.
            <button type="button" onclick={() => mode = 'all'}>Show all results</button>
          </p>
        {/if}
        {#if visible.length > 200}Showing 200 of {visible.length}. Refine the filter.{/if}
      {/if}
    </div>
    <ul>
      {#each visible.slice(0,200) as p}
        <li><strong>{p.name} {p.version ?? '· Unknown version'}</strong>
          {#each p.hits as id}<a href={'https://osv.dev/vulnerability/'+id} target="_blank" rel="noreferrer">{id}</a> {/each}
          {#if p.reason}<p class="reason">{reasons[p.reason]}</p>
          {:else if !p.hits.length} · No match in saved ranges{/if}
          <p>{p.scope} {p.inactive ? '· Inactive' : ''} · {p.position}</p>
          <small>{new Date(p.observed*1000).toLocaleString()} · {p.revision ?? 'Revision unknown'} · <a href={'#source-'+p.source}>{p.source} source and last sync</a></small>
        </li>
      {/each}
    </ul>
  {/if}
</section>
<style>
  section {overflow-wrap:anywhere}
  fieldset {border:none;padding:0;margin:1rem 0 .6rem;display:flex;flex-wrap:wrap;gap:.5rem 1rem}
  legend {color:#526574;font-size:.85rem;margin-bottom:.4rem}
  input[type=radio] {accent-color:#006859}
  .reason {color:#913909}
  li {margin-block:1rem}
</style>
