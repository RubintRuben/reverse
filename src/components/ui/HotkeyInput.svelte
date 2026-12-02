<script>
  import { app, api } from '../../lib/state.svelte.js';
  import { prettyKey } from '../../lib/i18n.js';
  let { value = $bindable(''), onchange, error = false } = $props();
  let recording = $state(false);
  const MODS = ['Control', 'Shift', 'Alt', 'Meta'];

  async function start() {
    recording = true;
    await api.suspendHotkeys(true);
  }
  async function stop() {
    recording = false;
    await api.suspendHotkeys(false);
  }
  function key(e) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') return stop();
    if (MODS.includes(e.key)) return;
    const parts = [];
    if (e.ctrlKey) parts.push('Control');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    if (e.metaKey) parts.push('Super');
    parts.push(e.code);
    value = parts.join('+');
    onchange?.(value);
    stop();
  }
</script>

<svelte:window onkeydown={key} />

<button class="hk" class:rec={recording} class:err={error} onclick={() => (recording ? stop() : start())} onblur={() => recording && stop()}>
  {#if recording}
    <span class="dot"></span>{app.t('pressKeys')}
  {:else if value}
    {#each prettyKey(value).split(' + ') as k, i}
      {#if i}<span class="plus">+</span>{/if}<span class="kbd">{k}</span>
    {/each}
  {:else}
    <span class="faint">{app.t('notSet')}</span>
  {/if}
</button>

<style>
  .hk {
    min-width: 160px; height: 38px; display: inline-flex; align-items: center; justify-content: center; gap: 5px; padding: 0 12px;
    border-radius: 10px; background: var(--surface-2); border: 1px dashed var(--border-2);
    transition: border-color 200ms, background 200ms, box-shadow 200ms;
  }
  .hk:hover { border-color: var(--accent); }
  .rec { border-style: solid; border-color: var(--accent); box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 20%, transparent); color: var(--accent); font-weight: 600; }
  .err { border-color: var(--danger); }
  .plus { color: var(--text-3); font-size: 12px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--danger); animation: pulse 1s infinite; margin-right: 4px; }
</style>
