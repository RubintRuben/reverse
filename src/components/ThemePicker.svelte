<script>
  // Live-wallpaper themes: the three built-ins and the user's own theme
  // profiles (an image, a video with sound, or any Wallpaper Engine wallpaper).
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open as openDialog } from '@tauri-apps/plugin-dialog';
  import Icon from './ui/Icon.svelte';
  import Row from './ui/Row.svelte';
  import Toggle from './ui/Toggle.svelte';
  import Slider from './ui/Slider.svelte';
  import Segmented from './ui/Segmented.svelte';
  import Dialog from './ui/Dialog.svelte';
  import { app, setSetting, setSettingNow, loadWallpapers, toast } from '../lib/state.svelte.js';
  import { BUILTIN, WP, isWallpaperTheme, kindOfFile, previewUrl, encodePath } from '../lib/wallpaper/themes.js';

  const t = $derived(app.t);
  const s = $derived(app.settings);
  const env = $derived(app.wallpapers);
  const current = $derived(s.theme);

  let editing = $state(null); // draft custom theme
  let picking = $state(false); // workshop list open
  let filter = $state('');

  onMount(() => loadWallpapers(true));

  const item = (id) => env?.items.find((i) => i.id === id);
  const wsPreview = (id) => {
    const it = item(id);
    return it?.preview ? `${WP}ws/${id}/${encodePath(it.preview)}` : '';
  };
  const isVideo = (p) => /\.(mp4|webm|m4v|mov)$/i.test(p || '');
  const accents = ['', '#ffb36b', '#ff5c93', '#a9b6ff', '#2ee6c5', '#80ff20', '#ffd84d', '#ff5470', '#ffffff'];

  function newDraft(patch) {
    return { id: Math.random().toString(36).slice(2, 10), name: '', kind: 'image', source: '', base: 'dark', accent: '', workshopId: '', file: '', preview: '', ...patch };
  }

  async function addFile() {
    const path = await openDialog({
      multiple: false,
      filters: [{ name: t('imageOrVideo'), extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'mp4', 'webm', 'm4v', 'mov', 'mkv'] }],
    });
    if (!path) return;
    const name = path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '');
    editing = newDraft({ kind: kindOfFile(path), source: path, name: name.slice(0, NAME_MAX) });
  }

  async function addFolder() {
    const dir = await openDialog({ directory: true, defaultPath: env?.workshop || undefined });
    if (!dir) return;
    try {
      const it = await invoke('wallpaper_inspect', { path: dir });
      fromItem(it);
    } catch (e) {
      toast(String(e), 'error');
    }
  }

  const NAME_MAX = 40;

  function fromItem(it) {
    if (!['scene', 'web', 'video'].includes(it.kind)) {
      toast(t('wpUnsupported'), 'error');
      return;
    }
    picking = false;
    editing = newDraft({ kind: it.kind, source: it.path, name: (it.title || it.id).slice(0, NAME_MAX), workshopId: it.id || '', file: it.kind === 'scene' ? '' : it.file, preview: it.preview });
  }

  function edit(c) {
    editing = { ...$state.snapshot(c) };
  }

  async function save() {
    const d = $state.snapshot(editing);
    d.name = d.name.trim().slice(0, NAME_MAX) || t('customTheme');
    const list = [...(s.customThemes || [])];
    const i = list.findIndex((c) => c.id === d.id);
    if (i >= 0) list[i] = d;
    else list.push(d);
    editing = null;
    await setSettingNow({ customThemes: list, theme: `custom:${d.id}` });
  }

  async function remove(c) {
    const list = (s.customThemes || []).filter((x) => x.id !== c.id);
    const patch = { customThemes: list };
    if (current === `custom:${c.id}`) patch.theme = 'dark';
    await setSettingNow(patch);
  }

  const kindLabel = (k) => ({ image: t('kindImage'), video: t('kindVideo'), web: t('kindWeb'), scene: t('kindScene') })[k] || k;
  const shownItems = $derived((env?.items || []).filter((i) => !filter || i.title.toLowerCase().includes(filter.toLowerCase())));
  const hasSound = $derived(current?.startsWith('custom:') && ['video'].includes(s.customThemes?.find((c) => `custom:${c.id}` === current)?.kind));
</script>

