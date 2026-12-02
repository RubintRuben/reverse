<script>
  import { onMount } from 'svelte';
  import { fade, fly, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { listen } from '@tauri-apps/api/event';
  import Icon from './ui/Icon.svelte';
  import Segmented from './ui/Segmented.svelte';
  import Select from './ui/Select.svelte';
  import { app, api, fileSrc, toast } from '../lib/state.svelte.js';
  import { fmtDuration, fmtBytes } from '../lib/i18n.js';
  import { toggleFavorite, copyItems, askRename, askDelete } from '../lib/actions.js';

  let { id } = $props();
  const t = $derived(app.t);
  const item = $derived(app.items.find((i) => i.id === id));
  const isClip = $derived(item?.kind === 'clip');

  // ---------- player ----------
  let video = $state();
  let current = $state(0);
  let duration = $state(0);
  let paused = $state(true);
  let volume = $state(1);
  let muted = $state(false);
  let rate = $state(1);
  let stage = $state();

  // ---------- trim ----------
  let inPt = $state(0);
  let outPt = $state(0);
  let strip = $state('');
  let track = $state();
  let drag = $state(null);

  $effect(() => {
    if (duration && outPt === 0) outPt = duration;
  });
  $effect(() => {
    // reset when the item changes
    id;
    inPt = 0;
    outPt = 0;
    strip = '';
    exporting = null;
    if (item?.kind === 'clip') api.filmstrip(id).then((p) => (strip = fileSrc(p))).catch(() => {});
  });

  function onTime() {
    if (!video) return;
    if (!paused && outPt > 0 && video.currentTime >= outPt - 0.02) {
      video.currentTime = inPt;
    }
  }
  function togglePlay() {
    if (!video) return;
    if (video.paused) {
      if (video.currentTime < inPt || video.currentTime >= outPt - 0.05) video.currentTime = inPt;
      video.play();
    } else video.pause();
  }
  function seek(v) {
    if (video) video.currentTime = Math.max(0, Math.min(duration, v));
  }
  const pct = (v) => (duration ? (v / duration) * 100 : 0);
  function posToTime(clientX) {
    const r = track.getBoundingClientRect();
    return Math.max(0, Math.min(1, (clientX - r.left) / r.width)) * duration;
  }
  function down(e, what) {
    e.stopPropagation();
    drag = what;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    move(e);
  }
  function move(e) {
    if (!drag) return;
    const tm = posToTime(e.clientX);
    if (drag === 'in') {
      inPt = Math.min(tm, outPt - 0.5);
      seek(inPt);
    } else if (drag === 'out') {
      outPt = Math.max(tm, inPt + 0.5);
      seek(outPt);
    } else seek(tm);
  }
  function up() {
    drag = null;
  }
  const trimmed = $derived(duration && (inPt > 0.05 || outPt < duration - 0.05));

  // ---------- export ----------
  let opt = $state({ mode: 'fast', height: 0, targetMb: 0, audio: 'all', fps: 0, replace: false, title: '' });
  let exporting = $state(null);
  const forcedPrecise = $derived(opt.height > 0 || opt.targetMb > 0 || opt.fps > 0);
  const selLen = $derived(Math.max(0, outPt - inPt));
  const estSize = $derived.by(() => {
    if (!item || !item.duration) return 0;
    if (opt.targetMb) return opt.targetMb * 1024 * 1024;
    const ratio = opt.height && item.height ? Math.min(1, (opt.height / item.height) ** 2) : 1;
    return (item.size / item.duration) * selLen * ratio;
  });

  async function doExport() {
    exporting = 0;
    try {
      const res = await api.exportClip(id, {
        start: inPt,
        end: outPt || duration,
        mode: forcedPrecise ? 'precise' : opt.mode,
        height: +opt.height,
        targetMb: +opt.targetMb,
        audio: opt.audio,
        fps: +opt.fps,
        replace: opt.replace,
        title: opt.title || null,
      });
      toast(t('exported'), 'success', { thumb: res.thumb });
      app.viewer = res.id;
    } catch (e) {
      toast(String(e), 'error');
    } finally {
      exporting = null;
    }
  }

  // ---------- screenshot zoom ----------
  let zoomed = $state(false);

  // ---------- navigation ----------
  function neighbour(d) {
    const i = app.items.findIndex((x) => x.id === id);
    const n = app.items[i + d];
    if (n) app.viewer = n.id;
  }

  function onKey(e) {
    if (app.dialog || e.target.tagName === 'INPUT') return;
    const k = e.key;
    if (k === 'Escape') {
      if (document.fullscreenElement) return;
      app.viewer = null;
      return;
    }
    if (!isClip) {
      if (k === 'ArrowLeft') neighbour(-1);
      if (k === 'ArrowRight') neighbour(1);
      return;
    }
    if (k === ' ' || k === 'k') {
      e.preventDefault();
      togglePlay();
    } else if (k === 'ArrowLeft') seek(current - (e.shiftKey ? 1 : 5));
    else if (k === 'ArrowRight') seek(current + (e.shiftKey ? 1 : 5));
    else if (k === ',') seek(current - 1 / 60);
    else if (k === '.') seek(current + 1 / 60);
    else if (k === 'i') inPt = Math.min(current, outPt - 0.5);
    else if (k === 'o') outPt = Math.max(current, inPt + 0.5);
    else if (k === 'm') muted = !muted;
    else if (k === 'f') stage?.requestFullscreen?.();
    else if (k === 'ArrowUp') neighbour(-1);
    else if (k === 'ArrowDown') neighbour(1);
  }

  onMount(() => {
    const un = listen('export-progress', (e) => {
      if (e.payload.id === id && exporting !== null) exporting = e.payload.progress;
    });
    return () => un.then((f) => f());
  });

  const date = $derived(
    item ? new Date(item.created).toLocaleString(app.lang === 'hu' ? 'hu-HU' : 'en-GB', { dateStyle: 'medium', timeStyle: 'short' }) : '',
  );
</script>

<svelte:window onkeydown={onKey} onpointermove={move} onpointerup={up} />

{#if item}
  <div class="viewer" transition:fade={{ duration: 200 }}>
    <div class="panel" in:scale={{ duration: 340, start: 0.97, easing: cubicOut }}>
      <header>
        <button class="btn ghost icon" title={t('back')} onclick={() => (app.viewer = null)}><Icon name="left" size={20} /></button>
        <div class="ttl">
          <button class="name" onclick={() => askRename(item)} title={t('rename')}>
            <span>{item.title}</span><Icon name="edit" size={14} />
          </button>
          <div class="sub">
            {#if item.game}<span class="chip"><Icon name="gamepad" size={12} />{item.game}</span>{/if}
            <span>{date}</span><span>·</span><span>{item.width}×{item.height}</span><span>·</span><span>{fmtBytes(item.size)}</span>
          </div>
        </div>
        <div class="acts">
          <button class="btn icon ghost" class:fav={item.favorite} title={t('favorite')} onclick={() => toggleFavorite(item)}>
            <Icon name="star" size={18} fill={item.favorite} />
          </button>
          <button class="btn icon ghost" title={t('copy')} onclick={() => copyItems([item.id])}><Icon name="copy" size={18} /></button>
          <button class="btn icon ghost" title={t('showInFolder')} onclick={() => api.reveal(item.id)}><Icon name="folder" size={18} /></button>
          <button class="btn icon ghost danger" title={t('delete')} onclick={() => askDelete([item.id])}><Icon name="trash" size={18} /></button>
        </div>
      </header>

      <div class="content">
        <div class="left">
          <div class="stage" bind:this={stage}>
            {#if isClip}
              {#key item.path}
                <!-- svelte-ignore a11y_media_has_caption -->
                <video
                  bind:this={video}
                  src={fileSrc(item.path)}
                  bind:currentTime={current}
                  bind:duration
                  bind:paused
                  bind:volume
                  bind:muted
                  bind:playbackRate={rate}
                  ontimeupdate={onTime}
                  onclick={togglePlay}
                  ondblclick={() => (document.fullscreenElement ? document.exitFullscreen() : stage.requestFullscreen())}
                  autoplay
                  preload="auto"></video>
              {/key}
              {#if paused}
                <button class="bigplay" onclick={togglePlay} transition:scale={{ duration: 200, start: 0.8 }}><Icon name="play" size={34} fill /></button>
              {/if}
            {:else}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="imgwrap" class:zoomed onclick={() => (zoomed = !zoomed)}>
                <img src={fileSrc(item.path)} alt={item.title} />
              </div>
            {/if}
          </div>

          {#if isClip}
            <div class="controls">
              <button class="btn icon ghost" onclick={togglePlay}><Icon name={paused ? 'play' : 'pause'} size={18} fill /></button>
              <span class="time">{fmtDuration(current)} <span class="faint">/ {fmtDuration(Math.round(duration))}</span></span>
              <div class="grow"></div>
              <div class="vol">
                <button class="btn icon ghost sm" onclick={() => (muted = !muted)}><Icon name={muted || volume === 0 ? 'mute' : 'volume'} size={17} /></button>
                <input type="range" min="0" max="1" step="0.01" bind:value={volume} style="--f:{muted ? 0 : volume}" />
              </div>
              <Segmented
                size="sm"
                bind:value={rate}
                options={[{ value: 0.25, label: '¼×' }, { value: 0.5, label: '½×' }, { value: 1, label: '1×' }, { value: 2, label: '2×' }]} />
              <button class="btn icon ghost" title={t('fullscreen')} onclick={() => stage.requestFullscreen()}><Icon name="expand" size={17} /></button>
            </div>

            <div class="timeline">
              <div class="tl-head">
                <span class="lbl"><Icon name="scissors" size={14} />{t('trim')}</span>
                <span class="faint">{fmtDuration(inPt)} – {fmtDuration(outPt)} · <b>{selLen.toFixed(1)}s</b></span>
                <div class="grow"></div>
                <button class="btn sm ghost" onclick={() => (inPt = Math.min(current, outPt - 0.5))}>{t('setIn')}</button>
                <button class="btn sm ghost" onclick={() => (outPt = Math.max(current, inPt + 0.5))}>{t('setOut')}</button>
                {#if trimmed}
                  <button class="btn sm ghost" transition:fade={{ duration: 150 }} onclick={() => ((inPt = 0), (outPt = duration))}>{t('resetTrim')}</button>
                {/if}
              </div>
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="track" bind:this={track} onpointerdown={(e) => down(e, 'seek')}>
                {#if strip}<img class="strip" src={strip} alt="" in:fade={{ duration: 400 }} />{:else}<div class="strip skeleton"></div>{/if}
                <div class="dim" style="left:0; width:{pct(inPt)}%"></div>
                <div class="dim" style="left:{pct(outPt)}%; right:0"></div>
                <div class="sel" style="left:{pct(inPt)}%; width:{pct(outPt - inPt)}%"></div>
                <div class="handle h-in" class:active={drag === 'in'} style="left:{pct(inPt)}%" onpointerdown={(e) => down(e, 'in')}><span></span></div>
                <div class="handle h-out" class:active={drag === 'out'} style="left:{pct(outPt)}%" onpointerdown={(e) => down(e, 'out')}><span></span></div>
                <div class="head" style="left:{pct(current)}%"></div>
              </div>
            </div>
          {/if}
        </div>

        {#if isClip}
          <aside class="exp" in:fly={{ x: 20, duration: 360, delay: 80, easing: cubicOut }}>
            <h3><Icon name="export" size={17} />{t('export')}</h3>
            <label class="fld">
              <span>{t('title')}</span>
              <input class="input" placeholder={`${item.title} (edit)`} bind:value={opt.title} disabled={opt.replace} />
            </label>
            <div class="fld">
              <span>{t('mode')}</span>
              <Segmented bind:value={opt.mode} options={[{ value: 'fast', label: t('fast'), disabled: forcedPrecise }, { value: 'precise', label: t('precise') }]} />
              <small class="faint">{forcedPrecise || opt.mode === 'precise' ? t('preciseHint') : t('fastHint')}</small>
            </div>
            <div class="fld">
              <span>{t('resolution')}</span>
              <Select
                width="100%"
                bind:value={opt.height}
                options={[
                  { value: 0, label: `${t('original')} (${item.height}p)` },
                  ...[1440, 1080, 720, 480].filter((h) => h < item.height).map((h) => ({ value: h, label: `${h}p` })),
                ]} />
            </div>
            <div class="fld">
              <span>{t('size')}</span>
              <Select
                width="100%"
                bind:value={opt.targetMb}
                options={[
                  { value: 0, label: t('noLimit') },
                  { value: 10, label: `${t('discord')} · 10 MB` },
                  { value: 25, label: '25 MB' },
                  { value: 50, label: `${t('discord')} Nitro · 50 MB` },
                  { value: 100, label: '100 MB' },
                ]} />
            </div>
            <div class="two">
              <div class="fld">
                <span>{t('audio')}</span>
                <Select width="100%" bind:value={opt.audio} options={[{ value: 'all', label: t('allTracks') }, { value: 'mix', label: t('mixOnly') }, { value: 'none', label: t('mute') }]} />
              </div>
              <div class="fld">
                <span>{t('fps')}</span>
                <Select width="100%" bind:value={opt.fps} options={[{ value: 0, label: t('original') }, { value: 60, label: '60' }, { value: 30, label: '30' }]} />
              </div>
            </div>
            <div class="fld">
              <Segmented bind:value={opt.replace} options={[{ value: false, label: t('saveAsNew') }, { value: true, label: t('replaceOriginal') }]} />
            </div>
            <div class="grow"></div>
            <div class="foot">
            <div class="summary">
              <div><span class="faint">{t('duration')}</span><b>{fmtDuration(Math.round(selLen))}</b></div>
              <div><span class="faint">{t('size')}</span><b>~{fmtBytes(estSize)}</b></div>
            </div>
            <button class="btn primary big" disabled={exporting !== null || selLen < 0.5} onclick={doExport}>
              {#if exporting !== null}
                <span class="prog" style="width:{exporting * 100}%"></span>
                <span class="ptxt">{t('exporting', { p: Math.round(exporting * 100) })}</span>
              {:else}
                <Icon name="export" size={17} />{t('export')}
              {/if}
            </button>
            </div>
          </aside>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .viewer { position: fixed; inset: 42px 0 0 0; z-index: 100; background: var(--scrim); backdrop-filter: blur(8px); display: flex; align-items: center; justify-content: center; padding: 18px 36px 26px; }
  .panel { width: min(1320px, 100%); height: min(880px, 100%); border-radius: 18px; background: var(--bg); border: 1px solid var(--border); box-shadow: var(--shadow-lg); display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; align-items: center; gap: 12px; padding: 12px 16px; border-bottom: 1px solid var(--border); }
  .ttl { flex: 1; min-width: 0; }
  .name { display: flex; align-items: center; gap: 8px; max-width: 100%; font-size: 16px; font-weight: 700; color: var(--text); }
  .name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name :global(svg) { color: var(--text-3); opacity: 0; transition: opacity 150ms; flex: none; }
  .name:hover :global(svg) { opacity: 1; }
  .sub { display: flex; gap: 6px; align-items: center; font-size: 12px; color: var(--text-3); margin-top: 2px; white-space: nowrap; }
  .chip { display: inline-flex; align-items: center; gap: 5px; padding: 1px 8px; border-radius: 99px; background: var(--surface-2); color: var(--text-2); }
  .acts { display: flex; gap: 2px; }
  .fav { color: #ffc940; }
  .content { flex: 1; min-height: 0; display: flex; }
  .left { flex: 1; min-width: 0; display: flex; flex-direction: column; padding: 14px; gap: 10px; }
  .stage { position: relative; flex: 1; min-height: 0; border-radius: 14px; overflow: hidden; background: #000; display: grid; place-items: center; }
  .stage video { width: 100%; height: 100%; object-fit: contain; }
  .bigplay {
    position: absolute; inset: 0; margin: auto; width: 74px; height: 74px; border-radius: 50%; display: grid; place-items: center; color: #fff;
    background: rgb(0 0 0 / 0.45); backdrop-filter: blur(8px); border: 1px solid rgb(255 255 255 / 0.2); padding: 0 0 0 3px;
    transition: transform 200ms var(--spring), background 200ms;
  }
  .bigplay:hover { transform: scale(1.08); background: var(--accent); }
  .imgwrap { position: absolute; inset: 0; overflow: hidden; cursor: zoom-in; }
  .imgwrap img { display: block; width: 100%; height: 100%; object-fit: contain; animation: imgIn 320ms var(--ease) both; }
  .imgwrap.zoomed { overflow: auto; cursor: zoom-out; }
  .imgwrap.zoomed img { width: auto; height: auto; max-width: none; max-height: none; margin: auto; }
  @keyframes imgIn { from { opacity: 0; transform: scale(0.985); } }
  .controls { display: flex; align-items: center; gap: 8px; }
  .time { font-variant-numeric: tabular-nums; font-weight: 600; font-size: 13px; }
  .grow { flex: 1; }
  .vol { display: flex; align-items: center; gap: 4px; }
  .vol input {
    -webkit-appearance: none; appearance: none; width: 90px; height: 5px; border-radius: 9px; cursor: pointer;
    --stop: calc(6.5px + (100% - 13px) * var(--f));
    background: linear-gradient(90deg, var(--accent), var(--accent-2) var(--stop), var(--surface-3) var(--stop));
  }
  .vol input::-webkit-slider-thumb { -webkit-appearance: none; width: 13px; height: 13px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgb(0 0 0 / 0.4); }

  .timeline { background: var(--surface); border: 1px solid var(--border); border-radius: 14px; padding: 10px 12px 14px; }
  .tl-head { display: flex; align-items: center; gap: 10px; margin-bottom: 10px; font-size: 13px; }
  .lbl { display: flex; align-items: center; gap: 6px; font-weight: 700; }
  .track { position: relative; height: 62px; border-radius: 10px; overflow: visible; cursor: pointer; touch-action: none; }
  .strip { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: fill; border-radius: 10px; pointer-events: none; }
  .dim { position: absolute; top: 0; bottom: 0; background: rgb(0 0 0 / 0.62); pointer-events: none; }
  .dim:first-of-type { border-radius: 10px 0 0 10px; }
  .sel { position: absolute; top: -2px; bottom: -2px; border: 2px solid var(--accent); border-radius: 8px; pointer-events: none; box-shadow: 0 0 18px -4px var(--accent); }
  .handle { position: absolute; top: -6px; bottom: -6px; width: 16px; translate: -50% 0; cursor: ew-resize; display: grid; place-items: center; z-index: 2; }
  .handle span {
    position: relative; width: 10px; height: 100%; border-radius: 6px; background: var(--accent);
    box-shadow: 0 2px 10px rgb(0 0 0 / 0.45); transition: transform 220ms var(--spring), background 150ms;
  }
  .handle span::after {
    content: ''; position: absolute; inset: 0; margin: auto; width: 2px; height: 16px; border-radius: 2px;
    background: rgb(255 255 255 / 0.85);
  }
  .handle:hover span, .handle.active span { transform: scaleX(1.25); }
  .head { position: absolute; top: -5px; bottom: -5px; width: 0; pointer-events: none; z-index: 3; }
  .head::before {
    content: ''; position: absolute; top: 0; bottom: 0; left: -1px; width: 2px; border-radius: 2px;
    background: #fff; box-shadow: 0 0 0 1px rgb(0 0 0 / 0.25), 0 0 12px rgb(255 255 255 / 0.45);
  }
  .head::after {
    content: ''; position: absolute; top: -5px; left: -6px; width: 12px; height: 12px; border-radius: 4px;
    background: #fff; transform: rotate(45deg) scale(0.85); box-shadow: 0 2px 6px rgb(0 0 0 / 0.45);
  }

  .exp { width: 310px; flex: none; border-left: 1px solid var(--border); padding: 16px; display: flex; flex-direction: column; gap: 14px; overflow-y: auto; background: var(--bg-2); }
  .foot {
    position: sticky; bottom: -16px; margin: 0 -16px -16px; padding: 12px 16px 16px; display: flex; flex-direction: column; gap: 12px;
    background: linear-gradient(transparent, var(--bg-2) 14px);
  }
  .exp h3 { margin: 0; display: flex; align-items: center; gap: 8px; font-size: 15px; }
  .fld { display: flex; flex-direction: column; gap: 6px; }
  .fld > span { font-size: 12px; font-weight: 700; color: var(--text-2); text-transform: uppercase; letter-spacing: 0.5px; }
  .fld small { font-size: 11.5px; }
  .fld :global(.seg) { width: 100%; }
  .fld :global(.seg button) { flex: 1; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .summary { display: flex; gap: 10px; }
  .summary div { flex: 1; padding: 10px; border-radius: 10px; background: var(--surface); border: 1px solid var(--border); display: flex; flex-direction: column; font-size: 12px; }
  .summary b { font-size: 15px; margin-top: 2px; }
  .big:disabled { opacity: 1; }
  .big { position: relative; height: 44px; overflow: hidden; font-size: 14px; }
  .prog { position: absolute; left: 0; top: 0; bottom: 0; background: rgb(255 255 255 / 0.25); transition: width 200ms linear; }
  .ptxt { position: relative; }
</style>
