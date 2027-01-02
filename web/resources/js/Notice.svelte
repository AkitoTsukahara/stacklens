<script module lang="ts">
  import { tr } from './i18n.svelte'
  let current = $state<{text:string, retry:boolean, error:boolean}|null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined
  export function notify(text:string,error=true,retry=false) {
    clearTimeout(timer)
    current = {text,error,retry}
    if (!error) timer=setTimeout(()=>current=null,3500)
  }
</script>
<script lang="ts">
  import { onMount } from 'svelte'
  import { router } from '@inertiajs/svelte'

  onMount(()=>{
    let scan=false
    const dismiss=()=>{current=null}
    window.addEventListener('hashchange',dismiss)
    const before=router.on('before',e=>{dismiss();scan=e.detail.visit.url.pathname==='/scans'})
    const failed=router.on('httpException',e=>{
      const {status}=e.detail.response
      if (status===403 || status===419) {
        notify(scan ? tr('Scan could not start.') : tr('Could not complete this action.'),true,true)
      } else uncertain()
      return false
    })
    function uncertain(){
      notify(tr('Could not confirm the result. Check the local server and the latest status before retrying.'))
      return false
    }
    const network=router.on('networkError',uncertain)
    return ()=>{window.removeEventListener('hashchange',dismiss);before();failed();network()}
  })
</script>

{#if current}
  <aside class={['toast',{failure:current.error}]} role={current.error ? 'alert' : 'status'}>
    <button class="dismiss" aria-label={tr('Dismiss notification')} onclick={()=>current=null}>×</button>
    <strong>{current.text}</strong>
    {#if current.retry}
      <p>{tr('Reload this page, then try again.')}</p>
      <p>{tr('Review unsaved notes before reloading.')}</p>
      <button onclick={()=>location.reload()}>{tr('Reload page')}</button>
    {/if}
  </aside>
{/if}

<style>
  .toast { position:fixed; top:calc(var(--bar,4rem) + 1rem); right:1rem; z-index:20; box-sizing:border-box; background:white; width:min(24rem,calc(100vw - 2rem)); padding:1rem 3rem 1rem 1rem; color:#006859; border:1px solid #95c6be; border-radius:.75rem; box-shadow:0 8px 32px #21383c24; font-size:.9rem; overflow-wrap:anywhere }
  .failure {color:#9d3021; border-color:#e4bab3}
  button {padding:.5rem 1rem; border:0; border-radius:.5rem; background:#006859;color:white; cursor:pointer; font:inherit; font-weight:600; margin-top:1rem}
  .dismiss {position:absolute; right:.5rem; top:.5rem; background:white; color:#304b59; font-size:1.2rem; padding:.5rem; margin:0; width:2.5rem;height:2.5rem}
  p { color:#445c68; margin:.5rem 0 0 }
</style>
