<script>
  // The live wallpaper behind the UI, and the UI's reaction to it: colour and
  // light sampled from the picture, a pointer light on the glass panels, and
  // per-theme click effects.
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { app, loadWallpapers } from '../lib/state.svelte.js';
  import { invoke } from '@tauri-apps/api/core';
  import { backgroundFor, analyse, rgbToHsl, hslToRgb } from '../lib/wallpaper/themes.js';
  import { SceneRenderer } from '../lib/wallpaper/scene.js';
  import { ClickFx } from '../lib/wallpaper/fx.js';
  import { GlassRain } from '../lib/wallpaper/glassrain.js';
  import { warpAt, stopWarp } from '../lib/wallpaper/warp.js';
  import { loadMinecraft, mcClick, minecraftCssVars } from '../lib/minecraft.js';

  const s = $derived(app.settings);
  const t = $derived(app.t);
  const bg = $derived(s ? backgroundFor(s.theme, s.customThemes, app.wallpapers?.installed) : null);
  const key = $derived(bg ? JSON.stringify(bg) : '');
  const fxOn = $derived(s?.backgroundFx !== false);

  let video = $state();
  let frame = $state();
  let fxCanvas = $state();
  let rainCanvas = $state();
  let glassRain = null;
  let shown = $state(false);
  let failed = $state(false);
  let renderer = null;
  let fx = null;
  let focused = true;
  let hidden = false;

  const root = document.documentElement;
  const sampler = new OffscreenCanvas(16, 16).getContext('2d', { willReadFrequently: true });
  let lastSample = 0;

  // ---------------------------------------------------------------- source
  $effect(() => {
    if (!s) return;
    if (s.theme?.startsWith('wp-') || s.theme?.startsWith('custom:')) loadWallpapers();
  });

  // Reset the reactive state whenever the background itself changes.
  $effect(() => {
    key;
    shown = false;
    failed = false;
    clearReactive();
  });

  /** Svelte action: one SceneRenderer per canvas element (the canvas is
   *  recreated by {#key} when the wallpaper changes). */
  function scene(el, base) {
    const r = new SceneRenderer(el, base, { fps: focused ? 60 : 24 });
    renderer = r;
    r.onFrame = () => {
      glassRain?.capture(el);
      const now = performance.now();
      if (now - lastSample > 900) {
        lastSample = now;
        sample(el);
      }
    };
    r.load()
      .then(() => {
        if (renderer !== r) return;
        if (r.errors.length) console.warn('[wallpaper]', r.errors);
        if (!hidden && !(gaming && !focused)) r.start();
        shown = true;
      })
      .catch((e) => {
        console.error('[wallpaper]', e);
        if (renderer === r) failed = String(e?.message || e).slice(0, 300);
      });
    return {
      destroy() {
        r.destroy();
        if (renderer === r) renderer = null;
      },
    };
  }

  // Video volume / mute follow the settings live.
  $effect(() => {
    if (!video) return;
    video.muted = s.backgroundMuted;
    video.volume = Math.max(0, Math.min(1, s.backgroundVolume));
  });

  // The Minecraft theme takes its look from the user's Minecraft install.
  $effect(() => {
    if (s?.theme !== 'wp-minecraft') return;
    for (const [k, v] of Object.entries(minecraftCssVars())) root.style.setProperty(k, v);
    loadMinecraft().then((ok) => (root.dataset.mc = ok ? 'on' : 'off'));
    return () => delete root.dataset.mc;
  });

  function clearReactive() {
    root.style.removeProperty('--wp-accent');
    root.style.removeProperty('--wp-accent-2');
    root.style.removeProperty('--wp-glow');
    root.style.setProperty('--scene-light', '0.5');
  }

  function sample(source) {
    try {
      const { light, vivid } = analyse(sampler, source);
      root.style.setProperty('--scene-light', light.toFixed(3));
      if (vivid) {
        let [h, sat] = rgbToHsl(...vivid);
        sat = Math.max(sat, 0.55);
        const a = hslToRgb(h, sat, 0.68);
        const b = hslToRgb((h + 0.08) % 1, sat, 0.78);
        root.style.setProperty('--wp-accent', `rgb(${a.join(',')})`);
        root.style.setProperty('--wp-accent-2', `rgb(${b.join(',')})`);
        root.style.setProperty('--wp-glow', a.join(','));
      }
    } catch { /* frame not ready */ }
  }

  let sampleTimer;
  $effect(() => {
    if (!bg || (bg.kind !== 'video' && bg.kind !== 'image')) return;
    sampleTimer = setInterval(() => {
      const el = bg.kind === 'video' ? video : document.querySelector('.wp img');
      if (el && (bg.kind === 'image' ? el.complete : el.readyState >= 2)) sample(el);
    }, 1200);
    return () => clearInterval(sampleTimer);
  });

  // ---------------------------------------------------------------- pausing
  // While you play (a game is tracked and Reverse is not focused) the
  // wallpaper stops completely, so it never costs the game or the recording a frame.
  let gaming = false;
  $effect(() => {
    // Only while you actually play: a game in the foreground. A game merely
    // running in the background (or any other app) keeps the wallpaper alive.
    const g = !!app.status?.gameInFront;
    if (g !== gaming) {
      gaming = g;
      setActive();
    }
  });

  function setActive() {
    const run = !hidden && !(gaming && !focused);
    if (renderer) {
      renderer.opts.fps = focused ? 60 : 24;
      if (run && shown) renderer.start();
      else renderer.stop();
    }
    if (video) {
      if (run) video.play().catch(() => {});
      else video.pause();
    }
    frame?.contentWindow?.postMessage({ type: 'wp-pointer', kind: 'pause', paused: !run }, '*');
    if (glassRain) {
      if (run) glassRain.start();
      else glassRain.stop();
    }
  }

  // Rain theme: drops running down the UI glass.
  $effect(() => {
    if (bg?.fx !== 'rain' || !fxOn || !rainCanvas) return;
    const g = new GlassRain(rainCanvas);
    glassRain = g;
    setActive();
    return () => {
      g.destroy();
      if (glassRain === g) glassRain = null;
    };
  });

  // ---------------------------------------------------------------- pointer
  let pointerRaf = 0;
  let px = 0, py = 0;
  let lastWeb = 0;
  function onMove(e) {
    px = e.clientX;
    py = e.clientY;
    if (renderer) renderer.pointer = [px / innerWidth, py / innerHeight];
    if (!pointerRaf) {
      pointerRaf = requestAnimationFrame(() => {
        pointerRaf = 0;
        root.style.setProperty('--mx', `${px}px`);
        root.style.setProperty('--my', `${py}px`);
      });
    }
    const now = performance.now();
    if (bg?.kind === 'web' && frame && now - lastWeb > 16) {
      lastWeb = now;
      frame.contentWindow?.postMessage({ type: 'wp-pointer', kind: 'move', x: px / innerWidth, y: py / innerHeight }, '*');
    }
  }
  function onDown(e) {
    if (!bg || !fxOn || e.button !== 0) return;
    if (bg.kind === 'web') frame?.contentWindow?.postMessage({ type: 'wp-pointer', kind: 'down', down: true, x: e.clientX / innerWidth, y: e.clientY / innerHeight }, '*');
    // No effects on the title bar drag region or while dragging the window.
    if (e.target.closest?.('[data-tauri-drag-region]') && !e.target.closest('button')) return;
    // Only the built-in themes have click effects.
    if (bg.fx === 'blackhole') {
      // space bends for a moment around the click: the UI and the wallpaper
      warpAt(e.clientX, e.clientY);
    } else if (bg.fx === 'rain' || bg.fx === 'minecraft') {
      fx ??= new ClickFx(fxCanvas);
      fx.spawn(bg.fx, e.clientX, e.clientY);
      if (bg.fx === 'rain') glassRain?.splash(e.clientX, e.clientY);
    }
    if (bg.fx === 'minecraft' && e.target.closest?.('button, a, [role="button"], [role="switch"], label, select')) mcClick();
  }
  function onUp(e) {
    if (bg?.kind === 'web' && e.button === 0) frame?.contentWindow?.postMessage({ type: 'wp-pointer', kind: 'up', x: e.clientX / innerWidth, y: e.clientY / innerHeight }, '*');
  }

  onMount(() => {
    const win = getCurrentWindow();
    const offs = [];
    const vis = () => {
      hidden = document.visibilityState === 'hidden';
      setActive();
    };
    document.addEventListener('visibilitychange', vis);
    win.onFocusChanged(({ payload }) => {
      focused = payload;
      setActive();
    }).then((u) => offs.push(u));
    win.onResized(async () => {
      hidden = (await win.isMinimized()) || !(await win.isVisible());
      setActive();
      renderer?.resize();
      fx?.resize();
      glassRain?.resize();
    }).then((u) => offs.push(u));
    const resize = () => {
      renderer?.resize();
      fx?.resize();
      glassRain?.resize();
    };
    window.addEventListener('resize', resize);
    window.addEventListener('pointermove', onMove, { passive: true });
    window.addEventListener('pointerdown', onDown, { capture: true, passive: true });
    window.addEventListener('pointerup', onUp, { capture: true, passive: true });
    return () => {
      document.removeEventListener('visibilitychange', vis);
      window.removeEventListener('resize', resize);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerdown', onDown, { capture: true });
      window.removeEventListener('pointerup', onUp, { capture: true });
      offs.forEach((u) => u());
      fx?.destroy();
      stopWarp();
    };
  });
