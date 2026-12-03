<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  // Shown in a corner while the screen recorder runs. The window itself is
  // excluded from every capture, so this never ends up in a video.
  let since = $state(Date.now());
  let now = $state(Date.now());

  const elapsed = $derived(Math.max(0, Math.floor((now - since) / 1000)));
  const label = $derived.by(() => {
    const h = Math.floor(elapsed / 3600);
    const m = Math.floor((elapsed % 3600) / 60);
    const s = elapsed % 60;
    const pad = (n) => String(n).padStart(2, '0');
    return h ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  });

  onMount(() => {
    invoke('get_status').then((s) => { if (s?.recordingSince) since = s.recordingSince; }).catch(() => {});
    const id = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(id);
  });
</script>

<div class="pill">
  <span class="dot"></span>
  <span class="time">{label}</span>
</div>

<style>
  :global(*) { box-sizing: border-box; }
  :global(body) { font-family: 'Segoe UI Variable Display', 'Segoe UI', system-ui, sans-serif; user-select: none; }
  .pill {
    position: fixed; left: 4px; top: 4px; height: 32px; padding: 0 14px 0 11px;
    display: inline-flex; align-items: center; gap: 9px;
    border-radius: 999px; color: #fff; font-weight: 700; font-size: 14px; letter-spacing: 0.4px;
    background: rgb(14 14 18 / 0.72); border: 1px solid rgb(255 255 255 / 0.14);
    box-shadow: 0 6px 18px -6px rgb(0 0 0 / 0.6);
    animation: in 380ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
  }
  .dot { width: 11px; height: 11px; border-radius: 50%; background: #ff2d4a; box-shadow: 0 0 0 0 rgb(255 45 74 / 0.7); animation: pulse 1.4s ease-in-out infinite; }
  .time { font-variant-numeric: tabular-nums; text-shadow: 0 1px 2px rgb(0 0 0 / 0.5); }
  @keyframes pulse {
    0% { box-shadow: 0 0 0 0 rgb(255 45 74 / 0.65); opacity: 1; }
    60% { box-shadow: 0 0 0 7px rgb(255 45 74 / 0); opacity: 0.75; }
    100% { box-shadow: 0 0 0 0 rgb(255 45 74 / 0); opacity: 1; }
  }
  @keyframes in { from { transform: scale(0.6); opacity: 0; } }
</style>
