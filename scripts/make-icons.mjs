// Renders the Reverse logo and the installer artwork from SVG.
// Usage: npm run icons   (then `tauri icon` creates every icon size)
import { Resvg } from '@resvg/resvg-js';
import { writeFileSync, mkdirSync } from 'node:fs';

const out = new URL('../src-tauri/icons/', import.meta.url);
const installer = new URL('../src-tauri/installer/', import.meta.url);
mkdirSync(out, { recursive: true });
mkdirSync(installer, { recursive: true });

// Rounded "replay" mark: a counter-clockwise arrow around a play triangle.
const mark = (fill = '#fff') => `
  <path d="M765.7 604.3 A270 270 0 1 0 512 782" fill="none" stroke="${fill}" stroke-width="92" stroke-linecap="round"/>
  <path d="M600 782 L470 696 L470 868 Z" fill="${fill}" stroke="${fill}" stroke-width="34" stroke-linejoin="round"/>
  <path d="M452 404 L452 620 L632 512 Z" fill="${fill}" stroke="${fill}" stroke-width="44" stroke-linejoin="round"/>`;

const defs = `
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#7B61FF"/>
      <stop offset="0.55" stop-color="#C548F0"/>
      <stop offset="1" stop-color="#FF4F8B"/>
    </linearGradient>
    <radialGradient id="shine" cx="0.25" cy="0.15" r="0.9">
      <stop offset="0" stop-color="#fff" stop-opacity="0.35"/>
      <stop offset="0.6" stop-color="#fff" stop-opacity="0"/>
    </radialGradient>
    <filter id="sh" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="#2a0a4a" flood-opacity="0.35"/>
    </filter>
  </defs>`;

const icon = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  ${defs}
  <rect x="40" y="40" width="944" height="944" rx="220" fill="url(#bg)"/>
  <rect x="40" y="40" width="944" height="944" rx="220" fill="url(#shine)"/>
  <g filter="url(#sh)" transform="translate(0 -30)">${mark()}</g>
</svg>`;

const png = (svg, w) => new Resvg(svg, { fitTo: { mode: 'width', value: w }, font: { loadSystemFonts: true, defaultFontFamily: 'Segoe UI' } }).render();

writeFileSync(new URL('icon-source.png', out), png(icon, 1024).asPng());
writeFileSync(new URL('../../public/logo.svg', out), icon);

// 24-bit BMP writer for NSIS artwork.
function bmp(rendered) {
  const { width: w, height: h } = rendered;
  const rgba = rendered.pixels;
  const row = Math.ceil((w * 3) / 4) * 4;
  const size = 54 + row * h;
  const b = Buffer.alloc(size);
  b.write('BM', 0);
  b.writeUInt32LE(size, 2);
  b.writeUInt32LE(54, 10);
  b.writeUInt32LE(40, 14);
  b.writeInt32LE(w, 18);
  b.writeInt32LE(h, 22);
  b.writeUInt16LE(1, 26);
  b.writeUInt16LE(24, 28);
  b.writeUInt32LE(row * h, 34);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const s = ((h - 1 - y) * w + x) * 4;
      const a = rgba[s + 3] / 255;
      const d = 54 + y * row + x * 3;
      // composite on white
      b[d] = Math.round(rgba[s + 2] * a + 255 * (1 - a));
      b[d + 1] = Math.round(rgba[s + 1] * a + 255 * (1 - a));
      b[d + 2] = Math.round(rgba[s] * a + 255 * (1 - a));
    }
  }
  return b;
}

const sidebar = `<svg xmlns="http://www.w3.org/2000/svg" width="164" height="314" viewBox="0 0 164 314">
  <defs>
    <linearGradient id="g" x1="0" y1="0" x2="0.6" y2="1">
      <stop offset="0" stop-color="#7B61FF"/><stop offset="0.6" stop-color="#C548F0"/><stop offset="1" stop-color="#FF4F8B"/>
    </linearGradient>
  </defs>
  <rect width="164" height="314" fill="url(#g)"/>
  <circle cx="140" cy="40" r="90" fill="#fff" opacity="0.08"/>
  <circle cx="10" cy="290" r="70" fill="#fff" opacity="0.07"/>
  <g transform="translate(42 70) scale(0.078)">${mark()}</g>
  <text x="82" y="190" text-anchor="middle" font-family="Segoe UI" font-weight="700" font-size="26" fill="#fff">Reverse</text>
  <text x="82" y="212" text-anchor="middle" font-family="Segoe UI" font-size="11" fill="#fff" opacity="0.85">Clip your best moments</text>
</svg>`;
writeFileSync(new URL('sidebar.bmp', installer), bmp(png(sidebar, 164)));

const header = `<svg xmlns="http://www.w3.org/2000/svg" width="150" height="57" viewBox="0 0 150 57">
  ${defs}
  <rect width="150" height="57" fill="#fff"/>
  <g transform="translate(92 6) scale(0.044)">
    <rect x="40" y="40" width="944" height="944" rx="220" fill="url(#bg)"/>
    ${mark()}
  </g>
</svg>`;
writeFileSync(new URL('header.bmp', installer), bmp(png(header, 150)));
console.log('icons rendered');
