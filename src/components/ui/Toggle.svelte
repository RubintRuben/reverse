<script>
  let { checked = $bindable(false), onchange, disabled = false, label = '' } = $props();
  function flip() {
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button class="toggle" class:on={checked} {disabled} role="switch" aria-checked={checked} aria-label={label} onclick={flip}>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    position: relative; width: 44px; height: 26px; border-radius: 99px; flex: none;
    background: var(--surface-3); border: 1px solid var(--border-2);
    transition: background 260ms var(--ease), border-color 260ms var(--ease), box-shadow 260ms var(--ease);
  }
  .toggle.on { background: var(--grad); border-color: transparent; box-shadow: 0 4px 14px -6px var(--accent); }
  .toggle:disabled { opacity: 0.45; cursor: default; }
  .knob {
    position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 50%;
    background: #fff; box-shadow: 0 2px 6px rgb(0 0 0 / 0.3);
    transition: transform 320ms var(--spring), width 160ms var(--ease);
  }
  .toggle:active .knob { width: 22px; }
  .on .knob { transform: translateX(18px); }
  .on:active .knob { transform: translateX(14px); }
</style>
