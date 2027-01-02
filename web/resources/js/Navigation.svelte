<script lang="ts">
  import {tick, type ComponentProps } from 'svelte'
  import Icon from './Icon.svelte'
  import { tr, language, switchLanguage } from './i18n.svelte'

  let {panel, sections, count, issues, jump}: {
    panel:string, sections:Set<string>, count:number, issues:number, jump:(id:string)=>void
  } = $props()
  let open = $state(false)
  let trigger: HTMLButtonElement
  async function toggle() {
    open=!open
    if (open) {
      await tick()
      const nav=document.getElementById('navigation')
      const active=nav?.querySelector('a[aria-current]') ?? nav?.querySelector('a')
      if(active instanceof HTMLElement) active.focus()
    }
  }
  function close() {
    open = false
    trigger.focus()
  }
</script>

<svelte:window onkeydown={e => { if (open && e.key === 'Escape') close() }} />
{#snippet link(id:string, label:string, icon:ComponentProps<typeof Icon>['name'], total = 0)}
  {#if sections.has(id)}
    <a href={'#'+id} aria-current={panel === id ? 'page' : undefined} onclick={e => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
      e.preventDefault()
      open = false
      jump(id)
    }}>
      <Icon name={icon} />{label}
      {#if total}<span>{total}</span>{/if}
    </a>
  {/if}
{/snippet}
<header>
  <button class="toggle" bind:this={trigger} aria-controls="navigation" aria-expanded={open}
    aria-label={tr('Menu')} onclick={toggle}><Icon name={open?'close':'menu'} size={22}/></button>
  <a class="brand" href="#top" onclick={e=>{
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
    e.preventDefault()
    open=false
    jump('top')
  }}>
    <span><Icon name="layers" size={23}/></span>StackLens
  </a>
  <a class="guide" href="https://akitotsukahara.github.io/stacklens/docs/" target="_blank" rel="noopener noreferrer" hreflang="ja">
    <Icon name="book"/>{tr('User guide')}<Icon name="external" size={14}/>
  </a>
  <button class="language" onclick={switchLanguage} lang={language.code === 'ja' ? 'en' : 'ja'}>
    {language.code === 'ja' ? 'English' : '日本語'}
  </button>
</header>
{#if open}<button class="shade" tabindex="-1" aria-label={tr('Close menu')} onclick={close}></button>{/if}
<nav id="navigation" class={{open}} aria-label={tr('Dashboard sections')} onfocusout={e=>{
  if (open && e.relatedTarget instanceof Node && !e.currentTarget.contains(e.relatedTarget) && e.relatedTarget !== trigger) open=false
}}>
  <div class="sections">
  {@render link('top',tr('Dashboard'),'grid',count)}
  <h2>{tr('This device')}</h2>
  {@render link('os','macOS','device')}
  {@render link('composer','Composer','code')}
  {@render link('runtimes',tr('Runtime support'),'clock')}
  {@render link('inventory',tr('Installed packages'),'box')}
  <h2>{tr('Projects and dependencies')}</h2>
  {@render link('projects',tr('Local projects'),'folder')}
  {@render link('github',tr('GitHub · optional'),'branch',issues)}
  {#if sections.has('dependencies')}
    <div role="group" aria-label={tr('Browse vulnerabilities')}>
      {@render link('dependencies',tr('Dependency vulnerabilities'),'shield')}
      <div class="sub">
        {@render link('packages',tr('Search packages'),'list')}
        {@render link('impact',tr('By product'),'layers')}
      </div>
    </div>
  {/if}
  {#if ['changes','rechecks','decisions','package-history','export'].some(id=>sections.has(id))}
    <h2>{tr('History and export')}</h2>
    {@render link('changes',tr('Package changes'),'changes')}
    {@render link('rechecks',tr('Recheck history'),'history')}
    {@render link('decisions',tr('Decision history'),'check')}
    {@render link('package-history',tr('Package decisions'),'list')}
    {@render link('export',tr('Export device inventory (SBOM)'),'export')}
  {/if}
  </div>
  <div class="management" role="group" aria-label={tr('Management')}>
  {@render link('sources',tr('Public data'),'database')}
  {@render link('settings',tr('Settings and privacy'),'settings')}
  </div>
</nav>

<style>
  header, nav { box-sizing:border-box; background:white; position:fixed; z-index:4; color:#344650 }
  header { inset:0 0 auto; height:var(--bar); border-bottom:1px solid var(--line); display:flex; align-items:center; gap:1.5rem; padding:0 2rem 0 1.5rem }
  a,button { display:flex; align-items:center; gap:.5rem; font:inherit; font-weight:550; font-size:.895rem; color:inherit; text-decoration:none; cursor:pointer }
  button { border:0; background:none; padding:.5rem 0 }
  .brand { font-size:1.28rem; font-weight:730; letter-spacing:-.045em; color:#132f32 }
  .brand span { background:#006d5c; color:white; display:grid; place-items:center; width:2rem; height:2rem; border-radius:.65rem }
  .guide { margin-left:auto }
  .guide:hover,.language:hover { color:var(--accent); text-decoration:underline }
  .language { border-left:1px solid var(--line); padding-left:1.5rem }
  nav { top:var(--bar); left:0; bottom:0; width:var(--rail); box-sizing:border-box; display:flex;flex-direction:column;padding:0; overflow:hidden; border-right:1px solid var(--line); overscroll-behavior:contain }
  .sections {overflow-y:auto; padding:1rem; min-height:0; flex:1; overscroll-behavior:contain}
  .management {padding:.5rem 1rem; border-top:1px solid var(--line)}
  .sub {display:flex; flex-wrap:wrap; margin-left:1.5rem}
  .sub a {font-size:.81rem; padding:.5rem; min-height:2rem}
  .sub :global(svg) {display:none}
  nav a { padding:.5rem 1rem; border-radius:.5rem; gap:.5rem; font-size:.875rem; min-height:2.5rem; box-sizing:border-box }
  nav a:hover { background:#f2f6f6 }
  nav [aria-current] { background:#e0f3ec; color:#006451; font-weight:700 }
  nav span { margin-left:auto; font-size:.78rem; background:#e6edee; padding:0 .5rem; border-radius:.45rem }
  nav [aria-current] span { background:#fff }
  h2 { font-size:.74rem; font-weight:600; color:#62757f; margin:1rem 1rem .5rem; letter-spacing:.03em }
  .toggle,.shade { display:none }
  @media(max-width:54rem) {
    header { padding:0 1rem; gap:1rem }
    nav { display:none; width:min(90vw,18rem) }
    nav.open {display:flex}
    .toggle { display:block }
    .shade { display:block; position:fixed; inset:var(--bar) 0 0; z-index:3; background:#14263360; width:100% }
    .language { padding-left:1rem }
  }
  @media(max-width:31rem) {
    header { gap:.5rem; padding:0 .5rem }
    .guide :global(svg),.brand span { display:none }
    .brand { font-size:1.1rem }
    .guide,.language { font-size:.8rem }
    .language { padding-left:.5rem }
  }
</style>
