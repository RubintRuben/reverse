// Pixel-art versions of the vector icons (Minecraft theme): the icon is drawn
// onto a small grid, every cell that is mostly covered becomes one square
// "pixel", and the squares are returned as an SVG path (horizontal runs), so
// the icon stays an <svg> filled with currentColor like the normal ones.

const cache = new Map();
const SS = 4; // supersampling per grid cell
let canvas, ctx;

/**
 * @param d the icon's path (24×24 viewBox)
 * @param grid pixels per side
 */
export function pixelPath(d, grid, stroke = 2, fill = false) {
  const key = `${grid}|${stroke}|${fill ? 1 : 0}|${d}`;
  let out = cache.get(key);
  if (out != null) return out;
  const n = grid * SS;
  canvas ??= document.createElement('canvas');
  if (canvas.width !== n) canvas.width = canvas.height = n;
  ctx ??= canvas.getContext('2d', { willReadFrequently: true });
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, n, n);
  ctx.scale(n / 24, n / 24);
  ctx.lineWidth = stroke;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.fillStyle = ctx.strokeStyle = '#000';
  const p = new Path2D(d);
  if (fill) ctx.fill(p);
  ctx.stroke(p);
  const a = ctx.getImageData(0, 0, n, n).data;
  const on = (x, y) => {
    let s = 0;
    for (let j = 0; j < SS; j++) {
      const row = ((y * SS + j) * n + x * SS) * 4 + 3;
      for (let i = 0; i < SS; i++) s += a[row + i * 4];
    }
    return s / (SS * SS * 255) >= 0.4;
  };
  out = '';
  for (let y = 0; y < grid; y++) {
    for (let x = 0; x < grid; ) {
      if (!on(x, y)) {
        x++;
        continue;
      }
      let e = x + 1;
      while (e < grid && on(e, y)) e++;
      out += `M${x} ${y}h${e - x}v1h${x - e}z`;
      x = e;
    }
  }
  cache.set(key, out);
  return out;
}

/** Grid size for an icon of `size` CSS px: chunky 2 px "pixels" when big. */
export function pixelGrid(size) {
  if (size >= 28) return Math.round(size / 2);
  if (size >= 14) return Math.round(size / 1.5);
  return Math.max(6, Math.round(size));
}
