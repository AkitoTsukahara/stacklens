<script lang="ts">
  import { router } from '@inertiajs/svelte'
  import { tr } from './i18n.svelte'
  type Policy = { days:number, bypass:boolean, unavailable:boolean }
  let { policy }: {policy:Policy} = $props()
  let days = $derived(policy.days)
  let bypass = $derived(policy.bypass)
  let busy = $state(false)
  let saved = $state<boolean|null>(null)

  function save() {
    if (busy) return
    busy = true
    saved = null
    router.post('/cooldown', {days:String(days), bypass:String(bypass)}, {
      preserveScroll:true, preserveState:true,
      onSuccess: page => { saved = page.props.cooldownSaved === true },
      onError: () => { saved = false },
      onFinish: () => { busy = false },
    })
  }
</script>
<details class="cooldown">
  <summary>{tr('Update cooldown')}</summary>
  <p>{tr('Days from publication. Zero disables the wait. Findings always remain visible. Updates are never installed automatically.')}</p>
  <form onsubmit={e=>{e.preventDefault();save()}} oninput={()=>saved=null}>
    <label>{tr('Days to wait (0–365)')} <input type="number" min="0" max="365" step="1" required bind:value={days} disabled={busy} /></label>
    <label><input type="checkbox" bind:checked={bypass} disabled={busy} /> {tr('Alert immediately for security fixes')}</label>
    <small>{tr('Review security fixes promptly, without waiting for the cooldown.')}</small>
    <button disabled={busy}>{tr('Save settings')}</button>
    {#if saved !== null}
      <span role="status">{saved ? tr('Settings saved.') : tr('Could not save settings. Check database access.')}</span>
    {/if}
  </form>
</details>
{#if policy.unavailable}<p role="alert">{tr('Could not load settings. Using defaults.')}</p>{/if}
<style>
  .cooldown { margin:.6rem 0; color:#245448 }
  summary { cursor:pointer; font-weight:600 }
  form { display:grid; gap:.75rem; align-items:center }
  input { font:inherit; accent-color:#006859 }
  input[type=number] { max-width:6rem; padding:.35rem }
  button { justify-self:start; border:0; border-radius:.5rem; padding:.6rem 1rem; color:white; background:#006859; cursor:pointer; font:inherit }
  button:disabled { opacity:.6 }
</style>
