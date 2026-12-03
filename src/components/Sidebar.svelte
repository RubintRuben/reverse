<script>
  import { slide } from 'svelte/transition';
  import Icon from './ui/Icon.svelte';
  import { app, api, setSetting } from '../lib/state.svelte.js';
  import { prettyKey, fmtLength } from '../lib/i18n.js';

  const nav = [
    { id: 'library', icon: 'grid', key: 'library' },
    { id: 'settings', icon: 'gear', key: 'settings' },
  ];
  const st = $derived(app.status);
  const state = $derived(st?.state ?? 'off');
  const label = $derived(
    state === 'recording' ? app.t('recording') : state === 'starting' ? app.t('starting') : state === 'error' ? app.t('error') : app.t('recordingOff'),
  );
  // Screen recorder timer
  let now = $state(Date.now());
  const recSince = $derived(st?.recordingSince ?? null);
  $effect(() => {
    if (!recSince) return;
    now = Date.now();
    const id = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(id);
  });
  const recTime = $derived.by(() => {
    if (!recSince) return '';
    const s = Math.max(0, Math.floor((now - recSince) / 1000));
    const p = (n) => String(n).padStart(2, '0');
    return s >= 3600 ? `${Math.floor(s / 3600)}:${p(Math.floor((s % 3600) / 60))}:${p(s % 60)}` : `${p(Math.floor(s / 60))}:${p(s % 60)}`;
  });
  const encName = $derived(
    (st?.encoder || '').replace('h264_', 'H.264 ').replace('hevc_', 'HEVC ').replace('av1_', 'AV1 ').replace('libx264', 'x264 CPU').toUpperCase(),
  );
</script>

