// Black hole click: a small ring of bent space that runs outward from the
// cursor and bends everything under it, the UI as much as the wallpaper.
//
// It is an SVG displacement filter put on the whole window (.shell) while
// ripples live. The displacement map is a pre-rendered radial "bump" (pixels
// pushed away from the centre on a ring, untouched inside and outside of it).
// Every ripple has its own slot in the filter: its bump is scaled up around
// its click and weighted by its own fading strength, and the slots are summed
// around neutral grey, so a new click starts a new ripple while the earlier
// ones keep running out. The glass panels keep their blur, because the
// wallpaper is inside the filtered element too.

const NS = 'http://www.w3.org/2000/svg';
const LIFE = 600; // ms
const R0 = 6, R1 = 95; // ring radius in CSS px, start → end
const STRENGTH = 11; // max displacement in px
const SLOTS = 5; // ripples at once (the oldest gives way to a new one)

let svg, slots = [], mapUrl, raf = 0, shell = null;
let ripples = []; // { x, y, t0, slot }

function makeMap() {
  const n = 256;
  const c = document.createElement('canvas');
  c.width = c.height = n;
  const g = c.getContext('2d');
  const d = g.createImageData(n, n);
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      const dx = (x + 0.5) / n * 2 - 1, dy = (y + 0.5) / n * 2 - 1;
      const r = Math.hypot(dx, dy);
      // a smooth bump on the ring (peak at r = 0.72), zero at the centre and edge
      const t = Math.max(0, 1 - Math.abs(r - 0.72) / 0.28);
      const a = r > 1 ? 0 : t * t * (3 - 2 * t);
      // feDisplacementMap samples the source at P + scale * (map - 0.5): a
      // negative value along the radius pulls the image from closer to the
      // centre, so the picture appears pushed outward.
      const ux = r > 1e-6 ? dx / r : 0, uy = r > 1e-6 ? dy / r : 0;
      const i = (y * n + x) * 4;
      d.data[i] = Math.round(128 - ux * a * 127);
      d.data[i + 1] = Math.round(128 - uy * a * 127);
      d.data[i + 2] = 128;
      d.data[i + 3] = 255;
    }
  }
  g.putImageData(d, 0, 0);
  return c.toDataURL('image/png');
}

function ensure() {
  if (svg) return;
  mapUrl = makeMap();
  svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('width', '0');
  svg.setAttribute('height', '0');
  svg.setAttribute('aria-hidden', 'true');
  svg.style.cssText = 'position:absolute;width:0;height:0;pointer-events:none';
  let f = '<feFlood flood-color="rgb(128,128,128)" result="flat"/>';
  let acc = 'flat';
  for (let i = 0; i < SLOTS; i++) {
    // bump i over grey → weighted towards grey by its strength → added to the sum
    f += `<feImage preserveAspectRatio="none" x="0" y="0" width="0" height="0" result="img${i}"/>`;
    f += `<feComposite in="img${i}" in2="flat" operator="over" result="map${i}"/>`;
    f += `<feComposite in="map${i}" in2="flat" operator="arithmetic" k1="0" k2="0" k3="1" k4="0" result="w${i}"/>`;
    f += `<feComposite in="${acc}" in2="w${i}" operator="arithmetic" k1="0" k2="1" k3="1" k4="-0.50196" result="sum${i}"/>`;
    acc = `sum${i}`;
  }
  f += `<feDisplacementMap in="SourceGraphic" in2="${acc}" scale="${STRENGTH * 2}" xChannelSelector="R" yChannelSelector="G"/>`;
  svg.innerHTML = `<filter id="bh-warp" filterUnits="userSpaceOnUse" primitiveUnits="userSpaceOnUse"
      x="0" y="0" width="100000" height="100000" color-interpolation-filters="sRGB">${f}</filter>`;
  document.body.appendChild(svg);
  const imgs = svg.querySelectorAll('feImage');
  const weights = svg.querySelectorAll('feComposite[result^="w"]');
  for (let i = 0; i < SLOTS; i++) {
    imgs[i].setAttribute('href', mapUrl);
    slots.push({ img: imgs[i], weight: weights[i] });
  }
}

function setSlot(s, x, y, size, w) {
  s.img.setAttribute('x', String(x - size));
  s.img.setAttribute('y', String(y - size));
  s.img.setAttribute('width', String(size * 2));
  s.img.setAttribute('height', String(size * 2));
  s.weight.setAttribute('k2', w.toFixed(4));
  s.weight.setAttribute('k3', (1 - w).toFixed(4));
}

/** Starts a ripple at the given client coordinates (earlier ones keep going). */
export function warpAt(clientX, clientY) {
  const el = document.querySelector('.shell');
  if (!el) return;
  ensure();
  if (shell && shell !== el) shell.style.filter = '';
  shell = el;
  const box = el.getBoundingClientRect();
  const used = new Set(ripples.map((r) => r.slot));
  let slot = [...Array(SLOTS).keys()].find((i) => !used.has(i));
  if (slot == null) {
    // all busy: the oldest ripple makes room
    slot = ripples.shift().slot;
  }
  ripples.push({ x: clientX - box.left, y: clientY - box.top, t0: performance.now(), slot });
  shell.style.filter = 'url(#bh-warp)';
  if (!raf) raf = requestAnimationFrame(step);
}

function step(now) {
  raf = 0;
  ripples = ripples.filter((r) => now - r.t0 < LIFE);
  const live = new Set();
  for (const r of ripples) {
    const p = Math.max(0, (now - r.t0) / LIFE);
    const e = 1 - (1 - p) ** 3; // fast start, slow end
    const rad = R0 + (R1 - R0) * e;
    setSlot(slots[r.slot], r.x, r.y, rad / 0.72, (1 - p) ** 1.4); // the ring sits at 0.72 of the map
    live.add(r.slot);
  }
  for (let i = 0; i < SLOTS; i++) if (!live.has(i)) setSlot(slots[i], 0, 0, 0, 0);
  if (!ripples.length) {
    if (shell) shell.style.filter = '';
    shell = null;
    return;
  }
  raf = requestAnimationFrame(step);
}

export function stopWarp() {
  cancelAnimationFrame(raf);
  raf = 0;
  ripples = [];
  if (shell) shell.style.filter = '';
  shell = null;
}
