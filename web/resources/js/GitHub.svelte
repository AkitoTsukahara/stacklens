<script module lang="ts">
  type History<T> = {attempted:number | null, success:number | null, error:string | null, rows:T[] | null}
  type Package = {key:string, ecosystem:string, name:string, version:string | null}
  type Alert = {number:number, manifest:string, ecosystem:string, name:string, ids:string[], state:string}
  export type Repo = {id:string, name:string, active:boolean, sbom:History<Package>, alerts:History<Alert>}
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
  import { router } from '@inertiajs/svelte'
  let { repositories, githubMessage }: {repositories:Repo[] | null, githubMessage:string | null} = $props()
  let name = $state('')
  let busy = $state(false)
  function change(action:string,value:string,form?:HTMLFormElement) {
    if (busy) return
    const token = form?.querySelector('input')?.value
    form?.reset()
    busy = true
    router.post('/github',{action,value},{
      headers:token ? {Authorization:'Bearer '+token} : {},
      preserveScroll:true, preserveState:false,
      onFinish:()=>{busy=false}
    })
  }
</script>
{#snippet status(h: History<Package> | History<Alert>)}
  {#if h.error}<p role="alert">{describe(h.error)} {tr('· Attempted')} {new Date((h.attempted ?? 0)*1000).toLocaleString(language.code)}</p>{/if}
  {#if h.success !== null}
    <small>{tr('Last success ·')} {new Date(h.success*1000).toLocaleString(language.code)} {tr('· Revision unknown')}</small>
  {:else}
    <small>{tr('No successful snapshot')}</small>
  {/if}
{/snippet}
<section>
  <h2 id="github" tabindex="-1">{tr('GitHub · optional')}</h2>
  <p>{tr('Select a repository, then enter a fine-grained token for each read. Tokens are never saved. Disabling access keeps previous results.')}</p>
  <form onsubmit={e=>{e.preventDefault();change('enable',name)}}>
    <label>{tr('Repository')} <input required placeholder="owner/repository" bind:value={name} /></label>
    <button disabled={busy}>{tr('Select')}</button>
  </form>
  {#if githubMessage}<p role="status">{describe(githubMessage)}</p>{/if}
  {#if !repositories}<p role="alert">{tr('Could not read GitHub history.')}</p>{/if}
  {#each repositories ?? [] as repo}
    <article>
      <strong>{repo.name}</strong>
      {#if repo.active}
        <button disabled={busy} onclick={()=>change('disable',repo.id)}>{tr('Disable')}</button>
        <form autocomplete="off" onsubmit={e=>{
          e.preventDefault()
          change(e.submitter?.getAttribute('value') ?? 'verify',repo.id,e.currentTarget)
        }}>
          <label>{tr('One-time token')} <input type="password" autocomplete="off" required pattern="github_pat_[A-Za-z0-9_]+" maxlength="255" /></label>
          <button disabled={busy} value="verify">{tr('Verify access')}</button>
          <button disabled={busy} value="sbom">{tr('Fetch SBOM')}</button>
          <button disabled={busy} value="alerts">{tr('Fetch alerts')}</button>
        </form>
      {:else}
        <small>{tr('Disabled')}</small>
        <button disabled={busy} onclick={()=>change('enable',repo.name)}>{tr('Select again')}</button>
      {/if}
      <details>
        <summary>{tr('Dependency graph · SPDX SBOM')} {repo.sbom.rows ? '· ' + repo.sbom.rows.length : ''} {repo.sbom.error ? tr('· Sync failed') : ''}</summary>
        {@render status(repo.sbom)}
        <ul>
          {#each repo.sbom.rows ?? [] as p}
            <li>{p.ecosystem} · {p.name} {p.version ?? tr('Unknown version')} <small>{p.key}</small></li>
          {/each}
        </ul>
      </details>
      <details>
        <summary>{tr('Dependabot alerts')} {repo.alerts.rows ? '· ' + repo.alerts.rows.length : ''} {repo.alerts.error ? tr('· Sync failed') : ''}</summary>
        {@render status(repo.alerts)}
        <ul>
          {#each repo.alerts.rows ?? [] as a}
            <li><a href={'https://github.com/'+repo.name+'/security/dependabot/'+a.number} target="_blank" rel="noreferrer">#{a.number} · {describe(a.state)}</a>
              {a.ecosystem} · {a.name} · {a.manifest} · {a.ids.join(', ')}</li>
          {/each}
        </ul>
      </details>
    </article>
  {/each}
</section>
<style>
  section {overflow-wrap:anywhere}
  article {margin-block:1rem}
  input {padding:.5rem;max-width:90%}
  form {margin-top:.5rem}
</style>
