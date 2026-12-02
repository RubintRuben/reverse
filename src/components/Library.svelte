<script>
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from './ui/Icon.svelte';
  import Segmented from './ui/Segmented.svelte';
  import Select from './ui/Select.svelte';
  import ContextMenu from './ui/ContextMenu.svelte';
  import MediaCard from './MediaCard.svelte';
  import { app, api } from '../lib/state.svelte.js';
  import { prettyKey, fmtLength } from '../lib/i18n.js';
  import { toggleFavorite, menuFor, askDelete, copyItems } from '../lib/actions.js';

  let tab = $state('all');
  let query = $state('');
  let game = $state('');
  let sort = $state('newest');
  let selected = $state(new Set());
  let menu = $state(null);
  let lastClicked = null;

  const t = $derived(app.t);
  const games = $derived([...new Set(app.items.map((i) => i.game).filter(Boolean))].sort());
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    let list = app.items.filter((i) => {
      if (tab === 'clips' && i.kind !== 'clip') return false;
      if (tab === 'screenshots' && i.kind !== 'screenshot') return false;
      if (tab === 'favorites' && !i.favorite) return false;
      if (game && i.game !== game) return false;
      if (q && !(`${i.title} ${i.game}`.toLowerCase().includes(q))) return false;
      return true;
    });
    const cmp = {
      newest: (a, b) => b.created - a.created,
      oldest: (a, b) => a.created - b.created,
      largest: (a, b) => b.size - a.size,
      longest: (a, b) => b.duration - a.duration,
    }[sort];
    return list.sort(cmp);
  });
  const groups = $derived.by(() => {
    if (sort !== 'newest' && sort !== 'oldest') return [{ key: 'all', label: '', items: filtered }];
    const now = new Date();
    const day0 = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const bucket = (ms) => (ms >= day0 ? 'today' : ms >= day0 - 864e5 ? 'yesterday' : ms >= day0 - 6 * 864e5 ? 'thisWeek' : 'earlier');
    const out = [];
    for (const it of filtered) {
      const k = bucket(it.created);
      let g = out.at(-1);
      if (!g || g.key !== k) out.push((g = { key: k, label: t(k), items: [] }));
      g.items.push(it);
    }
    return out;
  });
  const selecting = $derived(selected.size > 0);

  function select(item, e) {
    const s = new Set(selected);
    if (e?.shiftKey && lastClicked) {
      const ids = filtered.map((i) => i.id);
      const [a, b] = [ids.indexOf(lastClicked), ids.indexOf(item.id)].sort((x, y) => x - y);
      ids.slice(a, b + 1).forEach((id) => s.add(id));
    } else if (s.has(item.id)) s.delete(item.id);
    else s.add(item.id);
    lastClicked = item.id;
    selected = s;
  }
  function onKey(e) {
    if (app.viewer || app.dialog || e.target.tagName === 'INPUT') return;
    if (e.key === 'Delete' && selected.size) askDelete([...selected], () => (selected = new Set()));
    if (e.key === 'Escape') selected = new Set();
    if (e.key === 'a' && e.ctrlKey) {
      e.preventDefault();
      selected = new Set(filtered.map((i) => i.id));
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="lib">
  <div class="top">
    <div class="row1">
      <h1>{t('library')}</h1>
      <Segmented
        bind:value={tab}
        options={[
          { value: 'all', label: t('all') },
          { value: 'clips', label: t('clips') },
          { value: 'screenshots', label: t('screenshots') },
          { value: 'favorites', label: t('favorites') },
        ]} />
    </div>
    <div class="row2">
      <div class="search">
        <Icon name="search" size={16} />
        <input class="input" placeholder={t('search')} bind:value={query} />
        {#if query}<button class="clr" onclick={() => (query = '')}><Icon name="x" size={14} /></button>{/if}
      </div>
      {#if games.length > 1}
        <Select width="190px" bind:value={game} options={[{ value: '', label: t('allGames') }, ...games.map((g) => ({ value: g, label: g }))]} />
      {/if}
      <Select
        width="150px"
        bind:value={sort}
        options={[
          { value: 'newest', label: t('sortNewest') },
          { value: 'oldest', label: t('sortOldest') },
          { value: 'largest', label: t('sortLargest') },
          { value: 'longest', label: t('sortLongest') },
        ]} />
      <button class="btn icon" title={t('openFolder')} onclick={() => api.openFolder(tab === 'screenshots' ? 'screenshots' : tab === 'clips' ? 'clips' : 'root')}>
        <Icon name="folder" size={17} />
      </button>
    </div>
  </div>

  <div class="scroll">
    {#if app.items.length === 0}
      <div class="empty" in:fly={{ y: 10, duration: 400 }}>
        <div class="art">
          <img src="/logo.svg" alt="" width="84" height="84" />
          <span class="ring r1"></span><span class="ring r2"></span>
        </div>
        <h2>{t('emptyTitle')}</h2>
        <p>
          {@html t('emptyText', {
            clip: `<span class="kbd">${prettyKey(app.settings.hotkeyClip)}</span>`,
            shot: `<span class="kbd">${prettyKey(app.settings.hotkeyScreenshot)}</span>`,
            t: fmtLength(app.settings.clipSeconds, t),
          })}
        </p>
      </div>
    {:else if filtered.length === 0}
      <div class="empty small"><p>{t('noResults')}</p></div>
    {:else}
      {#each groups as g (g.key)}
        <section>
          {#if g.label}<h4>{g.label} <span>{g.items.length}</span></h4>{/if}
          <div class="grid" class:compact={app.settings.compactCards}>
            {#each g.items as item, i (item.id)}
              <MediaCard
                {item}
                index={i}
                selected={selected.has(item.id)}
                {selecting}
                onopen={() => (app.viewer = item.id)}
                onselect={(e) => select(item, e)}
                onfav={() => toggleFavorite(item)}
                onmenu={(e) => (menu = { x: e.clientX, y: e.clientY, items: menuFor(item) })} />
            {/each}
          </div>
        </section>
      {/each}
    {/if}
  </div>

  {#if selecting}
    <div class="selbar" transition:fly={{ y: 30, duration: 300, easing: cubicOut }}>
      <span class="count">{t('selected', { n: selected.size })}</span>
      <button class="btn sm ghost" onclick={() => (selected = new Set(filtered.map((i) => i.id)))}>{t('selectAll')}</button>
      <button class="btn sm" onclick={() => copyItems([...selected])}><Icon name="copy" size={14} />{t('copy')}</button>
      <button class="btn sm danger" onclick={() => askDelete([...selected], () => (selected = new Set()))}><Icon name="trash" size={14} />{t('delete')}</button>
      <button class="btn sm icon ghost" onclick={() => (selected = new Set())}><Icon name="x" size={15} /></button>
    </div>
  {/if}

  {#if menu}
    <ContextMenu {...menu} onclose={() => (menu = null)} />
  {/if}
</div>

<style>
  .lib { position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .top { padding: 10px 28px 14px; display: flex; flex-direction: column; gap: 14px; }
  .row1 { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  h1 { margin: 0; font-size: 26px; font-weight: 800; letter-spacing: -0.4px; }
  .row2 { display: flex; gap: 10px; align-items: center; }
  .search { position: relative; flex: 1; min-width: 160px; display: flex; align-items: center; }
  .search > :global(svg) { position: absolute; left: 12px; color: var(--text-3); pointer-events: none; }
  .search .input { padding-left: 36px; }
  .clr { position: absolute; right: 8px; width: 24px; height: 24px; display: grid; place-items: center; border-radius: 6px; color: var(--text-3); }
  .clr:hover { background: var(--hover); color: var(--text); }
  .scroll { flex: 1; overflow-y: auto; padding: 0 28px 90px; scrollbar-gutter: stable; }
  section { margin-bottom: 22px; }
  h4 { margin: 6px 0 12px; font-size: 12px; text-transform: uppercase; letter-spacing: 0.8px; color: var(--text-3); font-weight: 700; }
  h4 span { margin-left: 6px; color: var(--text-3); opacity: 0.7; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 16px; }
  .grid.compact { grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 12px; }
  .empty { height: 100%; min-height: 380px; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; }
  .empty.small { min-height: 200px; color: var(--text-2); }
  .empty h2 { margin: 26px 0 6px; font-size: 20px; }
  .empty p { margin: 0; max-width: 420px; color: var(--text-2); line-height: 1.8; }
  .art { position: relative; width: 84px; height: 84px; }
  .art img { position: relative; z-index: 1; filter: drop-shadow(0 12px 24px rgb(0 0 0 / 0.3)); animation: float 4s ease-in-out infinite; }
  @keyframes float { 50% { transform: translateY(-6px); } }
  .ring { position: absolute; inset: -14px; border-radius: 30px; border: 2px solid var(--accent); opacity: 0; animation: ring 3s ease-out infinite; }
  .r2 { animation-delay: 1.5s; }
  @keyframes ring { 0% { transform: scale(0.85); opacity: 0.5; } 100% { transform: scale(1.5); opacity: 0; } }
  .selbar {
    position: absolute; left: 50%; bottom: 20px; translate: -50% 0; display: flex; align-items: center; gap: 8px; padding: 8px 8px 8px 16px;
    border-radius: 14px; background: var(--glass); backdrop-filter: blur(16px); border: 1px solid var(--border-2); box-shadow: var(--shadow-lg); z-index: 20;
  }
  .count { font-weight: 700; margin-right: 6px; }
</style>