<aside>
  <nav>
    {#each nav as n}
      <button class="nav" class:active={app.page === n.id} onclick={() => { app.page = n.id; app.viewer = null; }}>
        <Icon name={n.icon} size={18} />
        <span>{app.t(n.key)}</span>
        {#if n.id === 'library' && app.items.length}<span class="count">{app.items.length}</span>{/if}
      </button>
    {/each}
  </nav>

  <div class="spacer"></div>

  <div class="status {state}">
    <div class="head">
      <span class="dot"></span>
      <span class="lbl">{label}</span>
      <button
        class="pp"
        title={app.settings.bufferEnabled ? app.t('pause') : app.t('resume')}
        onclick={() => setSetting({ bufferEnabled: !app.settings.bufferEnabled })}>
        <Icon name={app.settings.bufferEnabled ? 'pause' : 'play'} size={13} fill />
      </button>
    </div>
    {#if state === 'recording'}
      <div class="meta">{app.t('lastSeconds', { t: fmtLength(st.seconds, app.t) })}</div>
      <div class="meta faint">{st.height}p{st.fps} · {encName}{st.audio ? '' : ' · ' + app.t('noAudio')}</div>
      {#if st.game}
        <div class="game" title={app.t('gameTracked')} transition:slide={{ duration: 220 }}><Icon name="gamepad" size={12} /><span>{st.game}</span></div>
      {/if}
    {:else if state === 'error' && st?.error}
      <div class="meta err" title={st.error}>{st.error}</div>
    {/if}
    <div class="keys">
      <button class="act" onclick={() => api.saveClip()} title={app.t('saveClip')}>
        <Icon name="clip" size={15} /> <span class="kbd">{prettyKey(app.settings.hotkeyClip) || '—'}</span>
      </button>
      <button class="act" onclick={() => api.screenshot()} title={app.t('screenshot')}>
        <Icon name="camera" size={15} /> <span class="kbd">{prettyKey(app.settings.hotkeyScreenshot) || '—'}</span>
      </button>
    </div>
    <button class="rec" class:on={!!recSince} class:busy={st?.recordingSaving} onclick={() => api.toggleRecording()} disabled={st?.recordingSaving}>
      {#if st?.recordingSaving}
        <span class="spin"></span><span class="rl">{app.t('recSaving')}</span>
      {:else if recSince}
        <span class="rdot"></span><span class="rl">{app.t('stopRecording')}</span><span class="rt">{recTime}</span>
      {:else}
        <span class="rdot idle"></span><span class="rl">{app.t('recordScreen')}</span><span class="kbd">{prettyKey(app.settings.hotkeyRecord) || '—'}</span>
      {/if}
    </button>
  </div>
</aside>

<style>
  aside { width: 216px; flex: none; display: flex; flex-direction: column; padding: 8px 12px 14px; gap: 6px; }
  nav { display: flex; flex-direction: column; gap: 3px; }
  .nav {
    position: relative; display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 12px; border-radius: 11px;
    color: var(--text-2); font-weight: 600; transition: background 200ms var(--ease), color 200ms var(--ease);
  }
  .nav:hover { background: var(--hover); color: var(--text); }
  .nav.active { background: var(--surface-2); color: var(--text); box-shadow: inset 0 0 0 1px var(--border); }
  .nav.active::before {
    content: ''; position: absolute; left: -12px; top: 10px; bottom: 10px; width: 3px; border-radius: 0 3px 3px 0; background: var(--grad);
  }
  .nav :global(svg) { transition: transform 300ms var(--spring); }
  .nav:hover :global(svg) { transform: scale(1.1); }
  .count { margin-left: auto; font-size: 11.5px; padding: 1px 7px; border-radius: 99px; background: var(--surface-3); color: var(--text-2); }
  .spacer { flex: 1; }

  .status {
    border-radius: var(--radius); padding: 12px; background: var(--surface); border: 1px solid var(--border);
    display: flex; flex-direction: column; gap: 4px; transition: border-color 400ms var(--ease), box-shadow 400ms var(--ease);
  }
  .status.recording { border-color: color-mix(in srgb, var(--danger) 35%, var(--border)); box-shadow: 0 8px 24px -16px var(--danger); }
  .head { display: flex; align-items: center; gap: 8px; font-weight: 700; font-size: 13px; }
  .dot { width: 9px; height: 9px; border-radius: 50%; background: var(--text-3); flex: none; }
  .recording .dot { background: var(--danger); box-shadow: 0 0 10px var(--danger); animation: pulse 1.6s infinite var(--ease); }
  .starting .dot { background: var(--warning); animation: pulse 0.8s infinite; }
  .error .dot { background: var(--warning); }
  .lbl { flex: 1; }
  .pp {
    width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; background: var(--surface-2); color: var(--text-2);
    transition: background 150ms, color 150ms, transform 120ms;
  }
  .pp:hover { background: var(--surface-3); color: var(--text); }
  .pp:active { transform: scale(0.92); }
  .meta { font-size: 12px; color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta.err { color: var(--warning); white-space: normal; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; }
  .game {
    display: flex; align-items: center; gap: 6px; margin-top: 4px; padding: 4px 8px; border-radius: 8px; font-size: 12px; font-weight: 600;
    background: color-mix(in srgb, var(--accent) 14%, transparent); color: var(--text); min-width: 0;
  }
  .game span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .game :global(svg) { flex: none; color: var(--accent); }
  .keys { display: flex; gap: 6px; margin-top: 8px; }
  .act {
    flex: 1; display: flex; align-items: center; justify-content: center; gap: 6px; height: 34px; border-radius: 9px;
    background: var(--surface-2); color: var(--text-2); transition: background 150ms, color 150ms, transform 120ms;
  }
  .act:hover { background: var(--surface-3); color: var(--text); }
  .act:active { transform: scale(0.96); }
  .act .kbd { height: 20px; font-size: 11px; padding: 0 5px; }
  .rec {
    position: relative; overflow: hidden; display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 10px; margin-top: 2px;
    border-radius: 10px; background: var(--surface-2); color: var(--text-2); font-weight: 650; font-size: 12.5px;
    transition: background 200ms var(--ease), color 200ms var(--ease), transform 120ms, box-shadow 300ms var(--ease);
  }
  .rec:hover { background: var(--surface-3); color: var(--text); }
  .rec:active { transform: scale(0.97); }
  .rec .rl { flex: 1; text-align: left; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rec .kbd { height: 20px; font-size: 11px; padding: 0 5px; }
  .rdot { width: 10px; height: 10px; border-radius: 50%; background: #ff2d4a; flex: none; }
  .rdot.idle { background: transparent; box-shadow: inset 0 0 0 2px currentColor; }
  .rec.on { color: #fff; background: linear-gradient(135deg, #ff2d4a, #ff6a3d); box-shadow: 0 8px 22px -10px #ff2d4a; }
  .rec.on .rdot { background: #fff; animation: pulse 1.4s infinite var(--ease); }
  .rt { font-variant-numeric: tabular-nums; font-weight: 800; }
  .spin { width: 14px; height: 14px; border-radius: 50%; border: 2px solid var(--surface-3); border-top-color: var(--accent); animation: spin 0.8s linear infinite; flex: none; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
