<script lang="ts">
  import {router} from '@inertiajs/svelte'
  import {tr,describe} from './i18n.svelte'
  import type {Checks,Priority} from './checks'
  import {notify} from './Notice.svelte'
  let {item,checks}:{item:Priority,checks:Checks}=$props()
  const target=$derived.by(()=>{
    const {source,path,advisory,device}=item
    if (device) return {url:'/update-decisions',data:{...device,path,source,name:item.name}}
    const p=item.package!=null ? checks.packages?.[item.package] : null
    if (p?.version && p.generation && p.scan && advisory && checks.packageDecisions) {
      const {name,scope,position,version,scan,generation}=p
      return {url:'/package-decisions',data:{name,scope,position,version,scan,generation,source,advisory}}
    }
    const copy=checks.composer.find(c=>c.path===path)
    if(source==='composer' && advisory && copy?.generation && checks.decisions) {
      return {url:'/decisions',data:{scan:copy.scan,generation:copy.generation,path,advisory}}
    }
    return null
  })
  let open=$state(false)
  let reason=$state('')
  let review=$state('')
  let busy=$state(false)
  let failed=$state(false)
  function submit(){
    if(!target || busy || !item.hold && (!reason.trim() || !review)) return
    const resume=!!item.hold
    busy=true
    failed=false
    router.post(target.url,{...target.data,status:resume?'open':'accepted',reason:resume?'':reason.trim(),review:resume?null:review},{
      preserveScroll:true,preserveState:true,preserveUrl:true,
      onHttpException:()=>{failed=true},
      onNetworkError:()=>{failed=true},
      onSuccess:({props})=>{
        if(props.decisionFailed) {
          failed=true
          notify(describe(String(props.decisionMessage)))
        } else {
          notify(resume?tr('Action restored.'):tr('Item put on hold.'),false)
          open=false
          reason=''
        }
      },
      onFinish:()=>{busy=false}
    })
  }
</script>
{#if target}
  {#if item.hold}
    <p>{item.hold.reason} · {tr('Review')} {item.hold.review} UTC</p>
    <button disabled={busy} onclick={submit}>{tr('Resume review')}</button>
  {:else}
    <button disabled={busy} aria-expanded={open} onclick={()=>{
      if(!review) review=new Date(Date.now()+30*86400000).toISOString().slice(0,10)
      open=!open
    }}>{open ? tr('Cancel') : tr('Put on hold')}</button>
    {#if open}
      <form class={{'has-note':!!reason}} onsubmit={e=>{e.preventDefault();submit()}}>
        <label>{tr('Reason for holding')}<textarea required maxlength="1000" bind:value={reason} disabled={busy}></textarea></label>
        <label>{tr('Future review date (UTC)')}<input type="date" required bind:value={review} disabled={busy}/></label>
        <p>{tr('Hide this item from the action count until the review date. Findings remain visible.')}</p>
        <button type="submit" disabled={busy||!reason.trim()||!review}>{tr('Put on hold')}</button>
        {#if failed}<p role="alert">{tr('Your changes are not saved.')}</p>{/if}
      </form>
    {/if}
  {/if}
{/if}
<style>
  form {padding:1rem;margin-top:.5rem;background:#f5f9f9;display:grid;gap:1rem;font-size:.9rem;border-radius:.5rem}
  textarea,input {font:inherit;display:block;padding:.5rem;border:1px solid #91a8ac;border-radius:.5rem;width:100%;margin-top:.5rem}
  button {font:inherit;font-size:.875rem;font-weight:600;border:1px solid #91bdb6;border-radius:.5rem;padding:.5rem 1rem;min-height:2.5rem;margin-top:.5rem;color:#006254;background:white;cursor:pointer}
  button[type=submit] {background:#006859;color:white;margin:0;justify-self:start}
  button:disabled {opacity:.55}
  p {margin:.5rem 0;overflow-wrap:anywhere}
</style>
