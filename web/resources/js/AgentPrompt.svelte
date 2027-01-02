<script lang="ts">
  import { tr } from './i18n.svelte'
  import { desktopDraft } from './agentPrompt'

  let { prompt }: { prompt: () => string } = $props()
  let open = $state(false)
  let draft = $state('')
  let edited = $state(false)
  let link = $derived(desktopDraft(draft))
  let input = $state<HTMLTextAreaElement>()
  let feedback = $state<'copied'|'manual'|null>(null)

  async function copy() {
    const text = draft
    try {
      await navigator.clipboard.writeText(text)
      if (open && text === draft) feedback = 'copied'
    } catch {
      if (open && text === draft) {
        input?.select()
        feedback = 'manual'
      }
    }
  }
</script>

<div class="agent">
  <button type="button" class="toggle" aria-expanded={open} onclick={() => { if(!edited) draft=prompt()
    open = !open; feedback = null }}>
    {tr('Ask an agent')} <span aria-hidden="true">{open ? '−' : '+'}</span>
  </button>
  {#if open}
    <div class="preview">
      <label>{tr('Review and edit the prompt')}
        <textarea rows="8" spellcheck="false" autocomplete="off" bind:this={input} bind:value={draft} oninput={()=>{feedback=null;edited=true}}></textarea>
      </label>
      <p>{tr('Remove private names before sharing. Opening the app passes this draft in a link. You choose when to send it.')}</p>
      <div class="actions">
        <button type="button" disabled={!draft.trim()} onclick={copy}>{tr('Copy prompt')}</button>
        {#if link}
          <a href={link} rel="noreferrer">{tr('Open in ChatGPT (Codex)')} <span aria-hidden="true">↗</span></a>
        {/if}
      </div>
      <div role="status">
        {#if feedback==='copied'}{tr('Prompt copied.')}
        {:else if feedback==='manual'}{tr('Press ⌘C to copy the selected text.')}
        {:else if draft.trim() && !link}{tr('This draft is too long for a link. Copy it instead.')}
        {:else if link}{tr('If the app does not open, paste the prompt into your agent.')}{/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .agent { margin-top:1rem; min-width:0 }
  button,a { font:inherit; font-size:.875rem; font-weight:600; display:inline-flex; align-items:center; justify-content:center; gap:.5rem; min-height:2.5rem; padding:.5rem 1rem; box-sizing:border-box; border-radius:.5rem; border:1px solid #91bdb6; background:white; color:#006254; cursor:pointer; text-decoration:none }
  button:hover,a:hover { background:#e7f5f2 }
  button:disabled { opacity:.55; cursor:default }
  .preview { background:#f5f9f9; padding:1rem; margin-top:.5rem; border-radius:.5rem; font-size:.875rem }
  label { font-weight:600 }
  textarea { display:block; width:100%; margin-top:.5rem; resize:vertical; border:1px solid #97b3ba; border-radius:.5rem; padding:.5rem; color:#233e49; font:inherit; font-weight:400; line-height:1.5 }
  p,[role=status] { font-size:.84rem; color:#445c68; margin:.5rem 0 0 }
  .actions { display:flex; gap:.5rem; flex-wrap:wrap; margin-top:1rem }
  .actions button { color:white; background:#006859; border-color:#006859 }
  .actions button:hover { background:#004d41 }
  @media(max-width:36rem) { .actions > * {width:100%} }
</style>
