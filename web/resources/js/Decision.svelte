<script module lang="ts">
  export const labels = {
    open: 'Open', investigating: 'Investigating', planned: 'Planned',
    accepted: 'Risk accepted', false_positive: 'False positive', done: 'Done'
  } as const
  export type PackageIdentity = {source:string,scope:string,position:string,name:string,version:string}
  export type PackageEntry = Omit<Entry,'path'> & PackageIdentity
  export type Draft = Pick<Entry, 'path' | 'advisory' | 'scan' | 'generation' | 'status' | 'reason' | 'review'>
  export type Entry = {
    scan: string, generation: string, path: string, advisory: string,
    status: keyof typeof labels, reason: string, review: string | null, due: boolean, at: number
  }
</script>

<script lang="ts">
  import { tr, describe } from './i18n.svelte'
  import { router } from '@inertiajs/svelte'
  import { untrack } from 'svelte'
  let { scan, generation, path, advisory, latest, onRejected, dependency }: {
    dependency?: PackageIdentity
    onRejected: (draft: Draft, message: string) => void
    scan: string, generation: string, path: string, advisory: string, latest?: Omit<Entry,'path'>
  } = $props()
  const initial = untrack(() => latest?.scan === scan && latest.generation === generation ? latest : undefined)
  let status = $state<keyof typeof labels | ''>(initial?.status ?? '')
  let reason = $state(initial?.reason ?? '')
  let review = $state(initial?.review ?? '')
  const deadline = $derived(status === 'accepted' ? review : null)
  const unchanged = $derived(latest?.scan === scan && latest.generation === generation &&
    latest.status === status && latest.reason === reason.trim() && latest.review === deadline)
  let saving = $state(false)
  let feedback = $state('')

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (saving || !status || unchanged) return
    saving = true
    feedback = ''
    const draft = { scan, generation, path, advisory, status, reason, review: deadline }
    const payload = dependency ? {...dependency,scan,generation,advisory,status,reason,review:deadline} : draft
    router.post(dependency ? '/package-decisions' : '/decisions', payload, {
      preserveScroll: true,
      onSuccess: page => {
        feedback = String(page.props.decisionMessage ?? '')
        if (page.props.decisionFailed) onRejected(draft, feedback)
      },
      onFinish: () => { saving = false }
    })
  }
</script>

<details>
  <summary>{tr('Decision ·')} {latest ? describe(labels[latest.status]) : tr('Not recorded')}{latest?.due ? tr(' · Review due') : ''}</summary>
  <p>{advisory} · {path}</p>
  {#if latest}
    {#if latest.scan !== scan || latest.generation !== generation}
      <p>{tr('Previous observation · Scan #')}{latest.scan} {tr('· Generation')} {latest.generation}{tr('. Review the current evidence before saving.')}</p>
    {/if}
    <p>{latest.reason}{latest.review ? tr(' · Review ') + latest.review : ''}</p>
  {/if}
  <form onsubmit={submit}>
    <label>{tr('New decision')}
      <select bind:value={status} required disabled={saving}>
        <option value="" disabled>{tr('Choose a decision')}</option>
        {#each Object.entries(labels) as [value, title]}
          <option {value}>{describe(title)}</option>
        {/each}
      </select>
    </label>
    <label>{tr('Reason')}
      <textarea disabled={saving} bind:value={reason} maxlength="1000" required={status === 'accepted'}></textarea>
    </label>
    {#if status === 'accepted'}
      <label>{tr('Future review date (UTC)')}<input disabled={saving} type="date" bind:value={review} required /></label>
    {/if}
    <button disabled={saving || !status || unchanged}>{tr('Save decision')}</button>
    <span role="status">{describe(feedback)}</span>
  </form>
</details>

<style>
  details { margin-top: .6rem; border-left: 3px solid #d6dfe7; padding-left: .75rem; }
  summary { cursor: pointer; color: #006859; }
  p { overflow-wrap: anywhere; }
  form { display: grid; gap: .6rem; margin-bottom: 1rem; }
  select, textarea, input { box-sizing: border-box; display: block; width: 100%; font: inherit; padding: .5rem; border: 1px solid #98a9b5; border-radius: .4rem; background: white; color: inherit; }
  button:disabled { opacity: .55; cursor: default; }
  button { width: fit-content; padding: .6rem 1rem; border: none; border-radius: .5rem; font: inherit; color: white; background: #006859; cursor: pointer; }
</style>
