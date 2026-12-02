// Item actions shared by the library grid, context menu and viewer.
import { app, api, toast, replaceItem } from './state.svelte.js';

export async function toggleFavorite(item) {
  const it = await api.favorite(item.id, !item.favorite);
  if (it) replaceItem(it);
}

export async function copyItems(ids) {
  try {
    await api.copy(ids);
    toast(app.t('copied'), 'success');
  } catch (e) {
    toast(String(e), 'error');
  }
}

export function askRename(item) {
  app.dialog = { type: 'rename', item, value: item.title };
}

export function askDelete(ids, after) {
  app.dialog = { type: 'delete', ids, after };
}

export async function doRename(item, title) {
  try {
    const it = await api.rename(item.id, title);
    replaceItem(it, item.id);
    if (app.viewer === item.id) app.viewer = it.id;
  } catch (e) {
    toast(String(e), 'error');
  }
}

export async function doDelete(ids) {
  try {
    await api.remove(ids);
    app.items = app.items.filter((x) => !ids.includes(x.id));
    if (ids.includes(app.viewer)) app.viewer = null;
    toast(app.t('deleted'), 'info');
  } catch (e) {
    toast(String(e), 'error');
  }
}

export function menuFor(item) {
  const t = app.t;
  return [
    { icon: item.kind === 'clip' ? 'play' : 'image', label: t('open'), run: () => (app.viewer = item.id) },
    { icon: 'star', label: item.favorite ? t('unfavorite') : t('favorite'), run: () => toggleFavorite(item) },
    { icon: 'edit', label: t('rename'), run: () => askRename(item) },
    { icon: 'copy', label: t('copy'), run: () => copyItems([item.id]) },
    { icon: 'folder', label: t('showInFolder'), run: () => api.reveal(item.id) },
    '-',
    { icon: 'trash', label: t('delete'), danger: true, run: () => askDelete([item.id]) },
  ];
}
