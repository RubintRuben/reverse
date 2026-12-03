<script>
  import { onMount } from 'svelte';
  import { fly, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { pageIn, bodyIn } from './lib/motion.js';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { app, init } from './lib/state.svelte.js';
  import TitleBar from './components/TitleBar.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import Library from './components/Library.svelte';
  import Settings from './components/Settings.svelte';
  import Viewer from './components/Viewer.svelte';
  import Toasts from './components/Toasts.svelte';
  import UpdateBanner from './components/UpdateBanner.svelte';
  import Onboarding from './components/Onboarding.svelte';
  import Dialogs from './components/Dialogs.svelte';
  import Background from './components/Background.svelte';

  onMount(async () => {
    try {
      await init();
    } finally {
      // The window is created hidden so it never flashes unstyled.
      requestAnimationFrame(() => getCurrentWindow().show());
    }
  });

  const anim = $derived(app.settings?.animations !== false);
  const d = (ms) => (anim ? ms : 0);
</script>

<div class="shell">
  {#if app.ready}<Background />{/if}
  <div class="glow g1"></div>
  <div class="glow g2"></div>
  <TitleBar />
  {#if app.ready}
    <div class="body" in:bodyIn={{ duration: d(300) }}>
      <Sidebar />
      <main>
        <UpdateBanner />
        {#key app.page}
          <div class="page" in:pageIn={{ y: 14, duration: d(360), easing: cubicOut }}>
            {#if app.page === 'settings'}
              <Settings />
            {:else}
              <Library />
            {/if}
          </div>
        {/key}
      </main>
    </div>
    {#if app.viewer}
      <Viewer id={app.viewer} />
    {/if}
    {#if !app.settings.onboarded}
      <Onboarding />
    {/if}
  {/if}
  {#if app.ready}<Dialogs />{/if}
  <Toasts />
</div>

<style>
  .shell {
    position: relative; height: 100%; display: flex; flex-direction: column; overflow: hidden; contain: paint;
    background: var(--bg); border-radius: 14px; border: 1px solid color-mix(in srgb, var(--text) 13%, transparent);
    transition: border-radius 180ms var(--ease);
  }
  :global(html[data-max]) .shell { border-radius: 0; border-color: transparent; }
  .glow {
    position: absolute; pointer-events: none; border-radius: 50%; filter: blur(80px); z-index: 0;
    transition: background 600ms var(--ease);
  }
  .g1 { width: 560px; height: 420px; top: -200px; right: -120px; background: var(--glow-1); }
  .g2 { width: 520px; height: 420px; bottom: -260px; left: 120px; background: var(--glow-2); }
  :global([data-wp]) .glow { display: none; }
  :global([data-wp]) .shell { background: #000; }
  .body { position: relative; z-index: 1; flex: 1; display: flex; min-height: 0; }
  main { flex: 1; min-width: 0; display: flex; flex-direction: column; position: relative; }
  .page { flex: 1; min-height: 0; display: flex; flex-direction: column; }
</style>
