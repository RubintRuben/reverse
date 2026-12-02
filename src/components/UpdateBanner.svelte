<script>
  import { onMount } from 'svelte';
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './ui/Icon.svelte';
  import { app } from '../lib/state.svelte.js';
  import { checkForUpdate, installUpdate, dismissUpdate } from '../lib/updater.svelte.js';

  onMount(() => {
    if (app.settings.checkUpdates) {
      const h = setTimeout(() => checkForUpdate(false), 2500);
      return () => clearTimeout(h);
    }
  });
  const u = $derived(app.update);
</script>

{#if u}
  <div class="wrap" transition:slide={{ duration: 360, easing: cubicOut }}>
    <div class="banner">
      <span class="ic"><Icon name="up" size={16} stroke={2.5} /></span>
      <div class="txt">
        <b>{app.t('updateAvailable', { v: u.version })}</b>
        <span>{app.t('updateHint')}</span>
      </div>
      {#if u.progress !== null}
        <div class="bar"><span style="width:{Math.round(u.progress * 100)}%"></span></div>
        <span class="pct">{app.t('updating', { p: Math.round(u.progress * 100) })}</span>
      {:else}
        <button class="btn sm ghost" onclick={dismissUpdate}>{app.t('later')}</button>
        <button class="btn sm primary" onclick={installUpdate}>{app.t('updateNow')}</button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .wrap { padding: 0 28px 10px; }
  .banner {
    display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 14px;
    background: linear-gradient(90deg, color-mix(in srgb, var(--accent) 18%, var(--surface)), var(--surface));
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
  }
  .ic { width: 30px; height: 30px; border-radius: 9px; display: grid; place-items: center; background: var(--grad); color: var(--on-accent); flex: none; animation: bob 2s ease-in-out infinite; }
  @keyframes bob { 50% { transform: translateY(-2px); } }
  .txt { flex: 1; display: flex; flex-direction: column; font-size: 13px; min-width: 0; }
  .txt span { color: var(--text-2); font-size: 12px; }
  .bar { width: 160px; height: 6px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--grad); transition: width 200ms linear; }
  .pct { font-size: 12px; font-weight: 600; min-width: 110px; }
</style>
