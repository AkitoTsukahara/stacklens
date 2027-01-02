<script module lang="ts">
  type History<T> = {attempted:number | null, success:number | null, error:string | null, rows:T[] | null}
  type Package = {key:string, ecosystem:string, name:string, version:string | null}
  type Alert = {number:number, manifest:string, ecosystem:string, name:string, ids:string[], state:string}
  type Issue = {number:number, title:string, createdAt:number, isNew:boolean}
  export type Repo = {issues:History<Issue>, id:string, name:string, active:boolean, sbom:History<Package>, alerts:History<Alert>}
</script>
<script lang="ts">
  import { tr, describe, language } from './i18n.svelte'
  import { notify } from './Notice.svelte'
  import { router } from '@inertiajs/svelte'
  import RepositoryPicker from './RepositoryPicker.svelte'
  let { repositories, githubMessage, visible }: {visible:boolean, repositories:Repo[] | null, githubMessage:string | null} = $props()
  let name = $state('')
  let busy = $state(false)
  let limits = $state<Record<string,number>>({})
  let target = $state('')
  function change(action:string,value:string,form?:HTMLFormElement) {
    if (busy) return
    const token = form?.querySelector('input')?.value
    form?.reset()
    busy = true
    target = value
    router.post('/github',{action,value},{
      headers:token ? {Authorization:'Bearer '+token} : {},
      preserveScroll:true, preserveState:true, preserveUrl:true,
      onSuccess:({props})=>{
        if (props.githubMessage) notify(describe(String(props.githubMessage)),props.githubFailed !== false)
        if (props.githubFailed===false && action==='enable') name=''
      },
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
  <p class="token-help">
    <a href="https://github.com/settings/personal-access-tokens/new" target="_blank" rel="noopener noreferrer">{tr('Create a token on GitHub')} <span aria-hidden="true">↗</span></a>
    <small>{tr('Choose only the repositories you need. Use read-only Metadata to list them and read-only Issues to fetch issues.')}</small>
  </p>
  {#if visible && repositories}<RepositoryPicker {repositories}/>{/if}
  <form onsubmit={e=>{e.preventDefault();change('enable',name)}}>
    <label>{tr('Repository')} <input required placeholder="owner/repository" bind:value={name} /></label>
    <button disabled={busy}>{tr('Select')}</button>
  </form>
  {#if githubMessage && !repositories?.some(r=>r.id===target)}<p role="status">{describe(githubMessage)}</p>{/if}
  {#if !repositories}<p role="alert">{tr('Could not read GitHub history.')}</p>{/if}
  {#each repositories ?? [] as repo}
    {const fresh = $derived(repo.issues.error ? 0 : repo.issues.rows?.filter(i=>i.isNew).length ?? 0)}
    {const limit = $derived(limits[repo.id] ?? 25)}
    <article>
      <strong>{repo.name}</strong>
      {#if githubMessage && target===repo.id}<p role="status">{describe(githubMessage)}</p>{/if}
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
          <button disabled={busy} value="issues">{tr('Fetch issues')}</button>
          <small>{tr('Issue titles are saved on this Mac. Read-only Issues access is required. Updates are manual.')}</small>
        </form>
      {:else}
        <small>{tr('Disabled')}</small>
        <button disabled={busy} onclick={()=>change('enable',repo.name)}>{tr('Select again')}</button>
      {/if}
      <details class="issues" open={target===repo.id && !!repo.issues.error}>
        <summary>
          {tr('Open issues')} · {repo.issues.rows?.length ?? tr('Not fetched')}
          {#if fresh}<strong>{tr('New')} {fresh}</strong>{/if}
          {#if repo.issues.error}{tr('· Sync failed')}{/if}
        </summary>
        {#if repo.issues.error}
          <p role="alert">{describe(repo.issues.error)}
            {#if repo.issues.rows}{tr('Showing the last successful result.')}{/if}
          </p>
        {/if}
        {#if repo.issues.success !== null}
          <small>{tr('Last success ·')} {new Date(repo.issues.success*1000).toLocaleString(language.code)}</small>
          <p>{tr('New since the previous successful fetch. Pull requests are excluded.')}</p>
        {/if}
        {#if repo.issues.rows}
          <ul>
            {#each repo.issues.rows.slice(0,limit) as issue}
              <li>
                <a href={'https://github.com/'+repo.name+'/issues/'+issue.number} target="_blank" rel="noreferrer">#{issue.number} <bdi>{issue.title}</bdi></a>
                {#if issue.isNew}<strong>{tr('New')}</strong>{/if}
                <small>{tr('Opened')} · {new Date(issue.createdAt*1000).toLocaleString(language.code)}</small>
              </li>
            {:else}
              <li>{tr('No open issues in this snapshot.')}</li>
            {/each}
          </ul>
          {#if repo.issues.rows.length > limit}
            <button onclick={()=>limits[repo.id]=limit+25}>{tr('Show more issues')}</button>
          {/if}
        {/if}
      </details>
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
  small {display:block;color:#526574;margin-top:.5rem}
  .issues strong {display:inline-block;padding:0 .5rem;border-radius:.35rem;background:#d7f4e8;color:#005747}
  .issues ul {list-style:none;padding:0}
  .issues li {padding:.5rem 0;border-top:1px solid #dce4ec}
  .issues a,.token-help a {color:#005c56}
  .token-help { margin-block:1rem }
  .issues summary {cursor:pointer}
  article {margin-block:1rem}
  form small { flex-basis:100% }
  article > button { margin-inline-start:.5rem }
  @media(max-width:36rem) {
    form button { flex:1 1 10rem }
  }
  form {margin-top:.5rem}
</style>
