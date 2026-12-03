<script>
  import { onMount } from 'svelte';
  import { fly, scale } from 'svelte/transition';
  import { cubicOut, backOut } from 'svelte/easing';
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { makeT, resolveLang, prettyKey } from '../lib/i18n.js';

  let settings = $state(null);
  let t = $state(makeT('en'));
  let picker = $state(null); // { id, kind, game, timeout, choice, started }
  let toasts = $state([]);
  let now = $state(Date.now());
  let tid = 0;
  let raf;

  const pos = $derived(settings?.overlayPosition ?? 'top-right');
  const bottom = $derived(pos.startsWith('bottom'));
  const align = $derived(pos.endsWith('left') ? 'flex-start' : pos.endsWith('center') ? 'center' : 'flex-end');
  const hotkey = $derived(picker ? prettyKey(picker.kind === 'clip' ? settings?.hotkeyClip : settings?.hotkeyScreenshot) : '');
  const remaining = $derived(picker ? Math.max(0, 1 - (now - picker.started) / picker.timeout) : 0);

  function applySettings(s) {
    settings = s;
    t = makeT(resolveLang(s.language));
    if (s.accent) document.documentElement.style.setProperty('--accent', s.accent);
    else document.documentElement.style.removeProperty('--accent');
  }

  function tick() {
    now = Date.now();
    if (picker && now - picker.started >= picker.timeout) choose(picker.choice);
    if (picker) raf = requestAnimationFrame(tick);
  }

  async function choose(choice) {
    if (!picker) return;
    const id = picker.id;
    picker = null;
    cancelAnimationFrame(raf);
    await invoke('overlay_choose', { id, choice });
    maybeIdle();
  }

  function addToast(p) {
    // A finished clip replaces its "saving…" placeholder.
    if (p.variant !== 'saving') toasts = toasts.filter((x) => x.variant !== 'saving');
    const id = ++tid;
    toasts = [...toasts.slice(-2), { ...p, id }];
    if (p.variant !== 'saving') setTimeout(() => removeToast(id), p.variant === 'error' ? 3800 : 2800);
  }
  function removeToast(id) {
    toasts = toasts.filter((x) => x.id !== id);
    maybeIdle();
  }
  let idleTimer;
  function maybeIdle() {
    clearTimeout(idleTimer);
    // wait for the outro animation, then let Rust hide the window
    idleTimer = setTimeout(() => {
      if (!picker && toasts.length === 0) invoke('overlay_idle');
    }, 420);
  }

  onMount(() => {
    invoke('get_settings').then(applySettings);
    const u1 = listen('settings-changed', (e) => applySettings(e.payload));
    const u2 = listen('overlay', (e) => {
      const p = e.payload;
      clearTimeout(idleTimer);
      if (p.type === 'picker') {
        picker = { ...p, choice: 'game', started: Date.now() };
        now = Date.now();
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(tick);
      } else if (p.type === 'cycle' && picker) {
        picker.choice = picker.choice === 'game' ? 'screen' : 'game';
      } else if (p.type === 'toast') addToast(p);
    });
    return () => {
      u1.then((f) => f());
      u2.then((f) => f());
    };
  });

  function title(p) {
    if (p.title === 'recSaved') return t('recSaved');
    if (p.title === 'achievementClip') return `${t('achievementClip')}${p.achievement ? ': ' + p.achievement : ''}`;
    if (p.variant === 'clip') return t('clipSaved');
    if (p.variant === 'shot') return t('shotSaved');
    if (p.variant === 'saving') return t('saving');
    return p.title;
  }
  function sub(p) {
    if (p.variant === 'clip') return `${p.seconds}s`;
    if (p.variant === 'shot' && p.copied) return t('copiedToClipboard');
    return '';
  }
</script>

