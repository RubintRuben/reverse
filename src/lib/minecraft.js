// The Minecraft theme's look comes from the user's own Minecraft install,
// served by the app at http://wp.localhost/mc/… — nothing is bundled.
//
// Minecraft's font is a set of bitmap glyph sheets. To use it everywhere in
// the UI (selectable, scalable text) we turn those bitmaps into a real
// TrueType font in memory: every lit pixel becomes a square in the outline,
// so at multiples of 8px it renders pixel-perfect, exactly like in game.

const MC = 'http://wp.localhost/mc/';
const ASSETS = 'assets/minecraft/';
let loaded = null;
let clickBuf = null;
let audio = null;

const sprite = (p) => `${MC}${ASSETS}textures/gui/sprites/${p}.png`;

export function minecraftCssVars() {
  return {
    '--mc-button': `url("${sprite('widget/button')}")`,
    '--mc-button-hover': `url("${sprite('widget/button_highlighted')}")`,
    '--mc-button-disabled': `url("${sprite('widget/button_disabled')}")`,
    '--mc-slider': `url("${sprite('widget/slider')}")`,
    '--mc-slider-hover': `url("${sprite('widget/slider_highlighted')}")`,
    '--mc-handle': `url("${sprite('widget/slider_handle')}")`,
    '--mc-handle-hover': `url("${sprite('widget/slider_handle_highlighted')}")`,
    '--mc-field': `url("${sprite('widget/text_field')}")`,
    '--mc-field-hover': `url("${sprite('widget/text_field_highlighted')}")`,
    '--mc-checkbox': `url("${sprite('widget/checkbox')}")`,
    '--mc-checkbox-on': `url("${sprite('widget/checkbox_selected')}")`,
    '--mc-tooltip-bg': `url("${sprite('tooltip/background')}")`,
    '--mc-tooltip-frame': `url("${sprite('tooltip/frame')}")`,
    '--mc-toast': `url("${sprite('toast/advancement')}")`,
    '--mc-slot': `url("${sprite('container/slot')}")`,
    '--mc-tab': `url("${sprite('widget/tab')}")`,
    '--mc-tab-on': `url("${sprite('widget/tab_selected')}")`,
    '--mc-scroller': `url("${sprite('widget/scroller')}")`,
    '--mc-scroller-bg': `url("${sprite('widget/scroller_background')}")`,
    '--mc-menu-bg': `url("${MC}${ASSETS}textures/gui/menu_background.png")`,
    '--mc-list-bg': `url("${MC}${ASSETS}textures/gui/menu_list_background.png")`,
    '--mc-header-sep': `url("${MC}${ASSETS}textures/gui/header_separator.png")`,
    '--mc-footer-sep': `url("${MC}${ASSETS}textures/gui/footer_separator.png")`,
    '--mc-dirt': `url("${MC}${ASSETS}textures/block/dirt.png")`,
    '--mc-heart': `url("${sprite('hud/heart/full')}")`,
  };
}

/** Loads the Minecraft font + click sound. Resolves to false when Minecraft is not installed. */
export function loadMinecraft() {
  if (loaded) return loaded;
  loaded = (async () => {
    try {
      const font = await buildFont();
      const face = new FontFace('Minecraft Local', font);
      await face.load();
      document.fonts.add(face);
    } catch (e) {
      console.warn('[minecraft] font', e);
      return false;
    }
    try {
      const r = await fetch(`${MC}sound/minecraft/sounds/random/click.ogg`);
      if (r.ok) {
        audio = new AudioContext();
        clickBuf = await audio.decodeAudioData(await r.arrayBuffer());
      }
    } catch { /* sound is optional */ }
    return true;
  })();
  return loaded;
}

/** The real "ui.button.click". */
export function mcClick(volume = 0.25) {
  if (!audio || !clickBuf) return;
  if (audio.state === 'suspended') audio.resume();
  const src = audio.createBufferSource();
  src.buffer = clickBuf;
  src.playbackRate.value = 1;
  const g = audio.createGain();
  g.gain.value = volume;
  src.connect(g).connect(audio.destination);
  src.start();
}

// ------------------------------------------------------------ font builder

async function json(path) {
  const r = await fetch(MC + path);
  if (!r.ok) throw new Error(path);
  return r.json();
}

async function bitmap(file) {
  // "minecraft:font/ascii.png" → assets/minecraft/textures/font/ascii.png
  const name = file.replace(/^minecraft:/, '');
  const r = await fetch(`${MC}${ASSETS}textures/${name}`);
  if (!r.ok) throw new Error(name);
  const bmp = await createImageBitmap(await r.blob());
  const c = new OffscreenCanvas(bmp.width, bmp.height);
  const ctx = c.getContext('2d');
  ctx.drawImage(bmp, 0, 0);
  return { w: bmp.width, h: bmp.height, data: ctx.getImageData(0, 0, bmp.width, bmp.height).data };
}

