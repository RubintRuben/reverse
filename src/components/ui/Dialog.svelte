<script>
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  let { title, onclose, children, actions, width = '420px' } = $props();
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose?.()} />

<div class="scrim" role="presentation" transition:fade={{ duration: 180 }} onpointerdown={(e) => e.target === e.currentTarget && onclose?.()}>
  <div class="dlg" style="width:{width}" transition:scale={{ duration: 260, start: 0.94, easing: cubicOut }} role="dialog" aria-modal="true">
    {#if title}<h3>{title}</h3>{/if}
    <div class="content">{@render children?.()}</div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 200; background: var(--scrim); backdrop-filter: blur(6px); display: grid; place-items: center; }
  .dlg {
    max-width: calc(100vw - 40px); padding: 22px; border-radius: 18px; background: var(--surface);
    border: 1px solid var(--border-2); box-shadow: var(--shadow-lg);
  }
  h3 { margin: 0 0 10px; font-size: 17px; }
  .content { color: var(--text-2); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
