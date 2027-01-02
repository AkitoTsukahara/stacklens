<script module lang="ts">
  export type Project = {
    id: string, root: string, active: boolean,
    latest: { tools: {file:string, manager:string, tool:string, requested:string | null, installed:string[], candidates:string[], status:string}[], at: number, head: string | null, headReason: string | null,
      locks: { name: string, digest: string | null, state: string, incomplete: boolean, packages: {name: string, version: string | null, position: string, dev: boolean}[] }[] } | null
  }
</script>
<script lang="ts">
  import { router } from '@inertiajs/svelte'
  let { projects, projectError }: { projects: Project[] | null, projectError: boolean } = $props()
  let root = $state('')
  let busy = $state(false)
  function change(action: string, value = '') {
    if (busy) return
    busy = true
    router.post('/projects', { action, value }, { preserveScroll: true, onFinish: () => {busy = false} })
  }
</script>
<section>
  <h2 id="projects" tabindex="-1">Local projects</h2>
  <p>Scan only selected folders. Removing one stops collection and keeps its history.</p>
  <form onsubmit={e => { e.preventDefault(); change('add', root) }}>
    <label>Project folder <input required bind:value={root} placeholder="/absolute/path" /></label>
    <button disabled={busy}>Add</button>
    <button type="button" disabled={busy || !projects?.some(p => p.active)} onclick={() => change('scan')}>Scan projects</button>
  </form>
  {#if projectError || !projects}<p role="alert">Check the folder and local database access.</p>{/if}
  {#each projects ?? [] as p}
    <article id={'project-'+p.id} tabindex="-1">
      <strong>{p.root}</strong>
      {#if p.active}<button disabled={busy} onclick={() => change('remove', p.id)}>Remove</button>
      {:else}<small>Inactive · last recorded data</small>{/if}
      {#if p.latest}
        <p>{new Date(p.latest.at * 1000).toLocaleString()} · Working tree, may include uncommitted changes</p>
        <small>Revision unverified · {#if p.latest.head}HEAD for context only · {p.latest.head}{:else}HEAD unavailable · {p.latest.headReason}{/if}</small>
        {#each p.latest.tools as t}
          <details>
            <summary>{t.file} · {t.tool} {t.requested ?? 'Unverified'} · {t.status}</summary>
            <p>{t.manager} · Installed versions observed in default location · {t.installed.join(', ') || 'None observed'}</p>
            <small>Matching candidates · {t.candidates.join(', ') || 'None observed'} · Active version unknown</small>
          </details>
        {/each}
        {#each p.latest.locks as lock}
          <details><summary>{lock.name} · {lock.state}</summary>
            {#if lock.digest}<code>SHA-256 {lock.digest}</code>{/if}
            {#if lock.state === 'Parsed'}
              <p>{lock.packages.length} entries</p>
              <ul>
                {#each lock.packages as pkg}
                  <li>{pkg.name} · {pkg.version ?? 'Unverified version or reference'} {pkg.dev ? '· Development' : ''}
                    <small>{pkg.position}</small>
                  </li>
                {/each}
              </ul>
            {/if}
          </details>
        {/each}
      {:else}<p>Not scanned</p>{/if}
    </article>
  {/each}
</section>
<style>
  section { overflow-wrap:anywhere }
  article { margin-block:1rem }
  input { padding:.55rem; width:min(23rem,85%) }
  details { margin:.6rem 0 }
</style>