async function providers() {
  const out = [];
  const visit = async (path, depth) => {
    if (depth > 3) return;
    const j = await json(path).catch(() => null);
    for (const p of j?.providers || []) {
      if (p.type === 'reference') {
        const id = p.id.replace(/^minecraft:/, '');
        await visit(`${ASSETS}font/${id}.json`, depth + 1);
      } else if (p.type === 'bitmap' || p.type === 'space') {
        out.push(p);
      }
    }
  };
  await visit(`${ASSETS}font/default.json`, 0);
  if (!out.length) await visit(`${ASSETS}font/include/default.json`, 0);
  return out;
}

const U = 128; // font units per Minecraft pixel (8px = 1em)

async function buildFont() {
  const glyphs = new Map(); // codepoint -> { rects: [[x0,y0,x1,y1]], adv }
  for (const p of await providers()) {
    if (p.type === 'space') {
      for (const [ch, adv] of Object.entries(p.advances || {})) {
        const cp = ch.codePointAt(0);
        if (!glyphs.has(cp)) glyphs.set(cp, { rects: [], adv: adv * U });
      }
      continue;
    }
    if (!/font\/(ascii|accented|nonlatin_european)\.png$/.test(p.file)) continue;
    const img = await bitmap(p.file).catch(() => null);
    if (!img) continue;
    const rows = p.chars.length;
    const cols = [...p.chars[0]].length;
    const cw = img.w / cols, ch = img.h / rows;
    const height = p.height ?? 8;
    const ascent = p.ascent ?? 7;
    const s = height / ch; // MC pixels per bitmap pixel
    p.chars.forEach((row, ry) => {
      [...row].forEach((c, rx) => {
        const cp = c.codePointAt(0);
        if (cp === 0 || glyphs.has(cp)) return;
        const rects = [];
        let maxX = -1;
        for (let y = 0; y < ch; y++) {
          let x = 0;
          while (x < cw) {
            const lit = (xx) => img.data[((ry * ch + y) * img.w + rx * cw + xx) * 4 + 3] > 127;
            if (!lit(x)) {
              x++;
              continue;
            }
            const x0 = x;
            while (x < cw && lit(x)) x++;
            maxX = Math.max(maxX, x - 1);
            // rect in font units, y up from the baseline
            rects.push([x0 * s * U, (ascent - (y + 1) * s) * U, x * s * U, (ascent - y * s) * U]);
          }
        }
        if (maxX < 0) return; // empty cell
        glyphs.set(cp, { rects: mergeRects(rects), adv: Math.round(((maxX + 1) * s + 1) * U) });
      });
    });
  }
  if (!glyphs.has(32)) glyphs.set(32, { rects: [], adv: 4 * U });
  return writeTTF(glyphs);
}

/** Merges vertically adjacent runs with the same span (fewer contours). */
function mergeRects(rects) {
  const out = [];
  for (const r of rects) {
    const m = out.find((o) => o[0] === r[0] && o[2] === r[2] && Math.abs(o[1] - r[3]) < 1e-6);
    if (m) m[1] = r[1];
    else out.push([...r]);
  }
  return out.map((r) => r.map(Math.round));
}

