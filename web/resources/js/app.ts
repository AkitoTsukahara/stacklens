import type { Component } from 'svelte'
import { createInertiaApp } from '@inertiajs/svelte'
import Dashboard from './Dashboard.svelte'

// Register before Inertia. A return from a finding to the same in-memory
// list should use the hashchange handler without remounting Dashboard.
window.addEventListener('popstate', event => {
  const detail = document.querySelector<HTMLElement>('[data-panel="dependency-detail"]')
  if (!detail) return
  if ((!detail.hidden && location.href === detail.dataset.origin) ||
      (detail.hidden && location.hash === '#dependency-detail' &&
        location.href.split('#')[0] === detail.dataset.origin?.split('#')[0])) {
    event.stopImmediatePropagation()
  }
})

void createInertiaApp({
  resolve(name) {
    if (name !== 'Dashboard') throw new Error('Unknown page')
    // Inertia erases page-specific props at the resolver boundary.
    return { default: Dashboard as Component }
  },
})
