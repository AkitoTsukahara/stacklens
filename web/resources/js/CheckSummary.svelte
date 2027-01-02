<script lang="ts">
  import type {Checks} from './checks'
  import type {PackageCheck} from './Packages.svelte'
  import {tr,language} from './i18n.svelte'
  let {checks,observed,attemptedAt,latestProject,groups,unchecked,showIncomplete,projectCount,clearScope}:{
    clearScope:()=>void,observed:boolean,checks:Checks,attemptedAt:number|null,projectCount:number,latestProject:number|null,groups:number,
    unchecked:PackageCheck[],showIncomplete:()=>void
  }=$props()
  const last=$derived(Math.max(0,...checks.sources.map(s=>s.syncedAt??0)))
  const date=(at:number|null)=>at ? new Date(at*1000).toLocaleString(language.code,{dateStyle:'short',timeStyle:'short'}) : tr('Not started')
</script>
<section aria-label={tr('Check next steps')}>
  <div class="steps">
    <a href="#os">{tr('Device scan')}<small>{attemptedAt ? (observed?tr('Last device scan ·'):tr('Last scan attempt failed ·'))+' '+date(attemptedAt) : tr('No device scans yet. Results stay on this Mac.')}</small></a>
    <a href="#projects">{tr('Project scan')}<small>{latestProject ? tr('Last project scan')+' · '+date(latestProject) : projectCount ? tr('No project scans yet') : tr('Optional · selected folders')}</small></a>
    <a href="#sources">{tr('Public data')}<small>{tr('Most recent sync')} · {date(last)} · {checks.sources.filter(s=>s.syncedAt!==null).length}/{checks.sources.length}</small></a>
  </div>
  <div class="totals">
    {#if !groups && (!observed || checks.os?.incomplete || unchecked.length)}<span>{tr('Results cover completed checks only.')}</span>{/if}
    <span>{tr('Action groups')} <b>{groups}</b></span>
    <span>{tr('Findings to review')} <b>{checks.priorities.filter(i=>!i.hold).length}</b></span>
    <a href="#dependencies" onclick={clearScope}>{tr('Dependency advisories')} <b>{checks.overview?.length??0}</b></a>
    {#if unchecked.length}<button onclick={showIncomplete}>{tr('Unverified packages')} · {unchecked.length}</button>{/if}
  </div>
</section>
<style>
  section {background:white;border:1px solid var(--line);padding:1rem;border-radius:1rem;font-size:.875rem;margin:0 0 1.5rem}
  .steps,.totals {display:flex;flex-wrap:wrap;gap:1rem;align-items:center}
  .steps a {flex:1 1 12rem;font-weight:650}
  small {display:block;color:#506575;font-size:.79rem;font-weight:400;margin-top:.5rem}
  .totals {margin-top:1rem;border-top:1px solid var(--line);padding-top:1rem;color:#405661}
  a,button {color:#006859}
  a {text-decoration:none}
  a:hover {text-decoration:underline}
  button {color:#8a3d04;background:#fff2da;padding:.5rem 1rem;font:inherit;border:none;font-weight:600;border-radius:.5rem;cursor:pointer}
  @media(max-width:36rem){.steps a {flex-basis:100%;display:flex;justify-content:space-between;gap:.5rem}small{margin:0;text-align:right}.totals{gap:.5rem 1rem}}
</style>
