import './app.css';
import './wp.css';
import './minecraft.css';
import { mount } from 'svelte';
import App from './App.svelte';

// Browser-only design preview with fake data (stripped from production builds).
if (import.meta.env.DEV && !window.__TAURI_INTERNALS__) {
  (await import('./lib/devmock.js')).installMocks();
}

mount(App, { target: document.getElementById('app') });
