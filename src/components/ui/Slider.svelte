<script>
  let { value = $bindable(0), min = 0, max = 100, step = 1, onchange, oninput, format = (v) => v, width = '220px' } = $props();
  const pct = $derived(((value - min) / (max - min)) * 100);
</script>

<div class="slider" style="width:{width}">
  <input
    type="range"
    {min}
    {max}
    {step}
    bind:value
    style="--f:{pct / 100}"
    oninput={() => oninput?.(+value)}
    onchange={() => onchange?.(+value)} />
  <span class="val">{format(value)}</span>
</div>

<style>
  .slider { display: flex; align-items: center; gap: 12px; }
  .val { min-width: 64px; text-align: right; font-variant-numeric: tabular-nums; font-weight: 600; font-size: 13px; color: var(--text-2); }
  input {
    -webkit-appearance: none; appearance: none; flex: 1; height: 6px; border-radius: 99px; outline: none; cursor: pointer;
    --stop: calc(9px + (100% - 18px) * var(--f));
    background: linear-gradient(90deg, var(--accent), var(--accent-2) var(--stop), var(--surface-3) var(--stop));
  }
  input::-webkit-slider-thumb {
    -webkit-appearance: none; width: 18px; height: 18px; border-radius: 50%; background: #fff;
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 30%, transparent), 0 2px 6px rgb(0 0 0 / 0.35);
    transition: transform 200ms var(--spring), box-shadow 200ms;
  }
  input:hover::-webkit-slider-thumb { transform: scale(1.12); }
  input:active::-webkit-slider-thumb { transform: scale(0.95); box-shadow: 0 0 0 7px color-mix(in srgb, var(--accent) 25%, transparent); }
</style>