// Minimal TrueType writer: glyf/loca outlines, cmap format 4, metrics, names.
function writeTTF(glyphMap) {
  const cps = [...glyphMap.keys()].filter((c) => c < 0xffff).sort((a, b) => a - b);
  const glyphs = [{ rects: [], adv: 4 * U }, ...cps.map((c) => glyphMap.get(c))];
  const n = glyphs.length;
  const em = 8 * U;
  const ascender = 9 * U, descender = -2 * U;

  // glyf + loca
  const glyfParts = [];
  const loca = [0];
  let off = 0, maxPts = 0, maxCont = 0;
  let gxMin = 0, gyMin = 0, gxMax = 0, gyMax = 0;
  for (const g of glyphs) {
    if (!g.rects.length) {
      loca.push(off);
      continue;
    }
    const xs = g.rects.flatMap((r) => [r[0], r[2]]), ys = g.rects.flatMap((r) => [r[1], r[3]]);
    const [x0, y0, x1, y1] = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
    gxMin = Math.min(gxMin, x0); gyMin = Math.min(gyMin, y0); gxMax = Math.max(gxMax, x1); gyMax = Math.max(gyMax, y1);
    const pts = [];
    for (const r of g.rects) pts.push([r[0], r[1]], [r[0], r[3]], [r[2], r[3]], [r[2], r[1]]); // clockwise
    const nc = g.rects.length;
    maxPts = Math.max(maxPts, pts.length);
    maxCont = Math.max(maxCont, nc);
    const size = 10 + nc * 2 + 2 + pts.length * 5;
    const b = new DataView(new ArrayBuffer((size + 3) & ~3));
    let p = 0;
    b.setInt16(p, nc); p += 2;
    b.setInt16(p, x0); p += 2; b.setInt16(p, y0); p += 2; b.setInt16(p, x1); p += 2; b.setInt16(p, y1); p += 2;
    for (let i = 0; i < nc; i++) { b.setUint16(p, i * 4 + 3); p += 2; }
    b.setUint16(p, 0); p += 2; // no instructions
    for (let i = 0; i < pts.length; i++) b.setUint8(p++, 1); // on-curve, 16-bit deltas
    let lx = 0, ly = 0;
    for (const [x] of pts) { b.setInt16(p, x - lx); p += 2; lx = x; }
    for (const [, y] of pts) { b.setInt16(p, y - ly); p += 2; ly = y; }
    glyfParts.push(new Uint8Array(b.buffer));
    off += b.byteLength;
    loca.push(off);
  }
  const glyf = concat(glyfParts);
  const locaB = new DataView(new ArrayBuffer(loca.length * 4));
  loca.forEach((v, i) => locaB.setUint32(i * 4, v));

  // hmtx
  const hmtx = new DataView(new ArrayBuffer(n * 4));
  let advMax = 0, avg = 0;
  glyphs.forEach((g, i) => {
    hmtx.setUint16(i * 4, g.adv);
    hmtx.setInt16(i * 4 + 2, g.rects.length ? Math.min(...g.rects.map((r) => r[0])) : 0);
    advMax = Math.max(advMax, g.adv);
    avg += g.adv;
  });
  avg = Math.round(avg / n);

  // cmap format 4: one segment per code point
  const segs = cps.map((c, i) => [c, c, i + 1]);
  segs.push([0xffff, 0xffff, 0]);
  const segX2 = segs.length * 2;
  const sub = new DataView(new ArrayBuffer(16 + segs.length * 8));
  let p = 0;
  const es = Math.floor(Math.log2(segs.length));
  sub.setUint16(p, 4); p += 2; sub.setUint16(p, sub.byteLength); p += 2; sub.setUint16(p, 0); p += 2;
  sub.setUint16(p, segX2); p += 2; sub.setUint16(p, 2 * 2 ** es); p += 2; sub.setUint16(p, es); p += 2; sub.setUint16(p, segX2 - 2 * 2 ** es); p += 2;
  for (const s of segs) { sub.setUint16(p, s[1]); p += 2; }
  sub.setUint16(p, 0); p += 2;
  for (const s of segs) { sub.setUint16(p, s[0]); p += 2; }
  for (const s of segs) { sub.setUint16(p, s[0] === 0xffff ? 1 : (s[2] - s[0]) & 0xffff); p += 2; }
  for (let i = 0; i < segs.length; i++) { sub.setUint16(p, 0); p += 2; }
  const cmapHead = new DataView(new ArrayBuffer(12));
  cmapHead.setUint16(0, 0); cmapHead.setUint16(2, 1); cmapHead.setUint16(4, 3); cmapHead.setUint16(6, 1); cmapHead.setUint32(8, 12);
  const cmap = concat([new Uint8Array(cmapHead.buffer), new Uint8Array(sub.buffer)]);

  // head
  const head = new DataView(new ArrayBuffer(54));
  head.setUint32(0, 0x00010000); head.setUint32(4, 0x00010000); head.setUint32(8, 0); head.setUint32(12, 0x5f0f3cf5);
  head.setUint16(16, 0x000b); head.setUint16(18, em);
  head.setInt16(36, gxMin); head.setInt16(38, gyMin); head.setInt16(40, gxMax); head.setInt16(42, gyMax);
  head.setUint16(44, 0); head.setUint16(46, 8); head.setInt16(48, 2); head.setInt16(50, 1); head.setInt16(52, 0);

  const hhea = new DataView(new ArrayBuffer(36));
  hhea.setUint32(0, 0x00010000); hhea.setInt16(4, ascender); hhea.setInt16(6, descender); hhea.setInt16(8, 0);
  hhea.setUint16(10, advMax); hhea.setInt16(12, 0); hhea.setInt16(14, 0); hhea.setInt16(16, gxMax);
  hhea.setInt16(18, 1); hhea.setInt16(20, 0); hhea.setInt16(22, 0); hhea.setInt16(34, n);
  // 24..32 reserved = 0, metricDataFormat at 32 = 0
  hhea.setUint16(34, n);

  const maxp = new DataView(new ArrayBuffer(32));
  maxp.setUint32(0, 0x00010000); maxp.setUint16(4, n); maxp.setUint16(6, maxPts); maxp.setUint16(8, maxCont);
  maxp.setUint16(14, 2);

  const os2 = new DataView(new ArrayBuffer(96));
  os2.setUint16(0, 4); os2.setInt16(2, avg); os2.setUint16(4, 400); os2.setUint16(6, 5); os2.setUint16(8, 0);
  os2.setInt16(10, 650); os2.setInt16(12, 600); os2.setInt16(14, 0); os2.setInt16(16, 75);
  os2.setInt16(18, 650); os2.setInt16(20, 600); os2.setInt16(22, 0); os2.setInt16(24, 350);
  os2.setInt16(26, U); os2.setInt16(28, 3 * U);
  os2.setUint32(42, 0x00000003); // Basic Latin + Latin-1
  os2.setUint8(58, 78); os2.setUint8(59, 79); os2.setUint8(60, 78); os2.setUint8(61, 69); // "NONE"
  os2.setUint16(62, 0x40); os2.setUint16(64, cps[0] || 32); os2.setUint16(66, cps[cps.length - 1] || 0xff);
  os2.setInt16(68, ascender); os2.setInt16(70, descender); os2.setInt16(72, 0);
  os2.setUint16(74, ascender); os2.setUint16(76, -descender);
  os2.setUint32(78, 1); os2.setUint32(82, 0);
  os2.setInt16(86, 5 * U); os2.setInt16(88, 7 * U); os2.setUint16(90, 0); os2.setUint16(92, 32); os2.setUint16(94, 1);

  const post = new DataView(new ArrayBuffer(32));
  post.setUint32(0, 0x00030000); post.setInt16(8, -U); post.setInt16(10, U);

  const name = nameTable([[1, 'Minecraft Local'], [2, 'Regular'], [4, 'Minecraft Local'], [6, 'MinecraftLocal-Regular']]);

  return sfnt({
    'OS/2': new Uint8Array(os2.buffer), cmap, glyf, head: new Uint8Array(head.buffer), hhea: new Uint8Array(hhea.buffer),
    hmtx: new Uint8Array(hmtx.buffer), loca: new Uint8Array(locaB.buffer), maxp: new Uint8Array(maxp.buffer), name, post: new Uint8Array(post.buffer),
  });
}

