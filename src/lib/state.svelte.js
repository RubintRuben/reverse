// Global app state (Svelte 5 runes) + thin wrappers around the Rust commands.
import { invoke, convertFileSrc } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { makeT, resolveLang } from './i18n.js';

export const app = $state({
  ready: false,
  settings: null,
  status: null,
  items: [],
  page: 'library', // library | settings
  viewer: null, // id of the open item
  toasts: [],
  update: null, // { version, body, progress, installing }
  dialog: null,
  t: makeT('en'),
  lang: 'en',
  systemDark: true,
  wallpapers: null, // { workshop, assets, items, installed:Set } from wallpaper_env
});

let toastId = 0;
export function toast(text, variant = 'info', extra = {}) {
  const id = ++toastId;
  app.toasts.push({ id, text, variant, ...extra });
  setTimeout(() => dismissToast(id), extra.duration ?? 3200);
}
export function dismissToast(id) {
  const i = app.toasts.findIndex((t) => t.id === id);
  if (i >= 0) app.toasts.splice(i, 1);
}

export const fileSrc = (p) => (p ? convertFileSrc(p) : '');

// ---------- settings ----------
let saveTimer;
export function setSetting(patch) {
  Object.assign(app.settings, patch);
  applyLook();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    try {
      const s = await invoke('set_settings', { settings: $state.snapshot(app.settings) });
      Object.assign(app.settings, s);
    } catch (e) {
      toast(String(e), 'error');
    }
  }, 220);
}

/** Saves immediately (the backend must know e.g. a new custom theme before it is shown). */
export async function setSettingNow(patch) {
  clearTimeout(saveTimer);
  Object.assign(app.settings, patch);
  const s = await invoke('set_settings', { settings: $state.snapshot(app.settings) });
  Object.assign(app.settings, s);
  applyLook();
}

export function customTheme(theme = app.settings?.theme) {
  if (!theme?.startsWith('custom:')) return null;
  return app.settings.customThemes?.find((c) => c.id === theme.slice(7)) ?? null;
}

export function themeName() {
  const th = app.settings?.theme ?? 'system';
  if (th === 'system') return app.systemDark ? 'dark' : 'light';
  if (th.startsWith('custom:')) {
    const c = customTheme(th);
    if (!c) return app.systemDark ? 'dark' : 'light';
    return c.base === 'light' ? 'custom-light' : 'custom';
  }
  return th;
}

export async function loadWallpapers(force = false) {
  if (app.wallpapers && !force) return app.wallpapers;
  try {
    const env = await invoke('wallpaper_env');
    app.wallpapers = { ...env, installed: new Set(env.items.map((i) => i.id)) };
  } catch {
    app.wallpapers = { workshop: null, assets: null, items: [], installed: new Set() };
  }
  return app.wallpapers;
}

export function applyLook() {
  const s = app.settings;
  if (!s) return;
  const root = document.documentElement;
  root.dataset.theme = themeName();
  if (s.theme?.startsWith('wp-') || customTheme()) root.dataset.wp = s.theme.startsWith('wp-') ? s.theme.slice(3) : 'custom';
  else delete root.dataset.wp;
  root.dataset.anim = s.animations ? 'on' : 'off';
  const accent = s.accent || customTheme()?.accent || '';
  if (accent) root.style.setProperty('--accent', accent);
  else root.style.removeProperty('--accent');
  root.dataset.fx = s.backgroundFx === false ? 'off' : 'on';
  const lang = resolveLang(s.language);
  if (lang !== app.lang) {
    app.lang = lang;
    app.t = makeT(lang);
    root.lang = lang;
  }
}

// ---------- library ----------
export async function reloadLibrary() {
  app.items = await invoke('library_list');
}

export const api = {
  rename: (id, title) => invoke('library_rename', { id, title }),
  favorite: (id, favorite) => invoke('library_favorite', { id, favorite }),
  remove: (ids) => invoke('library_delete', { ids }),
  reveal: (id) => invoke('library_reveal', { id }),
  copy: (ids) => invoke('library_copy', { ids }),
  openFolder: (kind) => invoke('open_library_folder', { kind }),
  filmstrip: (id) => invoke('get_filmstrip', { id }),
  exportClip: (id, options) => invoke('export_clip', { id, options }),
  saveClip: () => invoke('save_clip_now'),
  screenshot: () => invoke('take_screenshot_now'),
  toggleRecording: () => invoke('toggle_recording'),
  monitors: () => invoke('list_monitors'),
  audioDevices: () => invoke('list_audio_devices'),
  encoders: () => invoke('list_encoders'),
  storage: () => invoke('storage_info'),
  suspendHotkeys: (suspended) => invoke('suspend_hotkeys', { suspended }),
  prepareUpdate: () => invoke('prepare_update'),
  quit: () => invoke('quit_app'),
  appRelease: (repo) => invoke('app_release', { repo }),
  appDownload: (repo) => invoke('app_download', { repo }),
  appOpen: (path) => invoke('app_open', { path }),
  appReveal: (path) => invoke('app_reveal', { path }),
};

export function replaceItem(item, oldId = item.id) {
  const i = app.items.findIndex((x) => x.id === oldId);
  if (i >= 0) app.items[i] = item;
  else app.items.unshift(item);
}

export async function init() {
  const mq = matchMedia('(prefers-color-scheme: dark)');
  app.systemDark = mq.matches;
  mq.addEventListener('change', (e) => {
    app.systemDark = e.matches;
    applyLook();
  });

  app.settings = await invoke('get_settings');
  applyLook();
  app.status = await invoke('get_status');
  await reloadLibrary();

  listen('status', (e) => {
    app.status = e.payload;
  });
  listen('settings-changed', (e) => {
    Object.assign(app.settings, e.payload);
    applyLook();
  });
  listen('library-changed', (e) => {
    const p = e.payload || {};
    if (p.reload || p.removed) return reloadLibrary();
    if (p.added) replaceItem(p.added);
  });
  listen('thumb', (e) => {
    const it = app.items.find((x) => x.id === e.payload.id);
    if (it) it.thumb = e.payload.thumb;
  });
  listen('notify', (e) => {
    const p = e.payload;
    if (p.variant === 'error') toast(p.title, 'error');
    else if (p.variant === 'clip') toast(p.title === 'recSaved' ? app.t('recSaved') : p.title === 'achievementClip' ? app.t('achievementClip') : app.t('clipSaved'), 'success', { thumb: p.thumb });
    else if (p.variant === 'shot') toast(app.t('shotSaved'), 'success', { thumb: p.thumb });
  });
  app.ready = true;
}