</script>

{#if bg}
  {#key key}
    <div class="wp" class:shown aria-hidden="true">
      {#if bg.kind === 'scene'}
        <canvas use:scene={bg.base}></canvas>
      {:else if bg.kind === 'video'}
        <video
          bind:this={video}
          src={bg.url}
          autoplay
          loop
          playsinline
          muted={s.backgroundMuted}
          onloadeddata={() => (shown = true)}
          onerror={() => (failed = true)}></video>
      {:else if bg.kind === 'web'}
        <iframe
          bind:this={frame}
          src={bg.url}
          title="wallpaper"
          tabindex="-1"
          sandbox="allow-scripts allow-same-origin"
          onload={() => setTimeout(() => (shown = true), 250)}></iframe>
      {:else if bg.kind === 'image'}
        <img src={bg.url} alt="" onload={() => (shown = true)} onerror={() => (failed = true)} />
      {/if}
      <div class="dim" style="opacity:{s.backgroundDim}"></div>
    </div>
    {#if bg.kind === 'missing' || failed}
      <div class="missing">
        <div>
          {bg.kind === 'missing' ? t('wpMissing') : t('wpFailed')}
          {#if typeof failed === 'string'}<div class="why">{failed}</div>{/if}
        </div>
        {#if bg.workshop}
          <button class="btn sm" onclick={() => invoke('wallpaper_open_workshop', { id: bg.workshop })}>{t('wpOpenWorkshop')}</button>
        {/if}
      </div>
    {/if}
  {/key}
{/if}
{#if bg?.fx === 'rain' && fxOn}<canvas class="glassrain" bind:this={rainCanvas}></canvas>{/if}
<canvas class="fx" bind:this={fxCanvas}></canvas>

<style>
  .wp { position: absolute; inset: 0; z-index: 0; overflow: hidden; opacity: 0; transition: opacity 700ms var(--ease); background: #000; }
  .wp.shown { opacity: 1; }
  canvas, video, iframe, img { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; display: block; }
  video, img { object-fit: cover; }
  iframe { pointer-events: none; background: #000; }
  .dim { position: absolute; inset: 0; background: #000; pointer-events: none; transition: opacity 300ms; }
  .glassrain { position: fixed; inset: 0; z-index: 50; pointer-events: none; width: 100vw; height: 100vh; }
  .fx { position: fixed; inset: 0; z-index: 9000; pointer-events: none; width: 100vw; height: 100vh; }
  .why { font-size: 11px; opacity: 0.7; max-width: 420px; margin-top: 4px; user-select: text; }
  .missing {
    position: absolute; right: 18px; bottom: 18px; z-index: 2; display: flex; gap: 10px; align-items: center;
    padding: 10px 12px; border-radius: 12px; background: var(--glass); border: 1px solid var(--border); font-size: 12.5px; color: var(--text-2);
    backdrop-filter: blur(12px);
  }
</style>
