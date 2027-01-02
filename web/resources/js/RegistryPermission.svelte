<script lang="ts">
  import {router} from '@inertiajs/svelte'
  import {tr} from './i18n.svelte'
  import {notify} from './Notice.svelte'
  let {allowed}:{allowed:boolean}=$props()
  let busy=$state(false)
  function change(input:HTMLInputElement){
    const value=input.checked?'allow':'deny'
    input.checked=allowed
    if(busy)return
    busy=true
    router.post('/github',{action:'registry',value},{
      preserveScroll:true,preserveState:true,preserveUrl:true,
      onSuccess:({props})=>{
        if(props.githubFailed!==false)notify(tr('Could not complete this action.'))
      },
      onFinish:()=>{busy=false}
    })
  }
</script>
<div id="registry-permission" tabindex="-1">
  <label>
    <input type="checkbox" checked={allowed} disabled={busy} onchange={e=>change(e.currentTarget)}/>
    {tr('Allow external package version checks')}
  </label>
  <p>{tr('Off by default. Only names you select in GitHub are sent to registry.npmjs.org or repo.packagist.org. No automatic checks. Never select private names.')}</p>
  <a href="/privacy.html#registries" target="_blank" rel="noopener noreferrer">{tr('Privacy policy')} ↗</a>
  {#if allowed}<a href="#github">{tr('Check versions in GitHub')} →</a>{/if}
</div>
<style>
  div { margin-block:1.5rem; padding-block:1rem; border-block:1px solid #dce4ec; scroll-margin-top:6rem; overflow-wrap:anywhere }
  label { display:flex; align-items:center; gap:.5rem; font-weight:650 }
  input { flex:none; width:1rem; height:1rem }
  a { display:inline-block; margin-right:1rem; color:#005c56 }
</style>
