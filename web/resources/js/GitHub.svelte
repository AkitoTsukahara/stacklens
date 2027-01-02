<script module lang="ts">
  type History<T> = {attempted:number | null, success:number | null, error:string | null, rows:T[] | null}
  type Package = {key:string, ecosystem:string, name:string, version:string | null}
  type Alert = {number:number, manifest:string, ecosystem:string, name:string, ids:string[], state:string}
  export type Repo = {id:string, name:string, active:boolean, sbom:History<Package>, alerts:History<Alert>}
</script>
<script lang="ts">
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
  {#if h.error}<p role="alert">{h.error} · Attempted {new Date((h.attempted ?? 0)*1000).toLocaleString()}</p>{/if}
  {#if h.success !== null}
    <small>Last success · {new Date(h.success*1000).toLocaleString()} · Revision unknown</small>
  {:else}
    <small>No successful snapshot</small>
  {/if}
{/snippet}
<section>
  <h2 id="github" tabindex="-1">GitHub · optional</h2>
  <p>Select a repository, then enter a fine-grained token for each read. Tokens are never saved. Disabling access keeps previous results.</p>
  <form onsubmit={e=>{e.preventDefault();change('enable',name)}}>
    <label>Repository <input required placeholder="owner/repository" bind:value={name} /></label>
    <button disabled={busy}>Select</button>
  </form>
  {#if githubMessage}<p role="status">{githubMessage}</p>{/if}
  {#if !repositories}<p role="alert">Could not read GitHub history.</p>{/if}
  {#each repositories ?? [] as repo}
    <article>
      <strong>{repo.name}</strong>
      {#if repo.active}
        <button disabled={busy} onclick={()=>change('disable',repo.id)}>Disable</button>
        <form autocomplete="off" onsubmit={e=>{
          e.preventDefault()
          change(e.submitter?.getAttribute('value') ?? 'verify',repo.id,e.currentTarget)
        }}>
          <label>One-time token <input type="password" autocomplete="off" required pattern="github_pat_[A-Za-z0-9_]+" maxlength="255" /></label>
          <button disabled={busy} value="verify">Verify access</button>
          <button disabled={busy} value="sbom">Fetch SBOM</button>
          <button disabled={busy} value="alerts">Fetch alerts</button>
        </form>
      {:else}
        <small>Disabled</small>
        <button disabled={busy} onclick={()=>change('enable',repo.name)}>Select again</button>
      {/if}
      <details>
        <summary>Dependency graph · SPDX SBOM {repo.sbom.rows ? '· ' + repo.sbom.rows.length : ''} {repo.sbom.error ? '· Sync failed' : ''}</summary>
        {@render status(repo.sbom)}
        <ul>
          {#each repo.sbom.rows ?? [] as p}
            <li>{p.ecosystem} · {p.name} {p.version ?? 'Unknown version'} <small>{p.key}</small></li>
          {/each}
        </ul>
      </details>
      <details>
        <summary>Dependabot alerts {repo.alerts.rows ? '· ' + repo.alerts.rows.length : ''} {repo.alerts.error ? '· Sync failed' : ''}</summary>
        {@render status(repo.alerts)}
        <ul>
          {#each repo.alerts.rows ?? [] as a}
            <li><a href={'https://github.com/'+repo.name+'/security/dependabot/'+a.number} target="_blank" rel="noreferrer">#{a.number} · {a.state}</a>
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
