<script>
  import Icon from './Icon.svelte';
  let { label, hint = '', icon = null, children, vertical = false, disabled = false } = $props();
</script>

<div class="row" class:vertical class:disabled>
  <div class="text">
    <div class="label">
      {#if icon}<span class="ic"><Icon name={icon} size={16} /></span>{/if}
      {label}
    </div>
    {#if hint}<div class="hint">{hint}</div>{/if}
  </div>
  <div class="ctl">{@render children?.()}</div>
</div>

<style>
  .row {
    display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 14px 18px;
    border-top: 1px solid var(--border); transition: opacity 200ms, background 200ms;
  }
  .row:first-child { border-top: 0; }
  .row.vertical { flex-direction: column; align-items: stretch; gap: 12px; }
  .row.disabled { opacity: 0.45; pointer-events: none; }
  .text { min-width: 0; flex: 1; }
  .label { font-weight: 600; display: flex; align-items: center; gap: 8px; }
  .ic { display: flex; color: var(--text-3); }
  .hint { margin-top: 2px; font-size: 12.5px; color: var(--text-2); max-width: 520px; }
  .ctl { flex: none; display: flex; align-items: center; gap: 10px; max-width: 62%; flex-wrap: wrap; justify-content: flex-end; }
  .vertical .ctl { max-width: 100%; justify-content: flex-start; }
</style>
