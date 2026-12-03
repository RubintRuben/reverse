// Live-wallpaper themes. The three built-ins are Wallpaper Engine workshop
// items read straight from the user's own Wallpaper Engine install; custom
// themes are the user's images, videos or any Wallpaper Engine wallpaper.

export const WP = 'http://wp.localhost/';

export const BUILTIN = [
  { id: 'wp-blackhole', workshop: '2934185571', kind: 'scene', key: 'themeBlackhole', fx: 'blackhole', sw: ['#050308', '#ffb36b'] },
  { id: 'wp-minecraft', workshop: '2078716698', kind: 'scene', key: 'themeMinecraft', fx: 'minecraft', sw: ['#2f4a1c', '#80ff20'] },
  { id: 'wp-rain', workshop: '1218076433', kind: 'web', file: 'index.html', key: 'themeRain', fx: 'rain', sw: ['#0c0c1c', '#a9b6ff'] },
];

export const isWallpaperTheme = (theme) => !!theme && (theme.startsWith('wp-') || theme.startsWith('custom:'));

export const workshopUrl = (id) => `steam://url/CommunityFilePage/${id}`;

const VIDEO = /\.(mp4|webm|m4v|mov|mkv)$/i;

/**
 * What to draw behind the UI for a theme, or null for the plain themes.
 * `installed` is the set of workshop ids found on this PC.
 */
export function backgroundFor(theme, customThemes = [], installed = null) {
  const b = BUILTIN.find((x) => x.id === theme);
  if (b) {
    if (installed && !installed.has(b.workshop)) return { kind: 'missing', workshop: b.workshop, fx: b.fx };
    const base = `${WP}ws/${b.workshop}/`;
    return b.kind === 'web' ? { kind: 'web', url: base + b.file, fx: b.fx } : { kind: 'scene', base, fx: b.fx };
  }
  if (!theme?.startsWith('custom:')) return null;
  const c = customThemes.find((x) => x.id === theme.slice(7));
  if (!c) return null;
  const base = `${WP}t/${encodeURIComponent(c.id)}/`;
  switch (c.kind) {
    case 'image':
      return { kind: 'image', url: base + 'file', fx: null };
    case 'video':
      // A plain video file, or the video of a Wallpaper Engine "video" project.
      return { kind: 'video', url: c.file ? base + encodePath(c.file) : base + 'file', sound: true, fx: null };
    case 'web':
      return { kind: 'web', url: base + encodePath(c.file || 'index.html'), fx: null };
    case 'scene':
      return { kind: 'scene', base, fx: null };
    default:
      return null;
  }
}

/** The UI palette to use: built-ins have their own, custom themes pick dark/light. */
export function paletteFor(theme, customThemes = []) {
  if (theme?.startsWith('custom:')) {
    const c = customThemes.find((x) => x.id === theme.slice(7));
    return { name: c?.base === 'light' ? 'custom-light' : 'custom', accent: c?.accent || '' };
  }
  return { name: theme, accent: '' };
}

export function kindOfFile(path) {
  return VIDEO.test(path) ? 'video' : 'image';
}

export function previewUrl(c) {
  if (!c?.preview) return c?.kind === 'image' ? `${WP}t/${encodeURIComponent(c.id)}/file` : '';
  return `${WP}t/${encodeURIComponent(c.id)}/${encodePath(c.preview)}`;
}

export function encodePath(p) {
  return String(p).split(/[\\/]/).map(encodeURIComponent).join('/');
}

// ------------------------------------------------------------ colour helpers

export function rgbToHsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0, s = 0;
  const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h /= 6;
  }
  return [h, s, l];
}

export function hslToRgb(h, s, l) {
  const f = (n) => {
    const k = (n + h * 12) % 12, a = s * Math.min(l, 1 - l);
    return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}

/**
 * Reads the average light and the most vivid colour of a frame.
 * Returns { light 0..1, vivid [r,g,b] | null, avg [r,g,b] }.
 */
export function analyse(ctx, source, size = 16) {
  ctx.drawImage(source, 0, 0, size, size);
  const d = ctx.getImageData(0, 0, size, size).data;
  let best = null, bestScore = -1, r = 0, g = 0, b = 0;
  for (let i = 0; i < d.length; i += 4) {
    r += d[i]; g += d[i + 1]; b += d[i + 2];
    const max = Math.max(d[i], d[i + 1], d[i + 2]), min = Math.min(d[i], d[i + 1], d[i + 2]);
    const score = (max - min) * (max / 255);
    if (score > bestScore) { bestScore = score; best = [d[i], d[i + 1], d[i + 2]]; }
  }
  const n = d.length / 4;
  const avg = [r / n, g / n, b / n];
  const light = Math.min(1, ((0.2126 * avg[0] + 0.7152 * avg[1] + 0.0722 * avg[2]) / 255) * 2.2);
  return { light, vivid: bestScore > 40 ? best : null, avg };
}