<h3 class="sub"><Icon name="wand" size={16} />{t('liveWallpapers')}</h3>
<div class="themes wps">
  {#each BUILTIN as b, i}
    {@const installed = !env || env.installed.has(b.workshop)}
    <button class="theme wpcard" class:on={current === b.id} style="--d:{i * 50}ms" onclick={() => setSetting({ theme: b.id })}>
      <div class="prev" style="background:linear-gradient(135deg, {b.sw[0]}, #000)">
        {#if wsPreview(b.workshop)}
          <img src={wsPreview(b.workshop)} alt="" loading="lazy" />
        {/if}
        <span class="glare"></span>
        {#if env && !installed}<span class="badge">{t('wpNotInstalled')}</span>{/if}
      </div>
      <div class="tname">{t(b.key)}{#if current === b.id}<Icon name="check" size={14} stroke={3} />{/if}</div>
    </button>
  {/each}
</div>

<h3 class="sub"><Icon name="palette" size={16} />{t('customThemes')}</h3>
<div class="themes">
  {#each s.customThemes || [] as c, i (c.id)}
    {@const pv = previewUrl(c)}
    <div class="theme custom" class:on={current === `custom:${c.id}`} style="--d:{i * 40}ms">
      <button class="pick" onclick={() => setSettingNow({ theme: `custom:${c.id}` })}>
        <div class="prev" style="background:{c.base === 'light' ? '#eee' : '#111'}">
          {#if pv && !isVideo(pv)}
            <img src={pv} alt="" loading="lazy" />
          {:else if c.kind === 'video' && !c.file}
            <video src="{WP}t/{encodeURIComponent(c.id)}/file#t=1" muted preload="metadata"></video>
          {/if}
          <span class="glare"></span>
          <span class="kind">{kindLabel(c.kind)}</span>
        </div>
      </button>
      <div class="tname">
        <span class="nm" title={c.name}>{c.name}</span>
        <span class="tools">
          <button class="mini" title={t('edit')} onclick={() => edit(c)}><Icon name="edit" size={13} /></button>
          <button class="mini danger" title={t('delete')} onclick={() => remove(c)}><Icon name="trash" size={13} /></button>
        </span>
      </div>
    </div>
  {/each}
  <div class="theme add">
    <div class="addhead"><Icon name="plus" size={18} />{t('addTheme')}</div>
    <button class="btn sm" onclick={addFile}><Icon name="upload" size={14} />{t('imageOrVideo')}</button>
    <button class="btn sm" onclick={() => (picking = true)} disabled={!env?.items.length}><Icon name="wand" size={14} />{t('fromWallpaperEngine')}</button>
    <button class="btn sm ghost" onclick={addFolder}><Icon name="folder" size={14} />{t('wpFolder')}</button>
  </div>
</div>

{#if isWallpaperTheme(current)}
  <div class="card">
    <Row label={t('bgDim')} hint={t('bgDimHint')}>
      <Slider min={0} max={0.9} step={0.05} value={s.backgroundDim} width="260px" format={(v) => `${Math.round(v * 100)}%`} onchange={(v) => setSetting({ backgroundDim: v })} />
    </Row>
    <Row label={t('bgFx')} hint={t('bgFxHint')}>
      <Toggle checked={s.backgroundFx} onchange={(v) => setSetting({ backgroundFx: v })} />
    </Row>
    {#if hasSound}
      <Row label={t('bgSound')}>
        <Toggle checked={!s.backgroundMuted} onchange={(v) => setSetting({ backgroundMuted: !v })} />
      </Row>
      {#if !s.backgroundMuted}
        <Row label={t('bgVolume')}>
          <Slider min={0} max={1} step={0.05} value={s.backgroundVolume} width="260px" format={(v) => `${Math.round(v * 100)}%`} onchange={(v) => setSetting({ backgroundVolume: v })} />
        </Row>
      {/if}
    {/if}
  </div>
{/if}

{#if editing}
  <Dialog title={t('themeProfile')} width="460px" onclose={() => (editing = null)}>
    <div class="form">
      <label>
        <span>{t('name')}</span>
        <input class="input" maxlength={NAME_MAX} bind:value={editing.name} />
      </label>
      <div class="frow">
        <span>{t('uiBase')}</span>
        <Segmented value={editing.base} onchange={(v) => (editing.base = v)} options={[{ value: 'dark', label: t('themeDark') }, { value: 'light', label: t('themeLight') }]} />
      </div>
      <div class="frow">
        <span>{t('accent')}</span>
        <div class="accs">
          {#each accents as a}
            <button class="acc" class:on={editing.accent === a} title={a || t('accentAuto')} style="background:{a || 'conic-gradient(#ff5c93, #ffd84d, #2ee6c5, #a9b6ff, #ff5c93)'}" onclick={() => (editing.accent = a)}></button>
          {/each}
        </div>
      </div>
      <p class="faint src">{kindLabel(editing.kind)} · {editing.source}</p>
    </div>
    {#snippet actions()}
      <button class="btn ghost" onclick={() => (editing = null)}>{t('cancel')}</button>
      <button class="btn primary" onclick={save}>{t('save')}</button>
    {/snippet}
  </Dialog>
{/if}

{#if picking}
  <Dialog title={t('fromWallpaperEngine')} width="760px" onclose={() => (picking = false)}>
    <input class="input" placeholder={t('searchWallpapers')} bind:value={filter} />
    <div class="wsgrid">
      {#each shownItems as it (it.id)}
        <button class="wsitem" onclick={() => fromItem(it)} title={it.title}>
          <div class="wsprev">
            {#if it.preview && !isVideo(it.preview)}<img src="{WP}ws/{it.id}/{encodePath(it.preview)}" alt="" loading="lazy" />{/if}
            <span class="kind">{kindLabel(it.kind)}</span>
          </div>
          <div class="wstitle">{it.title || it.id}</div>
        </button>
      {/each}
    </div>
  </Dialog>
{/if}

<style>
  .sub { display: flex; align-items: center; gap: 8px; margin: 18px 0 10px; font-size: 14px; color: var(--text-2); text-transform: uppercase; letter-spacing: 0.6px; }
  .sub :global(svg) { color: var(--accent); }
  .themes { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin-bottom: 16px; }
  .theme {
    position: relative; min-width: 0; padding: 8px; border-radius: 14px; background: var(--surface); border: 1px solid var(--border); text-align: left;
    animation: pop 420ms var(--ease) both; animation-delay: var(--d, 0ms); transition: border-color 200ms, transform 300ms var(--spring), box-shadow 250ms;
  }
  @keyframes pop { from { opacity: 0; transform: translateY(8px) scale(0.97); } }
  .theme:hover { transform: translateY(-3px); box-shadow: var(--shadow); }
  .theme.on { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 40%, transparent), 0 10px 30px -12px var(--accent); }
  .prev { position: relative; height: 96px; border-radius: 9px; overflow: hidden; border: 1px solid rgb(127 127 127 / 0.2); }
  .prev img, .prev video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; transition: transform 700ms var(--ease); }
  .theme:hover .prev img, .theme:hover .prev video { transform: scale(1.08); }
  .glare {
    position: absolute; inset: 0; pointer-events: none;
    background: linear-gradient(115deg, transparent 30%, rgb(255 255 255 / 0.22) 45%, transparent 60%);
    transform: translateX(-120%); transition: transform 900ms var(--ease);
  }
  .theme:hover .glare { transform: translateX(120%); }
  .badge, .kind {
    position: absolute; left: 6px; bottom: 6px; padding: 2px 7px; border-radius: 6px; font-size: 11px; font-weight: 700;
    background: rgb(0 0 0 / 0.65); color: #fff; backdrop-filter: blur(4px);
  }
  .badge { background: rgb(255 84 112 / 0.85); }
  .tname { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 8px 4px 2px; font-weight: 600; min-width: 0; }
  .tname :global(svg) { color: var(--accent); flex: none; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pick { display: block; width: 100%; }
  .tools { display: flex; gap: 2px; opacity: 0; transition: opacity 150ms; }
  .theme:hover .tools { opacity: 1; }
  .mini { width: 24px; height: 24px; border-radius: 6px; display: grid; place-items: center; color: var(--text-2); }
  .mini:hover { background: var(--hover); color: var(--text); }
  .mini.danger:hover { color: var(--danger); }
  .mini :global(svg) { color: inherit; }
  .add { display: flex; flex-direction: column; gap: 6px; justify-content: center; border-style: dashed; padding: 12px; }
  .add:hover { transform: none; }
  .addhead { display: flex; align-items: center; gap: 6px; font-weight: 700; margin-bottom: 2px; }
  .add .btn { justify-content: flex-start; }
  .card { background: var(--surface); border: 1px solid var(--border); border-radius: 16px; margin-bottom: 16px; }
  .form { display: flex; flex-direction: column; gap: 14px; color: var(--text); }
  .form label, .frow { display: flex; flex-direction: column; gap: 6px; font-weight: 600; font-size: 13px; }
  .accs { display: flex; gap: 8px; flex-wrap: wrap; }
  .acc { width: 26px; height: 26px; border-radius: 50%; box-shadow: inset 0 0 0 2px rgb(255 255 255 / 0.15); transition: transform 220ms var(--spring), box-shadow 200ms; }
  .acc:hover { transform: scale(1.15); }
  .acc.on { box-shadow: 0 0 0 2px var(--bg-2), 0 0 0 4px var(--text); }
  .src { font-size: 12px; margin: 0; word-break: break-all; }
  .wsgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; margin-top: 12px; max-height: 56vh; overflow-y: auto; padding: 2px; }
  .wsitem { min-width: 0; text-align: left; border-radius: 10px; padding: 6px; background: var(--surface-2); border: 1px solid var(--border); transition: transform 250ms var(--spring), border-color 150ms; }
  .wsitem:hover { transform: translateY(-2px); border-color: var(--accent); }
  .wsprev { position: relative; aspect-ratio: 16 / 10; border-radius: 7px; overflow: hidden; background: #111; }
  .wsprev img { width: 100%; height: 100%; object-fit: cover; }
  .wstitle { font-size: 12.5px; font-weight: 600; padding: 6px 2px 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
</style>
