<script>
  import Icon from './ui/Icon.svelte';
  import { app, fileSrc } from '../lib/state.svelte.js';
  import { fmtDuration, fmtBytes } from '../lib/i18n.js';

  let { item, index = 0, selected = false, selecting = false, onopen, onselect, onfav, onmenu } = $props();
  let hover = $state(false);
  let preview = $state(false);
  let loaded = $state(false);
  let timer;

  function enter() {
    hover = true;
    if (item.kind === 'clip' && app.settings.hoverPreview) timer = setTimeout(() => (preview = true), 450);
  }
  function leave() {
    hover = false;
    preview = false;
    clearTimeout(timer);
  }
  function ago(ms) {
    const d = new Date(ms);
    return d.toLocaleString(app.lang === 'hu' ? 'hu-HU' : 'en-GB', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  }
</script>

<div
  class="card"
  class:sel={selected}
  style="--i:{Math.min(index, 14)}"
  onmouseenter={enter}
  onmouseleave={leave}
  oncontextmenu={(e) => { e.preventDefault(); onmenu?.(e); }}
  role="button"
  tabindex="0"
  onkeydown={(e) => e.key === 'Enter' && onopen?.()}
  onclick={(e) => (selecting || e.ctrlKey || e.shiftKey ? onselect?.(e) : onopen?.())}>
  <div class="thumb">
    {#if item.thumb}
      <img src={fileSrc(item.thumb)} alt="" loading="lazy" decoding="async" class:loaded onload={() => (loaded = true)} />
    {/if}
    {#if !loaded}<div class="ph skeleton"></div>{/if}
    {#if preview}
      <video src={fileSrc(item.path)} muted autoplay loop playsinline preload="auto"></video>
    {/if}
    <div class="shade"></div>
    {#if item.kind === 'clip'}
      <span class="badge"><Icon name="play" size={10} fill />{fmtDuration(Math.round(item.duration))}</span>
    {:else}
      <span class="badge"><Icon name="image" size={11} />{item.width}×{item.height}</span>
    {/if}
    <button
      class="check"
      class:show={hover || selecting || selected}
      class:on={selected}
      aria-label="select"
      onclick={(e) => { e.stopPropagation(); onselect?.(e); }}>
      {#if selected}<Icon name="check" size={13} stroke={3} />{/if}
    </button>
    <button
      class="fav"
      class:show={hover || item.favorite}
      class:on={item.favorite}
      aria-label="favorite"
      onclick={(e) => { e.stopPropagation(); onfav?.(); }}>
      <Icon name="star" size={15} fill={item.favorite} />
    </button>
  </div>
  <div class="info">
    <div class="title" title={item.title}>{item.title}</div>
    <div class="meta">
      {#if item.game}<span class="game">{item.game}</span><span class="dotsep">·</span>{/if}
      <span>{ago(item.created)}</span><span class="dotsep">·</span><span>{fmtBytes(item.size)}</span>
    </div>
  </div>
</div>

<style>
  .card {
    position: relative; border-radius: var(--radius); background: var(--surface); border: 1px solid var(--border);
    overflow: hidden; cursor: pointer; content-visibility: auto; contain-intrinsic-size: 260px 230px;
    animation: cardIn 460ms var(--ease) both; animation-delay: calc(var(--i) * 28ms);
    transition: transform 260ms var(--ease), box-shadow 260ms var(--ease), border-color 200ms var(--ease);
  }
  @keyframes cardIn { from { opacity: 0; transform: translateY(12px) scale(0.98); } }
  .card:hover { transform: translateY(-3px); box-shadow: var(--shadow); border-color: var(--border-2); }
  .card:active { transform: translateY(-1px) scale(0.99); }
  .card.sel { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 45%, transparent); }
  .thumb { position: relative; aspect-ratio: 16 / 9; background: var(--surface-2); overflow: hidden; }
  .thumb img, .thumb video, .ph { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .thumb img { opacity: 0; transition: opacity 300ms var(--ease), transform 600ms var(--ease); }
  .thumb img.loaded { opacity: 1; }
  .card:hover .thumb img { transform: scale(1.05); }
  .thumb video { animation: fadeIn 300ms var(--ease) both; }
  @keyframes fadeIn { from { opacity: 0; } }
  .shade { position: absolute; inset: 0; background: linear-gradient(180deg, rgb(0 0 0 / 0.35), transparent 30%, transparent 65%, rgb(0 0 0 / 0.45)); opacity: 0.7; pointer-events: none; }
  .badge {
    position: absolute; right: 8px; bottom: 8px; display: inline-flex; align-items: center; gap: 5px; height: 22px; padding: 0 8px;
    border-radius: 7px; background: rgb(0 0 0 / 0.6); backdrop-filter: blur(6px); color: #fff; font-size: 11.5px; font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .check, .fav {
    position: absolute; top: 8px; width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center;
    background: rgb(0 0 0 / 0.45); backdrop-filter: blur(6px); color: #fff; opacity: 0; transform: scale(0.8);
    transition: opacity 200ms var(--ease), transform 260ms var(--spring), background 200ms;
  }
  .check { left: 8px; border: 2px solid rgb(255 255 255 / 0.7); }
  .check.on { background: var(--accent); border-color: var(--accent); }
  .fav { right: 8px; }
  .fav.on { color: #ffc940; }
  .show { opacity: 1; transform: scale(1); }
  .fav:hover, .check:hover { transform: scale(1.1); }
  .info { padding: 10px 12px 12px; }
  .title { font-weight: 600; font-size: 13.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta { margin-top: 3px; display: flex; gap: 5px; font-size: 12px; color: var(--text-3); white-space: nowrap; overflow: hidden; }
  .game { color: var(--text-2); overflow: hidden; text-overflow: ellipsis; max-width: 50%; }
</style>