<div class="root" style="justify-content:{bottom ? 'flex-end' : 'flex-start'}; align-items:{align}">
  {#if picker}
    <div class="picker" in:scale={{ duration: 300, start: 0.9, easing: backOut }} out:scale={{ duration: 160, start: 0.95 }}>
      <div class="ptop">
        <span class="badge">{picker.kind === 'clip' ? '● REC' : '◉'}</span>
        <span class="ptitle">{picker.kind === 'clip' ? t('saveClip') : t('screenshot')}</span>
        <button class="x" onclick={() => choose('cancel')} aria-label="cancel">✕</button>
      </div>
      <div class="opts">
        <button class="opt" class:on={picker.choice === 'game'} onclick={() => choose('game')}>
          <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 11h4M8 9v4M15 12h.01M18 10h.01M17.32 5H6.68a4 4 0 0 0-3.98 3.59l-.69 6.3A3 3 0 0 0 5 18c.97 0 1.88-.47 2.44-1.26L8.5 15h7l1.06 1.74A3 3 0 0 0 19 18a3 3 0 0 0 2.99-3.11l-.69-6.3A4 4 0 0 0 17.32 5z" /></svg>
          <span class="oname">{t('gameWindow')}</span>
          <span class="ogame">{picker.game}</span>
        </button>
        <button class="opt" class:on={picker.choice === 'screen'} onclick={() => choose('screen')}>
          <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM8 21h8M12 17v4" /></svg>
          <span class="oname">{t('fullScreen')}</span>
          <span class="ogame">{picker.kind === 'clip' ? `${picker.seconds}s` : ''}</span>
        </button>
      </div>
      <div class="hint"><span class="kbd">{hotkey}</span> {t('pressAgain')}</div>
      <div class="timer"><span style="transform:scaleX({remaining})"></span></div>
    </div>
  {/if}

  {#each toasts as p (p.id)}
    <div class="toast {p.variant}" in:fly={{ y: bottom ? 20 : -20, duration: 380, easing: cubicOut }} out:fly={{ x: 30, duration: 240 }}>
      {#if p.thumb}
        <img src={convertFileSrc(p.thumb)} alt="" />
      {:else if p.variant === 'saving'}
        <span class="spin"></span>
      {:else}
        <span class="ic">!</span>
      {/if}
      <div class="tt">
        <b>{title(p)}</b>
        {#if sub(p)}<span>{sub(p)}</span>{/if}
      </div>
      {#if p.variant === 'clip' || p.variant === 'shot'}<span class="ok">✓</span>{/if}
    </div>
  {/each}
</div>

<style>
  :global(:root) { --accent: #8b6cff; --accent-2: #ff4f8b; }
  :global(*), :global(*::before), :global(*::after) { box-sizing: border-box; background-origin: border-box; }
  :global(body) { font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif; color: #fff; user-select: none; -webkit-font-smoothing: antialiased; }
  .root { position: fixed; inset: 0; padding: 6px; display: flex; flex-direction: column; gap: 8px; }
  .picker, .toast {
    background: rgb(16 16 22 / 0.86); backdrop-filter: blur(20px) saturate(1.4); border: 1px solid rgb(255 255 255 / 0.12);
    box-shadow: 0 16px 40px -12px rgb(0 0 0 / 0.7); border-radius: 16px;
  }
  .picker { width: 372px; padding: 12px; }
  .ptop { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; }
  .badge { font-size: 10px; font-weight: 800; letter-spacing: 0.6px; color: #ff5470; background: rgb(255 84 112 / 0.15); padding: 3px 7px; border-radius: 6px; }
  .ptitle { flex: 1; font-weight: 700; font-size: 14px; }
  .x { background: none; border: 0; color: rgb(255 255 255 / 0.5); cursor: pointer; font-size: 13px; width: 24px; height: 24px; border-radius: 6px; }
  .x:hover { background: rgb(255 255 255 / 0.1); color: #fff; }
  .opts { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .opt {
    display: flex; flex-direction: column; align-items: flex-start; gap: 4px; padding: 12px; border-radius: 12px; cursor: pointer; text-align: left;
    background: rgb(255 255 255 / 0.05); border: 1.5px solid rgb(255 255 255 / 0.08); color: rgb(255 255 255 / 0.7); font: inherit;
    transition: all 260ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }
  .opt:hover { background: rgb(255 255 255 / 0.09); }
  .opt.on {
    color: #fff; border-color: var(--accent); transform: scale(1.03);
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 35%, transparent), color-mix(in srgb, var(--accent-2) 20%, transparent));
    box-shadow: 0 8px 24px -10px var(--accent);
  }
  .oname { font-weight: 700; font-size: 13.5px; }
  .ogame { font-size: 11.5px; opacity: 0.7; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-height: 15px; }
  .hint { margin-top: 10px; font-size: 11.5px; color: rgb(255 255 255 / 0.6); display: flex; align-items: center; gap: 6px; }
  .kbd { font-weight: 800; font-size: 11px; padding: 1px 6px; border-radius: 5px; background: rgb(255 255 255 / 0.14); color: #fff; border-bottom: 2px solid rgb(255 255 255 / 0.2); }
  .timer { margin-top: 10px; height: 3px; border-radius: 3px; background: rgb(255 255 255 / 0.1); overflow: hidden; }
  .timer span { display: block; height: 100%; background: linear-gradient(90deg, var(--accent), var(--accent-2)); transform-origin: left; }
  .toast { width: 330px; display: flex; align-items: center; gap: 12px; padding: 9px 12px 9px 9px; }
  .toast img { width: 76px; height: 43px; object-fit: cover; border-radius: 8px; flex: none; }
  .tt { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .tt b { font-size: 13.5px; }
  .tt span { font-size: 12px; opacity: 0.65; }
  .ok { width: 24px; height: 24px; border-radius: 50%; display: grid; place-items: center; font-size: 13px; font-weight: 900; background: linear-gradient(135deg, var(--accent), var(--accent-2)); animation: pop 500ms cubic-bezier(0.34, 1.56, 0.64, 1) both 120ms; }
  @keyframes pop { from { transform: scale(0); } }
  .ic { width: 36px; height: 36px; border-radius: 10px; display: grid; place-items: center; background: rgb(255 84 112 / 0.2); color: #ff5470; font-weight: 900; flex: none; }
  .spin { width: 30px; height: 30px; margin: 3px; border-radius: 50%; border: 3px solid rgb(255 255 255 / 0.15); border-top-color: var(--accent); animation: spin 0.8s linear infinite; flex: none; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