function nameTable(records) {
  const strs = records.map(([, s]) => {
    const b = new Uint8Array(s.length * 2);
    for (let i = 0; i < s.length; i++) { b[i * 2] = s.charCodeAt(i) >> 8; b[i * 2 + 1] = s.charCodeAt(i) & 255; }
    return b;
  });
  const hdr = new DataView(new ArrayBuffer(6 + records.length * 12));
  hdr.setUint16(0, 0); hdr.setUint16(2, records.length); hdr.setUint16(4, 6 + records.length * 12);
  let off = 0;
  records.forEach(([id], i) => {
    const o = 6 + i * 12;
    hdr.setUint16(o, 3); hdr.setUint16(o + 2, 1); hdr.setUint16(o + 4, 0x409); hdr.setUint16(o + 6, id);
    hdr.setUint16(o + 8, strs[i].length); hdr.setUint16(o + 10, off);
    off += strs[i].length;
  });
  return concat([new Uint8Array(hdr.buffer), ...strs]);
}

function concat(parts) {
  const len = parts.reduce((a, b) => a + b.length, 0);
  const out = new Uint8Array(len);
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

function checksum(bytes) {
  const padded = new Uint8Array((bytes.length + 3) & ~3);
  padded.set(bytes);
  const dv = new DataView(padded.buffer);
  let sum = 0;
  for (let i = 0; i < padded.length; i += 4) sum = (sum + dv.getUint32(i)) >>> 0;
  return sum;
}

function sfnt(tables) {
  const tags = Object.keys(tables).sort();
  const num = tags.length;
  const es = Math.floor(Math.log2(num));
  const dir = new DataView(new ArrayBuffer(12 + num * 16));
  dir.setUint32(0, 0x00010000); dir.setUint16(4, num); dir.setUint16(6, 16 * 2 ** es); dir.setUint16(8, es); dir.setUint16(10, num * 16 - 16 * 2 ** es);
  let offset = 12 + num * 16;
  const body = [];
  let headOffset = 0;
  tags.forEach((tag, i) => {
    const data = tables[tag];
    const o = 12 + i * 16;
    for (let k = 0; k < 4; k++) dir.setUint8(o + k, tag.charCodeAt(k));
    dir.setUint32(o + 4, checksum(data));
    dir.setUint32(o + 8, offset);
    dir.setUint32(o + 12, data.length);
    if (tag === 'head') headOffset = offset;
    const padded = new Uint8Array((data.length + 3) & ~3);
    padded.set(data);
    body.push(padded);
    offset += padded.length;
  });
  const font = concat([new Uint8Array(dir.buffer), ...body]);
  const adj = (0xb1b0afba - checksum(font)) >>> 0;
  new DataView(font.buffer).setUint32(headOffset + 8, adj);
  return font.buffer;
}
