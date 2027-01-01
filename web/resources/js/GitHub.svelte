<script module lang="ts">
  export type Repo = {id:string, name:string, active:boolean}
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
<section>
  <h2>GitHub · optional</h2>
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
        </form>
      {:else}
        <small>Disabled</small>
        <button disabled={busy} onclick={()=>change('enable',repo.name)}>Select again</button>
      {/if}
    </article>
  {/each}
</section>
<style>
  section {overflow-wrap:anywhere}
  article {margin-block:1rem}
  input {padding:.5rem;max-width:90%}
  form {margin-top:.5rem}
</style>
