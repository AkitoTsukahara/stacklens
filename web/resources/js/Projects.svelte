<script module lang="ts">
  export type Project = {
    id: string, root: string, active: boolean,
    latest: { tools: {file:string, manager:string, tool:string, requested:string | null, installed:string[], candidates:string[], status:string}[], at: number, head: string | null, headReason: string | null,
      locks: { name: string, digest: string | null, state: string, incomplete: boolean, packages: {name: string, version: string | null, position: string, dev: boolean}[] }[] } | null
  }
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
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
  <h2 id="projects" tabindex="-1">{tr('Local projects')}</h2>
  <p>{tr('Scan only selected folders. Removing one stops collection and keeps its history.')}</p>
  <form onsubmit={e => { e.preventDefault(); change('add', root) }}>
    <label>{tr('Project folder')} <input required bind:value={root} placeholder="/absolute/path" /></label>
    <button disabled={busy}>{tr('Add')}</button>
    <button type="button" disabled={busy || !projects?.some(p => p.active)} onclick={() => change('scan')}>{tr('Scan projects')}</button>
  </form>
  {#if projectError || !projects}<p role="alert">{tr('Check the folder and local database access.')}</p>{/if}
  {#each projects ?? [] as p}
    <article id={'project-'+p.id} tabindex="-1">
      <strong>{p.root}</strong>
      {#if p.active}<button disabled={busy} onclick={() => change('remove', p.id)}>{tr('Remove')}</button>
      {:else}<small>{tr('Inactive · last recorded data')}</small>{/if}
      {#if p.latest}
        <p>{new Date(p.latest.at * 1000).toLocaleString(language.code)} {tr('· Working tree, may include uncommitted changes')}</p>
        <small>{tr('Revision unverified ·')} {#if p.latest.head}{tr('HEAD for context only ·')} {p.latest.head}{:else}{tr('HEAD unavailable ·')} {describe(p.latest.headReason)}{/if}</small>
        {#each p.latest.tools as t}
          <details>
            <summary>{t.file} · {t.tool} {t.requested ?? tr('Unverified')} · {describe(t.status)}</summary>
            <p>{t.manager} {tr('· Installed versions observed in default location ·')} {t.installed.join(', ') || tr('None observed')}</p>
            <small>{tr('Matching candidates ·')} {t.candidates.join(', ') || tr('None observed')} {tr('· Active version unknown')}</small>
          </details>
        {/each}
        {#each p.latest.locks as lock}
          <details><summary>{lock.name} · {describe(lock.state)}</summary>
            {#if lock.digest}<code>SHA-256 {lock.digest}</code>{/if}
            {#if lock.state === 'Parsed'}
              <p>{lock.packages.length} {tr('entries')}</p>
              <ul>
                {#each lock.packages as pkg}
                  <li>{pkg.name} · {pkg.version ?? tr('Unverified version or reference')} {pkg.dev ? tr('· Development') : ''}
                    <small>{pkg.position}</small>
                  </li>
                {/each}
              </ul>
            {/if}
          </details>
        {/each}
      {:else}<p>{tr('Not scanned')}</p>{/if}
    </article>
  {/each}
</section>
<style>
  section { overflow-wrap:anywhere }
  article { margin-block:1rem }
  input { padding:.55rem; width:min(23rem,85%) }
  details { margin:.6rem 0 }
</style>
