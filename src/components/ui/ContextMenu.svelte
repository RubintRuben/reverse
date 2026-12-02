<script>
  import { scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  let { x, y, items = [], onclose } = $props();
  let el = $state();
  let pos = $state({ x: 0, y: 0 });
  $effect(() => {
    const w = el?.offsetWidth ?? 200;
    const h = el?.offsetHeight ?? 200;
    pos = { x: Math.min(x, window.innerWidth - w - 8), y: Math.min(y, window.innerHeight - h - 8) };
  });
</script>

<svelte:window
  onpointerdown={(e) => el && !el.contains(e.target) && onclose()}
  onkeydown={(e) => e.key === 'Escape' && onclose()}
  onblur={onclose}
  onwheel={onclose} />

<div class="menu" bind:this={el} style="left:{pos.x}px; top:{pos.y}px" transition:scale={{ duration: 150, start: 0.95, easing: cubicOut }}>
  {#each items as it}
    {#if it === '-'}
      <div class="sep"></div>
    {:else}
      <button class:danger={it.danger} onclick={() => { onclose(); it.run(); }}>
        <Icon name={it.icon} size={15} />{it.label}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed; z-index: 300; min-width: 200px; padding: 5px; border-radius: 12px; background: var(--surface);
    border: 1px solid var(--border-2); box-shadow: var(--shadow-lg); transform-origin: top left;
  }
  button { width: 100%; display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 8px; text-align: left; transition: background 120ms; }
  button:hover { background: var(--hover); }
  button :global(svg) { color: var(--text-3); }
  .danger { color: var(--danger); }
  .danger :global(svg) { color: var(--danger); }
  .sep { height: 1px; margin: 4px 6px; background: var(--border); }
</style>
