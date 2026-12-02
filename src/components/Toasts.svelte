<script>
  import { fly } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import Icon from './ui/Icon.svelte';
  import { app, dismissToast, fileSrc } from '../lib/state.svelte.js';
  const icon = { success: 'check', error: 'info', info: 'info' };
</script>

<div class="toasts">
  {#each app.toasts as tt (tt.id)}
    <button
      class="toast {tt.variant}"
      animate:flip={{ duration: 260 }}
      in:fly={{ x: 40, duration: 380, easing: cubicOut }}
      out:fly={{ x: 40, duration: 220 }}
      onclick={() => dismissToast(tt.id)}>
      {#if tt.thumb}
        <img src={fileSrc(tt.thumb)} alt="" />
      {:else}
        <span class="ic"><Icon name={icon[tt.variant] ?? 'info'} size={15} stroke={2.6} /></span>
      {/if}
      <span class="txt">{tt.text}</span>
    </button>
  {/each}
</div>

<style>
  .toasts { position: fixed; right: 18px; bottom: 18px; z-index: 400; display: flex; flex-direction: column; gap: 8px; align-items: flex-end; pointer-events: none; }
  .toast {
    pointer-events: auto; display: flex; align-items: center; gap: 10px; max-width: 380px; padding: 8px 14px 8px 8px; border-radius: 14px;
    background: var(--glass); backdrop-filter: blur(18px); border: 1px solid var(--border-2); box-shadow: var(--shadow-lg); text-align: left;
  }
  .ic { width: 28px; height: 28px; border-radius: 9px; display: grid; place-items: center; background: var(--surface-3); flex: none; }
  .success .ic { background: color-mix(in srgb, var(--success) 22%, transparent); color: var(--success); }
  .error .ic { background: color-mix(in srgb, var(--danger) 22%, transparent); color: var(--danger); }
  img { width: 64px; height: 36px; object-fit: cover; border-radius: 7px; flex: none; }
  .txt { font-weight: 600; font-size: 13px; }
</style>
