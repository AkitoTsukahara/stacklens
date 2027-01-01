import type { Component } from 'svelte'
import { createInertiaApp } from '@inertiajs/svelte'
import Dashboard from './Dashboard.svelte'

void createInertiaApp({
  resolve(name) {
    if (name !== 'Dashboard') throw new Error('Unknown page')
    // Inertia erases page-specific props at the resolver boundary.
    return { default: Dashboard as Component }
  },
})
