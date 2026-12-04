<script>
  import { onMount } from 'svelte';
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { pageIn } from '../lib/motion.js';
  import { open as openDialog } from '@tauri-apps/plugin-dialog';
  import { getVersion } from '@tauri-apps/api/app';
  import { listen } from '@tauri-apps/api/event';
  import Icon from './ui/Icon.svelte';
  import Row from './ui/Row.svelte';
  import Toggle from './ui/Toggle.svelte';
  import Segmented from './ui/Segmented.svelte';
  import Select from './ui/Select.svelte';
  import Slider from './ui/Slider.svelte';
  import HotkeyInput from './ui/HotkeyInput.svelte';
  import ThemePicker from './ThemePicker.svelte';
  import { app, api, setSetting } from '../lib/state.svelte.js';
  import { checkForUpdate } from '../lib/updater.svelte.js';
  import { fmtBytes, fmtLength } from '../lib/i18n.js';

  const t = $derived(app.t);
  const s = $derived(app.settings);
  let section = $state('recording');
  let monitors = $state([]);
  let devices = $state({ outputs: [], inputs: [] });
  let encoders = $state({ list: [], active: '' });
  let storage = $state(null);
  let version = $state('');
  let checking = $state(false);
  let upToDate = $state(false);

  const sections = [
    { id: 'recording', icon: 'film', key: 'sRecording' },
    { id: 'audio', icon: 'speaker', key: 'sAudio' },
    { id: 'recorder', icon: 'record', key: 'sRecorder' },
    { id: 'achievements', icon: 'trophy', key: 'sAchievements' },
    { id: 'hotkeys', icon: 'keyboard', key: 'sHotkeys' },
    { id: 'screenshots', icon: 'camera', key: 'sScreenshots' },
    { id: 'storage', icon: 'drive', key: 'sStorage' },
    { id: 'appearance', icon: 'palette', key: 'sAppearance' },
    { id: 'notifications', icon: 'bell', key: 'sNotifications' },
    { id: 'general', icon: 'sliders', key: 'sGeneral' },
    { id: 'about', icon: 'info', key: 'sAbout' },
  ];

  async function refresh() {
    [monitors, devices, encoders, storage] = await Promise.all([api.monitors(), api.audioDevices(), api.encoders(), api.storage()]);
  }
  onMount(() => {
    refresh();
    getVersion().then((v) => (version = v));
    const un = listen('app-download', ({ payload: p }) => {
      const a = apps[p.repo];
      if (a?.busy) a.pct = p.total ? Math.floor((p.received / p.total) * 100) : 0;
    });
    return () => un.then((f) => f());
  });

  // Other apps by the same author, downloaded from their latest GitHub release.
  const otherApps = [
    { repo: 'RubintRuben/ytdownloader', name: 'Downloader', icon: '/apps/downloader.png', desc: 'appDownloaderDesc' },
  ];
  let apps = $state(Object.fromEntries(otherApps.map((a) => [a.repo, { release: null, busy: false, pct: 0, path: '', error: '' }])));
  $effect(() => {
    if (section !== 'about') return;
    for (const a of otherApps) {
      const st = apps[a.repo];
      if (!st.release) api.appRelease(a.repo).then((r) => (st.release = r)).catch(() => {});
    }
  });
  async function downloadApp(repo) {
    const st = apps[repo];
    st.busy = true;
    st.pct = 0;
    st.error = '';
    try {
      st.path = await api.appDownload(repo);
    } catch (e) {
      st.error = String(e);
    }
    st.busy = false;
  }
  async function openApp(repo) {
    const st = apps[repo];
    try {
      await api.appOpen(st.path);
    } catch (e) {
      st.error = String(e);
    }
  }
  $effect(() => {
    // keep the disk estimate fresh
    s.clipSeconds; s.bitrateMbps; s.libraryDir; s.bufferDir;
    const h = setTimeout(() => api.storage().then((x) => (storage = x)), 400);
    return () => clearTimeout(h);
  });

  const lengths = [15, 30, 60, 120, 300, 600, 900, 1800];
  const qualityPresets = [
    { v: 10, k: 'Low' }, { v: 20, k: 'Medium' }, { v: 30, k: 'High' }, { v: 50, k: 'Ultra' },
  ];
  const themes = [
    { id: 'system', key: 'themeSystem', sw: ['#101014', '#f4f4f8', '#8b6cff'] },
    { id: 'dark', key: 'themeDark', sw: ['#0e0e12', '#1e1e27', '#8b6cff'] },
    { id: 'light', key: 'themeLight', sw: ['#f4f4f8', '#ffffff', '#6d4dff'] },
    { id: 'aurora', key: 'themeAurora', sw: ['#061317', '#112a33', '#2ee6c5'] },
    { id: 'ember', key: 'themeEmber', sw: ['#120b09', '#261915', '#ff7a3d'] },
    { id: 'sakura', key: 'themeSakura', sw: ['#fff5f8', '#ffffff', '#ff5c93'] },
  ];
  const accents = ['', '#8b6cff', '#3b82f6', '#06b6d4', '#22c55e', '#eab308', '#f97316', '#ef4444', '#ec4899'];

  async function pickFolder(key) {
    const dir = await openDialog({ directory: true, defaultPath: s[key] || undefined });
    if (dir) setSetting({ [key]: dir });
  }
  async function check() {
    checking = true;
    upToDate = false;
    const u = await checkForUpdate(true);
    checking = false;
    upToDate = !u;
  }
  function testSound() {
    const ctx = new AudioContext();
    const g = ctx.createGain();
    g.gain.value = 0.25 * s.soundVolume;
    g.connect(ctx.destination);
    [[880, 0], [1318.5, 0.07]].forEach(([f, d]) => {
      const o = ctx.createOscillator();
      const e = ctx.createGain();
      o.frequency.value = f;
      e.gain.setValueAtTime(0, ctx.currentTime + d);
      e.gain.linearRampToValueAtTime(1, ctx.currentTime + d + 0.006);
      e.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + d + 0.3);
      o.connect(e).connect(g);
      o.start(ctx.currentTime + d);
      o.stop(ctx.currentTime + d + 0.32);
    });
  }
  const encLabel = (id) => encoders.list.find((e) => e.id === id)?.label ?? id;
