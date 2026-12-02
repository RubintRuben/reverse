<script>
  let { options = [], value = $bindable(), onchange, size = 'md' } = $props();
  let el = $state();
  let ind = $state({ x: 0, w: 0, ready: false });

  function measure() {
    if (!el) return;
    const btn = [...el.querySelectorAll('button')].find((b) => b.dataset.v === String(value));
    if (btn) ind = { x: btn.offsetLeft, w: btn.offsetWidth, ready: true };
    else ind = { ...ind, w: 0 };
  }
  $effect(() => {
    value;
    options;
    requestAnimationFrame(measure);
  });
  $effect(() => {
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });
  function pick(v) {
    value = v;
    onchange?.(v);
  }
</script>

<div class="seg {size}" bind:this={el}>
  <span class="ind" class:ready={ind.ready} style="transform: translateX({ind.x}px); width: {ind.w}px"></span>
  {#each options as o}
    <button data-v={String(o.value)} class:active={o.value === value} disabled={o.disabled} onclick={() => pick(o.value)} title={o.title ?? ''}>
      {o.label}
    </button>
  {/each}
</div>

<style>
  .seg {
    position: relative; display: inline-flex; padding: 3px; gap: 2px; border-radius: 11px;
    background: var(--surface-2); border: 1px solid var(--border); max-width: 100%;
  }
  .ind {
    position: absolute; top: 3px; bottom: 3px; left: 0; border-radius: 8px;
    background: var(--surface); box-shadow: 0 2px 8px -2px rgb(0 0 0 / 0.35), inset 0 0 0 1px var(--border-2);
    opacity: 0;
  }
  .ind.ready { opacity: 1; transition: transform 340ms var(--spring), width 340ms var(--spring); }
  button {
    position: relative; z-index: 1; height: 30px; padding: 0 13px; border-radius: 8px; white-space: nowrap;
    font-size: 13px; font-weight: 600; color: var(--text-2); transition: color 200ms var(--ease);
  }
  button:hover { color: var(--text); }
  button.active { color: var(--text); }
  button:disabled { opacity: 0.4; cursor: default; }
  .sm button { height: 26px; padding: 0 10px; font-size: 12.5px; }
</style>
