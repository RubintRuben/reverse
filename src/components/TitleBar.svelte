<script>
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import { app } from '../lib/state.svelte.js';

  const win = getCurrentWindow();
  let maximized = $state(false);

  async function sync() {
    maximized = await win.isMaximized();
    // Square corners when maximized, rounded otherwise.
    document.documentElement.toggleAttribute('data-max', maximized);
  }
  onMount(() => {
    sync();
    const un = win.onResized(sync);
    return () => un.then((f) => f());
  });
</script>

<header class="bar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src="/logo.svg" alt="" width="20" height="20" />
    <span data-tauri-drag-region>Reverse</span>
  </div>
  <div class="ctl">
    <button class="min" title={app.t('minimize')} aria-label={app.t('minimize')} onclick={() => win.minimize()}>
      <Icon name="winMin" size={16} stroke={1.8} />
    </button>
    <button class="max" title={app.t('maximize')} aria-label={app.t('maximize')} onclick={() => win.toggleMaximize()}>
      {#key maximized}
        <span class="swap"><Icon name={maximized ? 'winRestore' : 'winMax'} size={16} stroke={1.7} /></span>
      {/key}
    </button>
    <button class="close" title={app.t('close')} aria-label={app.t('close')} onclick={() => win.close()}>
      <Icon name="winClose" size={16} stroke={1.8} />
    </button>
  </div>
</header>

<style>
  .bar {
    position: relative; z-index: 5; height: 42px; flex: none; display: flex; align-items: center; justify-content: space-between;
    padding: 0 8px 0 16px;
  }
  .brand { display: flex; align-items: center; gap: 9px; font-weight: 700; font-size: 13px; letter-spacing: 0.2px; color: var(--text-2); }
  .brand img { pointer-events: none; }
  .ctl { display: flex; gap: 4px; }
  .ctl button {
    width: 34px; height: 28px; border-radius: 9px; display: grid; place-items: center; color: var(--text-2);
    transition: background 160ms var(--ease), color 160ms var(--ease), transform 160ms var(--ease);
  }
  .ctl button:hover { background: var(--hover); color: var(--text); }
  .ctl button:active { transform: scale(0.92); }
  .ctl button :global(svg) { transition: transform 260ms var(--spring); }
  .min:hover :global(svg) { transform: translateY(1.5px); }
  .max:hover :global(svg) { transform: scale(1.1); }
  .ctl .close:hover { background: #ff4060; color: #fff; }
  .close:hover :global(svg) { transform: rotate(90deg); }
  .swap { display: grid; animation: swap 260ms var(--spring); }
  @keyframes swap { from { opacity: 0; transform: scale(0.6) rotate(-20deg); } }
</style>