</script>

<div class="settings">
  <nav>
    <h1>{t('settings')}</h1>
    {#each sections as sec}
      <button class:active={section === sec.id} onclick={() => (section = sec.id)}>
        <Icon name={sec.icon} size={17} />{t(sec.key)}
      </button>
    {/each}
  </nav>

  <div class="scroll">
    {#key section}
      <div class="pane" in:pageIn={{ x: 16, duration: 320, easing: cubicOut }}>
        {#if section === 'recording'}
          <h2>{t('sRecording')}</h2>
          <div class="card">
            <Row label={t('bufferEnabled')} hint={t('bufferEnabledHint')} icon="film">
              <Toggle checked={s.bufferEnabled} onchange={(v) => setSetting({ bufferEnabled: v })} />
            </Row>
            <Row label={t('clipClipboard')} hint={t('clipClipboardHint')} icon="copy">
              <Toggle checked={s.clipClipboard} onchange={(v) => setSetting({ clipClipboard: v })} />
            </Row>
            <Row label={t('clipLength')} hint={t('clipLengthHint')} vertical>
              <div class="chips">
                {#each lengths as l}
                  <button class="chip" class:on={s.clipSeconds === l} onclick={() => setSetting({ clipSeconds: l })}>{fmtLength(l, t)}</button>
                {/each}
              </div>
              <Slider width="100%" min={5} max={1800} step={5} value={s.clipSeconds} format={(v) => fmtLength(v, t)} onchange={(v) => setSetting({ clipSeconds: v })} />
              {#if storage}<div class="note"><Icon name="drive" size={14} />{t('bufferDisk', { s: fmtBytes(storage.bufferEstimateBytes) })}</div>{/if}
            </Row>
            <Row label={t('captureTarget')} hint={t('targetHint')} vertical>
              <Segmented
                value={s.captureTarget}
                onchange={(v) => setSetting({ captureTarget: v })}
                options={[{ value: 'ask', label: t('targetAsk') }, { value: 'game', label: t('targetGame') }, { value: 'screen', label: t('targetScreen') }]} />
            </Row>
            {#if s.captureTarget === 'ask'}
              <Row label={t('askTimeout')}>
                <Slider min={1000} max={8000} step={500} value={s.askTimeoutMs} format={(v) => (v / 1000).toFixed(1) + ' s'} onchange={(v) => setSetting({ askTimeoutMs: v })} />
              </Row>
            {/if}
          </div>

          <div class="card">
            <Row label={t('monitor')} icon="monitor">
              <Select
                width="280px"
                value={s.monitor}
                onchange={(v) => setSetting({ monitor: v })}
                options={[
                  { value: 'primary', label: monitors.find((m) => m.primary)?.label ?? 'Primary' , hint: 'Primary'},
                  ...monitors.filter((m) => !m.primary).map((m) => ({ value: m.id, label: m.label })),
                ]} />
            </Row>
            <Row label={t('resolution')}>
              <Select
                width="200px"
                value={s.resolution}
                onchange={(v) => setSetting({ resolution: v })}
                options={[
                  { value: 'native', label: t('native') },
                  { value: '1440', label: '1440p' },
                  { value: '1080', label: '1080p' },
                  { value: '900', label: '900p' },
                  { value: '720', label: '720p' },
                ]} />
            </Row>
            <Row label={t('fpsLabel')}>
              <Segmented value={s.fps} onchange={(v) => setSetting({ fps: v })} options={[30, 60, 120, 144, 165, 240].map((f) => ({ value: f, label: String(f) }))} />
            </Row>
            <Row label={t('bitrate')} hint={t('bitrateHint')} vertical>
              <div class="chips">
                {#each qualityPresets as q}
                  <button class="chip" class:on={s.bitrateMbps === q.v} onclick={() => setSetting({ bitrateMbps: q.v })}>{q.k} · {q.v} Mbps</button>
                {/each}
              </div>
              <Slider width="100%" min={2} max={150} value={s.bitrateMbps} format={(v) => v + ' Mbps'} onchange={(v) => setSetting({ bitrateMbps: v })} />
            </Row>
          </div>

          <div class="card">
            <Row label={t('encoder')} icon="sparkle">
              <Select
                width="300px"
                value={s.encoder}
                onchange={(v) => setSetting({ encoder: v })}
                options={[
                  { value: 'auto', label: `${t('encoderAuto')} · ${encLabel(encoders.active)}` },
                  ...encoders.list.map((e) => ({ value: e.id, label: e.label, disabled: !e.available, hint: e.available ? '' : t('unavailable') })),
                ]} />
            </Row>
            <Row label={t('preset')}>
              <Segmented
                value={s.qualityPreset}
                onchange={(v) => setSetting({ qualityPreset: v })}
                options={[{ value: 'performance', label: t('performance') }, { value: 'balanced', label: t('balanced') }, { value: 'quality', label: t('quality') }]} />
            </Row>
            <Row label={t('rateControl')}>
              <Segmented value={s.rateControl} onchange={(v) => setSetting({ rateControl: v })} options={[{ value: 'cbr', label: t('cbr') }, { value: 'vbr', label: t('vbr') }]} />
            </Row>
            <Row label={t('constantFps')} hint={t('constantFpsHint')}>
              <Toggle checked={s.constantFps} onchange={(v) => setSetting({ constantFps: v })} />
            </Row>
            <Row label={t('captureCursor')}>
              <Toggle checked={s.captureCursor} onchange={(v) => setSetting({ captureCursor: v })} />
            </Row>
            <Row label={t('highPriority')} hint={t('highPriorityHint')}>
              <Toggle checked={s.highPriority} onchange={(v) => setSetting({ highPriority: v })} />
            </Row>
          </div>
        {:else if section === 'audio'}
          <h2>{t('sAudio')}</h2>
          <div class="card">
            <Row label={t('systemAudio')} icon="speaker">
              <Toggle checked={s.recordSystemAudio} onchange={(v) => setSetting({ recordSystemAudio: v })} />
            </Row>
            <Row label={t('device')} disabled={!s.recordSystemAudio}>
              <Select
                width="300px"
                value={s.systemDevice}
                onchange={(v) => setSetting({ systemDevice: v })}
                options={[{ value: '', label: t('defaultDevice') }, ...devices.outputs.map((d) => ({ value: d.id, label: d.name }))]} />
            </Row>
            <Row label={t('volume')} disabled={!s.recordSystemAudio}>
              <Slider min={0} max={2} step={0.05} value={s.systemVolume} format={(v) => Math.round(v * 100) + '%'} onchange={(v) => setSetting({ systemVolume: v })} />
            </Row>
          </div>
          <div class="card">
            <Row label={t('microphone')} icon="mic">
              <Toggle checked={s.recordMic} onchange={(v) => setSetting({ recordMic: v })} />
            </Row>
            <Row label={t('device')} disabled={!s.recordMic}>
              <Select
                width="300px"
                value={s.micDevice}
                onchange={(v) => setSetting({ micDevice: v })}
                options={[{ value: '', label: t('defaultDevice') }, ...devices.inputs.map((d) => ({ value: d.id, label: d.name }))]} />
            </Row>
            <Row label={t('volume')} disabled={!s.recordMic}>
              <Slider min={0} max={3} step={0.05} value={s.micVolume} format={(v) => Math.round(v * 100) + '%'} onchange={(v) => setSetting({ micVolume: v })} />
            </Row>
          </div>
          <div class="card">
            <Row label={t('separateTracks')} hint={t('separateTracksHint')}>
              <Toggle checked={s.separateTracks} onchange={(v) => setSetting({ separateTracks: v })} />
            </Row>
            <Row label={t('audioBitrate')}>
              <Segmented value={s.audioBitrateKbps} onchange={(v) => setSetting({ audioBitrateKbps: v })} options={[128, 160, 192, 256, 320].map((b) => ({ value: b, label: b + 'k' }))} />
            </Row>
          </div>
        {:else if section === 'hotkeys'}
          <h2>{t('sHotkeys')}</h2>
          <p class="lead">{t('hotkeyHint')}</p>
          <div class="card">
            <Row label={t('hotkeyClip')} icon="clip" hint={app.status?.hotkeyErrors?.includes('clip') ? t('hotkeyTaken') : ''}>
              <HotkeyInput value={s.hotkeyClip} error={app.status?.hotkeyErrors?.includes('clip')} onchange={(v) => setSetting({ hotkeyClip: v })} />
            </Row>
            <Row label={t('hotkeyShot')} icon="camera" hint={app.status?.hotkeyErrors?.includes('screenshot') ? t('hotkeyTaken') : ''}>
              <HotkeyInput value={s.hotkeyScreenshot} error={app.status?.hotkeyErrors?.includes('screenshot')} onchange={(v) => setSetting({ hotkeyScreenshot: v })} />
            </Row>
            <Row label={t('hotkeyRecord')} icon="record" hint={app.status?.hotkeyErrors?.includes('record') ? t('hotkeyTaken') : ''}>
              <HotkeyInput value={s.hotkeyRecord} error={app.status?.hotkeyErrors?.includes('record')} onchange={(v) => setSetting({ hotkeyRecord: v })} />
            </Row>
          </div>
        {:else if section === 'recorder'}
          <h2>{t('sRecorder')}</h2>
          <p class="lead">{t('recHint')}</p>
          <div class="card">
            <Row label={t('hotkeyRecord')} icon="record" hint={app.status?.hotkeyErrors?.includes('record') ? t('hotkeyTaken') : ''}>
              <HotkeyInput value={s.hotkeyRecord} error={app.status?.hotkeyErrors?.includes('record')} onchange={(v) => setSetting({ hotkeyRecord: v })} />
            </Row>
            <Row label={t('recIndicator')} hint={t('recIndicatorHint')}>
              <Toggle checked={s.recordIndicator} onchange={(v) => setSetting({ recordIndicator: v })} />
            </Row>
            <Row label={t('recIndicatorPos')} disabled={!s.recordIndicator}>
              <div class="posgrid two">
                {#each ['top-left', 'top-right', 'bottom-left', 'bottom-right'] as p}
                  <button class="pos" class:on={s.recordIndicatorPosition === p} aria-label={p} onclick={() => setSetting({ recordIndicatorPosition: p })}><span class="rdot"></span></button>
                {/each}
              </div>
            </Row>
          </div>
          <button class="btn primary" onclick={() => api.toggleRecording()}>
            <Icon name="record" size={15} />{app.status?.recordingSince ? t('stopRecording') : t('recordScreen')}
          </button>
        {:else if section === 'achievements'}
          <h2>{t('sAchievements')}</h2>
          <div class="card">
            <Row label={t('achievementClips')} hint={t('achievementClipsHint')} icon="trophy">
              <Toggle checked={s.achievementClips} onchange={(v) => setSetting({ achievementClips: v })} />
            </Row>
            <Row label={t('achievementSeconds')} disabled={!s.achievementClips} vertical>
              <div class="chips">
                {#each [10, 15, 20, 30, 45, 60] as l}
                  <button class="chip" class:on={s.achievementSeconds === l} onclick={() => setSetting({ achievementSeconds: l })}>{fmtLength(l, t)}</button>
                {/each}
              </div>
              <Slider width="100%" min={5} max={300} step={5} value={s.achievementSeconds} format={(v) => fmtLength(v, t)} onchange={(v) => setSetting({ achievementSeconds: v })} />
            </Row>
            <Row label={t('achievementAfter')} disabled={!s.achievementClips}>
              <Slider min={0} max={15} step={1} value={s.achievementAfterSeconds} format={(v) => v + ' ' + t('seconds')} onchange={(v) => setSetting({ achievementAfterSeconds: v })} />
            </Row>
          </div>
          {#if app.status?.steamMissing}<p class="lead">{t('achievementSteamMissing')}</p>{/if}
        {:else if section === 'screenshots'}
          <h2>{t('sScreenshots')}</h2>
          <div class="card">
            <Row label={t('shotFormat')} icon="image">
              <Segmented value={s.screenshotFormat} onchange={(v) => setSetting({ screenshotFormat: v })} options={[{ value: 'png', label: 'PNG' }, { value: 'jpg', label: 'JPG' }, { value: 'webp', label: 'WebP' }]} />
            </Row>
            {#if s.screenshotFormat === 'jpg'}
              <Row label={t('shotQuality')}>
                <Slider min={50} max={100} value={s.screenshotQuality} format={(v) => v + '%'} onchange={(v) => setSetting({ screenshotQuality: v })} />
              </Row>
            {/if}
            <Row label={t('shotClipboard')} icon="copy">
              <Toggle checked={s.screenshotClipboard} onchange={(v) => setSetting({ screenshotClipboard: v })} />
            </Row>
          </div>
        {:else if section === 'storage'}
          <h2>{t('sStorage')}</h2>
          {#if storage}
            <div class="card usage">
              <div class="ubar">
                <span style="width:{Math.max(2, (storage.libraryBytes / Math.max(1, storage.libraryBytes + storage.freeBytes)) * 100)}%"></span>
              </div>
              <div class="ustats">
                <b>{t('used', { u: fmtBytes(storage.libraryBytes) })}</b>
                <span class="muted">{t('items', { c: storage.clips, s: storage.screenshots })}</span>
                <span class="grow"></span>
                <span class="muted">{t('free', { f: fmtBytes(storage.freeBytes) })}</span>
              </div>
            </div>
          {/if}
          <div class="card">
            <Row label={t('libraryFolder')} hint={s.libraryDir} icon="folder">
              <button class="btn sm" onclick={() => api.openFolder('root')}><Icon name="folder" size={14} />{t('open')}</button>
              <button class="btn sm" onclick={() => pickFolder('libraryDir')}>{t('change')}</button>
            </Row>
            <Row label={t('bufferFolder')} hint={`${storage?.bufferDir ?? ''} — ${t('bufferFolderHint')}`} icon="drive">
              {#if s.bufferDir}<button class="btn sm ghost" onclick={() => setSetting({ bufferDir: '' })}>{t('reset')}</button>{/if}
              <button class="btn sm" onclick={() => pickFolder('bufferDir')}>{t('change')}</button>
            </Row>
            <Row label={t('storageLimit')} hint={t('storageLimitHint')}>
              <Select
                width="170px"
                value={s.storageLimitGb}
                onchange={(v) => setSetting({ storageLimitGb: v })}
                options={[{ value: 0, label: t('unlimited') }, ...[10, 25, 50, 100, 250, 500].map((g) => ({ value: g, label: `${g} GB` }))]} />
            </Row>
          </div>
        {:else if section === 'appearance'}
          <h2>{t('sAppearance')}</h2>
          <ThemePicker />
          <h3 class="sub">{t('classicThemes')}</h3>
          <div class="themes">
            {#each themes as th, i}
              <button class="theme" class:on={s.theme === th.id} style="--d:{i * 40}ms" onclick={() => setSetting({ theme: th.id })}>
                <div class="prev" style="background:{th.sw[0]}">
                  {#if th.id === 'system'}<div class="half" style="background:{th.sw[1]}"></div>{/if}
                  <div class="pside" style="background:{th.sw[1]}"></div>
                  <div class="pcard" style="background:{th.sw[1]}"><span style="background:{th.sw[2]}"></span></div>
                  <div class="pcard two" style="background:{th.sw[1]}"><span style="background:{th.sw[2]}; opacity:.6"></span></div>
                </div>
                <div class="tname">{t(th.key)}{#if s.theme === th.id}<Icon name="check" size={14} stroke={3} />{/if}</div>
              </button>
            {/each}
          </div>
          <div class="card">
            <Row label={t('accent')} icon="palette">
              <div class="accents">
                {#each accents as a}
                  <button
                    class="acc"
                    class:on={s.accent === a}
                    title={a || t('accentDefault')}
                    style="background:{a || 'var(--grad)'}"
                    onclick={() => setSetting({ accent: a })}></button>
                {/each}
              </div>
            </Row>
            <Row label={t('language')}>
              <Segmented value={s.language} onchange={(v) => setSetting({ language: v })} options={[{ value: 'auto', label: t('langAuto') }, { value: 'hu', label: 'Magyar' }, { value: 'en', label: 'English' }]} />
            </Row>
            <Row label={t('animations')}>
              <Toggle checked={s.animations} onchange={(v) => setSetting({ animations: v })} />
            </Row>
            <Row label={t('hoverPreview')}>
              <Toggle checked={s.hoverPreview} onchange={(v) => setSetting({ hoverPreview: v })} />
            </Row>
            <Row label={t('compactCards')}>
              <Toggle checked={s.compactCards} onchange={(v) => setSetting({ compactCards: v })} />
            </Row>
          </div>
        {:else if section === 'notifications'}
          <h2>{t('sNotifications')}</h2>
          <div class="card">
            <Row label={t('overlay')} hint={t('overlayHint')} icon="bell">
              <Toggle checked={s.overlayNotifications} onchange={(v) => setSetting({ overlayNotifications: v })} />
            </Row>
            <Row label={t('overlayPosition')}>
              <div class="posgrid">
                {#each ['top-left', 'top-center', 'top-right', 'bottom-left', '', 'bottom-right'] as p}
                  {#if p}
                    <button class="pos" class:on={s.overlayPosition === p} aria-label={p} onclick={() => setSetting({ overlayPosition: p })}><span></span></button>
                  {:else}<span></span>{/if}
                {/each}
              </div>
            </Row>
            <Row label={t('sound')}>
              <Toggle checked={s.soundEnabled} onchange={(v) => setSetting({ soundEnabled: v })} />
            </Row>
            <Row label={t('soundVolume')} disabled={!s.soundEnabled}>
              <Slider min={0} max={1} step={0.05} value={s.soundVolume} format={(v) => Math.round(v * 100) + '%'} onchange={(v) => setSetting({ soundVolume: v })} />
              <button class="btn sm" onclick={testSound}>{t('test')}</button>
            </Row>
          </div>
        {:else if section === 'general'}
          <h2>{t('sGeneral')}</h2>
          <div class="card">
            <Row label={t('autostart')} hint={t('autostartHint')} icon="power">
              <Toggle checked={s.autostart} onchange={(v) => setSetting({ autostart: v })} />
            </Row>
            <Row label={t('startMinimized')} disabled={!s.autostart}>
              <Toggle checked={s.startMinimized} onchange={(v) => setSetting({ startMinimized: v })} />
            </Row>
            <Row label={t('closeToTray')} hint={t('closeToTrayHint')}>
              <Toggle checked={s.closeToTray} onchange={(v) => setSetting({ closeToTray: v })} />
            </Row>
          </div>
          <button class="btn danger" onclick={() => api.quit()}><Icon name="power" size={15} />{t('quit')}</button>
        {:else if section === 'about'}
          <h2>{t('sAbout')}</h2>
          <div class="card about">
            <img src="/logo.svg" alt="" width="64" height="64" />
            <div class="ainfo">
              <div class="aname">Reverse</div>
              <div class="muted">{t('version', { v: version })}</div>
              <div class="faint small">{t('updateHint')}</div>
            </div>
            <button class="btn primary" disabled={checking} onclick={check}>
              <span class:spin={checking}><Icon name="refresh" size={15} /></span>
              {checking ? t('checking') : t('checkUpdates')}
            </button>
          </div>
          {#if upToDate}<p class="ok" in:fly={{ y: 6, duration: 250 }}><Icon name="check" size={15} />{t('upToDate')}</p>{/if}
          <div class="card">
            <Row label={t('autoUpdate')}>
              <Toggle checked={s.checkUpdates} onchange={(v) => setSetting({ checkUpdates: v })} />
            </Row>
          </div>
          <h3 class="sub">{t('otherApps')}</h3>
          {#each otherApps as a}
            {@const st = apps[a.repo]}
            <div class="card oapp">
              <img src={a.icon} alt="" width="52" height="52" />
              <div class="oinfo">
                <div class="oname">
                  {a.name}
                  {#if st.release}<span class="faint small">v{st.release.version}{st.release.size ? ` · ${fmtBytes(st.release.size)}` : ''}</span>{/if}
                </div>
                <div class="muted small">{t(a.desc)}</div>
                {#if st.busy}
                  <div class="obar"><span style="width: {st.pct}%"></span></div>
                {:else if st.error}
                  <div class="oerr small">{t('appDownloadFailed', { e: st.error })}</div>
                {:else if st.path}
                  <div class="ok small" in:fly={{ y: 4, duration: 220 }}><Icon name="check" size={13} />{t('appDownloaded')}</div>
                {/if}
              </div>
              {#if st.path && !st.busy}
                <button class="btn" title={t('appShow')} onclick={() => api.appReveal(st.path)}><Icon name="folder" size={15} /></button>
                <button class="btn primary" onclick={() => openApp(a.repo)}><Icon name="play" size={15} />{t('appOpen')}</button>
              {:else}
                <button class="btn primary" disabled={st.busy} onclick={() => downloadApp(a.repo)}>
                  <Icon name="export" size={15} />{st.busy ? t('appDownloading', { p: st.pct }) : t('appDownload')}
                </button>
              {/if}
            </div>
          {/each}
        {/if}
      </div>
    {/key}
  </div>
</div>

<style>
  .settings { flex: 1; min-height: 0; display: flex; }
  nav { width: 230px; flex: none; padding: 10px 14px; display: flex; flex-direction: column; gap: 2px; }
  nav h1 { margin: 0 8px 14px; font-size: 26px; font-weight: 800; letter-spacing: -0.4px; }
  nav button {
    display: flex; align-items: center; gap: 11px; height: 38px; padding: 0 12px; border-radius: 10px;
    color: var(--text-2); font-weight: 600; transition: background 180ms, color 180ms, transform 180ms var(--ease);
  }
  nav button:hover { background: var(--hover); color: var(--text); }
  nav button.active { background: var(--surface-2); color: var(--text); box-shadow: inset 0 0 0 1px var(--border); }
  nav button.active :global(svg) { color: var(--accent); }
  .scroll { flex: 1; overflow-y: auto; padding: 14px 32px 60px 8px; scrollbar-gutter: stable; }
  .pane { max-width: 860px; }
  h2 { margin: 4px 0 16px; font-size: 20px; }
  .lead { margin: -6px 0 14px; color: var(--text-2); }
  .card { background: var(--surface); border: 1px solid var(--border); border-radius: 16px; margin-bottom: 16px; overflow: visible; }
  .chips { display: flex; gap: 6px; flex-wrap: wrap; }
  .chip {
    height: 30px; padding: 0 12px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--border);
    font-weight: 600; font-size: 12.5px; color: var(--text-2); transition: all 200ms var(--ease);
  }
  .chip:hover { color: var(--text); border-color: var(--border-2); }
  .chip.on { background: var(--grad); color: var(--on-accent); border-color: transparent; box-shadow: 0 4px 14px -6px var(--accent); }
  .note { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-2); }
  .usage { padding: 16px 18px; }
  .ubar { height: 10px; border-radius: 99px; background: var(--surface-3); overflow: hidden; }
  .ubar span { display: block; height: 100%; background: var(--grad); border-radius: 99px; animation: grow 900ms var(--ease) both; transform-origin: left; }
  @keyframes grow { from { transform: scaleX(0); } }
  .ustats { display: flex; gap: 12px; margin-top: 10px; font-size: 13px; align-items: baseline; }
  .grow { flex: 1; }
  .sub { margin: 18px 0 10px; font-size: 14px; color: var(--text-2); text-transform: uppercase; letter-spacing: 0.6px; }
  .themes { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-bottom: 16px; }
  .theme {
    padding: 8px; border-radius: 14px; background: var(--surface); border: 1px solid var(--border); text-align: left;
    animation: pop 420ms var(--ease) both; animation-delay: var(--d); transition: border-color 200ms, transform 250ms var(--ease), box-shadow 250ms;
  }
  @keyframes pop { from { opacity: 0; transform: translateY(8px) scale(0.97); } }
  .theme:hover { transform: translateY(-2px); box-shadow: var(--shadow); }
  .theme.on { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 40%, transparent); }
  .prev { position: relative; height: 84px; border-radius: 9px; overflow: hidden; border: 1px solid rgb(127 127 127 / 0.2); }
  .half { position: absolute; inset: 0 0 0 50%; opacity: 0.9; }
  .pside { position: absolute; left: 6px; top: 6px; bottom: 6px; width: 22%; border-radius: 5px; opacity: 0.8; }
  .pcard { position: absolute; left: 30%; right: 8px; top: 8px; height: 30px; border-radius: 6px; display: flex; align-items: flex-end; padding: 5px; }
  .pcard.two { top: 44px; }
  .pcard span { width: 40%; height: 6px; border-radius: 3px; }
  .tname { display: flex; align-items: center; justify-content: space-between; padding: 8px 4px 2px; font-weight: 600; }
  .tname :global(svg) { color: var(--accent); }
  .accents { display: flex; gap: 8px; flex-wrap: wrap; }
  .acc { width: 26px; height: 26px; border-radius: 50%; box-shadow: inset 0 0 0 2px rgb(255 255 255 / 0.15); transition: transform 220ms var(--spring), box-shadow 200ms; }
  .acc:hover { transform: scale(1.15); }
  .acc.on { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--text); }
  .posgrid { display: grid; grid-template-columns: repeat(3, 42px); grid-template-rows: repeat(2, 28px); gap: 5px; padding: 6px; border-radius: 10px; background: var(--surface-2); border: 1px solid var(--border); }
  .pos { border-radius: 6px; display: grid; place-items: center; transition: background 150ms; }
  .pos span { width: 16px; height: 8px; border-radius: 3px; background: var(--text-3); transition: background 200ms, transform 250ms var(--spring); }
  .pos:hover { background: var(--hover); }
  .pos.on span { background: var(--accent); transform: scale(1.2); }
  .posgrid.two { grid-template-columns: repeat(2, 42px); }
  .pos span.rdot { width: 9px; height: 9px; border-radius: 50%; }
  .pos.on span.rdot { background: #ff2d4a; }
  .about { display: flex; align-items: center; flex-wrap: wrap; gap: 16px; padding: 18px; }
  .ainfo { flex: 1; min-width: 180px; }
  .about .btn, .oapp .btn { flex: none; }
  .about img { filter: drop-shadow(0 8px 18px rgb(0 0 0 / 0.3)); }
  .aname { font-size: 20px; font-weight: 800; }
  .small { font-size: 12px; margin-top: 2px; }
  .spin { display: flex; animation: spin 0.9s linear infinite; }
  .ok { display: flex; align-items: center; gap: 6px; color: var(--success); font-weight: 600; margin: -4px 0 14px; }
  .oapp { display: flex; align-items: center; flex-wrap: wrap; gap: 14px; padding: 14px 16px; }
  .oapp img { flex: none; border-radius: 12px; filter: drop-shadow(0 6px 14px rgb(0 0 0 / 0.25)); }
  .oinfo { flex: 1; min-width: 180px; display: flex; flex-direction: column; gap: 3px; }
  .oname { display: flex; align-items: baseline; flex-wrap: wrap; column-gap: 8px; font-size: 16px; font-weight: 800; }
  .oname .small { margin: 0; font-weight: 500; white-space: nowrap; }
  .oinfo .ok { margin: 4px 0 0; }
  .oerr { color: var(--danger, #ef4444); margin-top: 4px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .obar { height: 6px; margin-top: 6px; border-radius: 99px; background: var(--surface-3); overflow: hidden; }
  .obar span { display: block; height: 100%; background: var(--grad); border-radius: 99px; transition: width 200ms linear; }
</style>
