// In-app updates: checks GitHub releases, downloads the signed installer and
// runs it silently (passive mode) – Reverse restarts on its own, no wizard.
import { check } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { app, api, toast } from './state.svelte.js';

let pending = null;

export async function checkForUpdate(manual = false) {
  try {
    const u = await check();
    if (u) {
      pending = u;
      app.update = { version: u.version, body: u.body ?? '', progress: null };
      return u;
    }
  } catch (e) {
    if (manual) toast(String(e), 'error');
  }
  return null;
}

export async function installUpdate() {
  if (!pending || app.update?.progress !== null) return;
  app.update.progress = 0;
  let total = 0;
  let got = 0;
  try {
    await api.prepareUpdate(); // stop the encoder so files can be replaced
    await pending.downloadAndInstall((ev) => {
      if (ev.event === 'Started') total = ev.data.contentLength ?? 0;
      else if (ev.event === 'Progress') {
        got += ev.data.chunkLength;
        if (total) app.update.progress = got / total;
      } else if (ev.event === 'Finished') app.update.progress = 1;
    });
    // On Windows the installer takes over and restarts the app; this is a fallback.
    await relaunch();
  } catch (e) {
    app.update.progress = null;
    toast(String(e), 'error');
  }
}

export function dismissUpdate() {
  app.update = null;
}
