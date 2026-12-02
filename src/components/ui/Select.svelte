<script>
  import { scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  let { options = [], value = $bindable(), onchange, width = '240px', placeholder = '' } = $props();
  let open = $state(false);
  let root = $state();
  let up = $state(false);
  const current = $derived(options.find((o) => o.value === value));

  function toggle() {
    if (!open && root) {
      const r = root.getBoundingClientRect();
      up = window.innerHeight - r.bottom < Math.min(320, options.length * 40 + 20);
    }
    open = !open;
  }
  function pick(o) {
    if (o.disabled) return;
    value = o.value;
    open = false;
    onchange?.(o.value);
  }
  function outside(e) {
    if (open && root && !root.contains(e.target)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={(e) => e.key === 'Escape' && (open = false)} />

<div class="sel" bind:this={root} style="width:{width}">
  <button class="trigger" class:open onclick={toggle}>
    <span class="label">{current?.label ?? placeholder}</span>
    <span class="chev"><Icon name="down" size={16} /></span>
  </button>
  {#if open}
    <div class="menu" class:up transition:scale={{ duration: 180, start: 0.96, easing: cubicOut }}>
      {#each options as o}
        <button class="opt" class:picked={o.value === value} disabled={o.disabled} onclick={() => pick(o)}>
          <span class="txt">
            <span>{o.label}</span>
            {#if o.hint}<span class="hint">{o.hint}</span>{/if}
          </span>
          {#if o.value === value}<Icon name="check" size={15} />{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .sel { position: relative; max-width: 100%; }
  .trigger {
    width: 100%; height: 36px; display: flex; align-items: center; justify-content: space-between; gap: 8px;
    padding: 0 10px 0 12px; border-radius: 10px; background: var(--surface-2); border: 1px solid var(--border);
    transition: border-color var(--dur) var(--ease), background var(--dur);
  }
  .trigger:hover { border-color: var(--border-2); }
  .trigger.open { border-color: var(--accent); }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
  .chev { display: flex; color: var(--text-3); transition: transform 250ms var(--ease); }
  .open .chev { transform: rotate(180deg); }
  .menu {
    position: absolute; z-index: 50; top: calc(100% + 6px); left: 0; min-width: 100%; max-height: 320px; overflow: auto;
    padding: 5px; border-radius: 12px; background: var(--surface); border: 1px solid var(--border-2);
    box-shadow: var(--shadow-lg); transform-origin: top center;
  }
  .menu.up { top: auto; bottom: calc(100% + 6px); transform-origin: bottom center; }
  .opt {
    width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 8px; text-align: left;
    padding: 8px 10px; border-radius: 8px; transition: background 120ms;
  }
  .opt:hover { background: var(--hover); }
  .opt.picked { color: var(--accent); font-weight: 600; }
  .opt:disabled { opacity: 0.4; cursor: default; }
  .txt { display: flex; flex-direction: column; min-width: 0; }
  .hint { font-size: 11.5px; color: var(--text-3); font-weight: 400; }
</style>
