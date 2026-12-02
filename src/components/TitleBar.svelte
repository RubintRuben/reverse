<script>
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import Icon from './ui/Icon.svelte';
  import { app } from '../lib/state.svelte.js';

  const win = getCurrentWindow();
  let maximized = $state(false);
  onMount(() => {
    win.isMaximized().then((m) => (maximized = m));
    const un = win.onResized(async () => (maximized = await win.isMaximized()));
    return () => un.then((f) => f());
  });
</script>

<header class="bar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src="/logo.svg" alt="" width="20" height="20" />
    <span data-tauri-drag-region>Reverse</span>
  </div>
  <div class="ctl">
    <button title={app.t('minimize')} onclick={() => win.minimize()}><Icon name="winMin" size={14} stroke={1.6} /></button>
    <button title={app.t('maximize')} onclick={() => win.toggleMaximize()}>
      <Icon name={maximized ? 'winRestore' : 'winMax'} size={13} stroke={1.6} />
    </button>
    <button class="close" title={app.t('close')} onclick={() => win.close()}><Icon name="x" size={15} stroke={1.6} /></button>
  </div>
</header>

<style>
  .bar {
    position: relative; z-index: 5; height: 38px; flex: none; display: flex; align-items: center; justify-content: space-between;
    padding-left: 14px;
  }
  .brand { display: flex; align-items: center; gap: 9px; font-weight: 700; font-size: 13px; letter-spacing: 0.2px; color: var(--text-2); }
  .brand img { pointer-events: none; }
  .ctl { display: flex; height: 100%; }
  .ctl button {
    width: 46px; height: 100%; display: grid; place-items: center; color: var(--text-2);
    transition: background 150ms, color 150ms;
  }
  .ctl button:hover { background: var(--hover); color: var(--text); }
  .ctl .close:hover { background: #e81123; color: #fff; }
</style>
