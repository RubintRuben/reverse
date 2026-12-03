// Raindrops on the UI's glass panels (Rain theme), modelled on a real wet
// window: a mist of tiny static droplets, bigger drops that cling and grow,
// and heavy drops that run down in stop-and-go slides, swallowing the small
// ones in their path and leaving a clear wet track with a few beads behind.
//
// Like a real drop (and the Rain wallpaper's own), every drop is a little
// lens: it shows the live wallpaper behind it upside down, sharp and
// minified, while the glass around it stays frosted. On top of that comes a
// pre-rendered sprite: a dark rim where the edge bends the light away, a
// bright crescent at the bottom, a sharp highlight and a soft contact shadow.
// Drawn on one transparent canvas at 30 fps, clipped to the panels.

const PANELS = 'aside, .settings nav, .settings .card, .lib .top, .viewer .panel';
const rand = (a, b) => a + Math.random() * (b - a);
const SPRITE = 64; // sprite resolution (px) for a drop of radius 1
const TAU = Math.PI * 2;
const SRC_SCALE = 1 / 3; // the wallpaper copy the lenses sample from
const FOV = 5;
const TRACK_LIFE = 3.5; // seconds a running drop's wiped track stays visible // a drop shows a patch of the wallpaper this many radii wide

function makeSprite() {
  const c = new OffscreenCanvas(SPRITE * 2, SPRITE * 2);
  const g = c.getContext('2d');
  const cx = SPRITE, cy = SPRITE, r = SPRITE * 0.62;
  // soft contact shadow, a little below
  g.save();
  g.filter = `blur(${SPRITE * 0.05}px)`;
  g.fillStyle = 'rgba(0,0,6,0.28)';
  g.beginPath();
  g.ellipse(cx, cy + r * 0.12, r, r, 0, 0, Math.PI * 2);
  g.fill();
  g.restore();
  // the lens: clear inside, a dark outline where the edge bends light away
  const body = g.createRadialGradient(cx, cy + r * 0.15, r * 0.2, cx, cy, r);
  body.addColorStop(0, 'rgba(0,0,0,0)');
  body.addColorStop(0.78, 'rgba(4,6,16,0.04)');
  body.addColorStop(0.92, 'rgba(4,6,16,0.34)');
  body.addColorStop(1, 'rgba(2,3,10,0.62)');
  g.fillStyle = body;
  g.beginPath();
  g.arc(cx, cy, r, 0, Math.PI * 2);
  g.fill();
  // heavier at the top, where the drop is thickest against the light
  g.save();
  g.beginPath();
  g.arc(cx, cy, r, 0, Math.PI * 2);
  g.clip();
  const top = g.createLinearGradient(0, cy - r, 0, cy + r * 0.2);
  top.addColorStop(0, 'rgba(0,0,8,0.34)');
  top.addColorStop(1, 'rgba(0,0,8,0)');
  g.fillStyle = top;
  g.fillRect(0, 0, SPRITE * 2, SPRITE * 2);
  // light gathered at the bottom edge
  const cres = g.createRadialGradient(cx, cy + r * 0.9, r * 0.05, cx, cy + r * 0.6, r * 0.7);
  cres.addColorStop(0, 'rgba(230,236,255,0.38)');
  cres.addColorStop(1, 'rgba(230,236,255,0)');
  g.fillStyle = cres;
  g.fillRect(0, 0, SPRITE * 2, SPRITE * 2);
  g.restore();
  // a faint glint
  g.save();
  g.filter = `blur(${SPRITE * 0.025}px)`;
  g.fillStyle = 'rgba(255,255,255,0.32)';
  g.beginPath();
  g.ellipse(cx - r * 0.3, cy - r * 0.45, r * 0.16, r * 0.1, -0.6, 0, Math.PI * 2);
  g.fill();
  g.restore();
  return { canvas: c, scale: 1 / (SPRITE * 0.62) };
}

export class GlassRain {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.sprite = makeSprite();
    this.src = document.createElement('canvas');
    this.srcCtx = this.src.getContext('2d', { alpha: false });
    this.hasSrc = false;
    this.lastCap = 0;
    this.drops = [];
    this.running = false;
    this.last = 0;
    this.acc = 0;
    this.resize();
  }

  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.dpr = dpr;
    this.canvas.width = Math.round(innerWidth * dpr);
    this.canvas.height = Math.round(innerHeight * dpr);
    this.src.width = Math.max(1, Math.round(innerWidth * SRC_SCALE));
    this.src.height = Math.max(1, Math.round(innerHeight * SRC_SCALE));
    this.hasSrc = false;
    this.pattern = null;
  }

  /** Called by the scene renderer right after it drew a frame. */
  capture(canvas) {
    const now = performance.now();
    if (!this.running || now - this.lastCap < 30) return;
    this.lastCap = now;
    try {
      // a drop gathers light: what it shows is a little brighter than the scene
      this.srcCtx.filter = 'brightness(1.35) saturate(1.15)';
      this.srcCtx.drawImage(canvas, 0, 0, this.src.width, this.src.height);
      this.hasSrc = true;
    } catch { /* not ready */ }
  }

  start() {
    if (this.running) return;
    this.running = true;
    this.last = performance.now();
    const loop = (t) => {
      if (!this.running) return;
      this.raf = requestAnimationFrame(loop);
      if (t - this.last < 33) return;
      const dt = Math.min(0.1, (t - this.last) / 1000);
      this.last = t;
      this.frame(dt);
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop() {
    this.running = false;
    cancelAnimationFrame(this.raf);
  }

  destroy() {
    this.stop();
    this.drops = [];
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
  }

  newDrop(el, x, y, r) {
    // real drops are never quite round: a little wider or taller each
    const sx = rand(0.85, 1.12), sy = r > 3 ? rand(1.05, 1.25) : rand(0.9, 1.12);
    return { el, x, y, r, sx, sy, vy: 0, age: 0, life: rand(16, 40) + r * 6, rest: rand(0.5, 4), moving: false, burst: 0, drift: 0, track: [] };
  }

  /** Splash from a click: droplets land on the glass around the cursor. */
  splash(px, py) {
    for (const el of document.querySelectorAll(PANELS)) {
      const r = el.getBoundingClientRect();
      if (px < r.left || px > r.right || py < r.top || py > r.bottom) continue;
      const n = 5 + ((Math.random() * 4) | 0);
      for (let i = 0; i < n; i++) {
        const a = -Math.PI / 2 + rand(-1.4, 1.4);
        const dist = rand(8, 34);
        const d = this.newDrop(el, px - r.left + Math.cos(a) * dist, py - r.top + Math.sin(a) * dist * 0.7 + dist * 0.35, rand(1.4, 3.2));
        d.age = -rand(0.12, 0.3); // lands when the flying droplet gets there
        this.drops.push(d);
      }
      break;
    }
  }

  frame(dt) {
    this.time = (this.time || 0) + dt;
    const panels = [...document.querySelectorAll(PANELS)].filter((el) => el.offsetWidth > 60 && el.offsetHeight > 40);
    const rects = new Map(panels.map((el) => [el, el.getBoundingClientRect()]));
    const area = panels.reduce((a, el) => a + rects.get(el).width * rects.get(el).height, 0);

    // Rain keeps landing until the glass is covered: mostly small droplets,
    // some medium ones, now and then a heavy drop that will run.
    const target = Math.min(340, area / 3000);
    this.acc += dt * Math.max(3, (target - this.drops.length) * 0.5);
    while (this.acc > 1 && this.drops.length < target && panels.length) {
      this.acc -= 1;
      let pick = Math.random() * area;
      const el = panels.find((p) => (pick -= rects.get(p).width * rects.get(p).height) <= 0) || panels[0];
      const r = rects.get(el);
      const p = Math.random();
      const size = p < 0.55 ? rand(1.6, 2.8) : p < 0.88 ? rand(2.8, 4.6) : rand(4.8, 7.6);
      this.drops.push(this.newDrop(el, rand(3, r.width - 3), rand(3, r.height - 3), size));
    }

    const ctx = this.ctx;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    const alive = [];
    for (const d of this.drops) {
      if (!d.el.isConnected || !rects.has(d.el) || d.dead) continue;
      const r = rects.get(d.el);
      d.age += dt;
      if (!d.moving && d.age > d.life) continue; // evaporated
      // Heavy drops break loose and run down.
      if (d.r > 4.7 && d.age > d.rest) {
        d.burst -= dt;
        if (d.burst <= 0) {
          d.moving = !d.moving || Math.random() < 0.6;
          d.burst = d.moving ? rand(0.3, 1.4) : rand(0.08, 0.5);
          d.drift = rand(-0.35, 0.35);
        }
        if (d.moving) {
          d.life = Math.max(d.life, d.age + 12);
          const target = 35 + d.r * 26;
          d.vy += (target - d.vy) * Math.min(1, dt * 6);
          const oy = d.y;
          d.y += d.vy * dt;
          d.x += d.drift * d.vy * dt * 0.25;
          d.track.push([d.x, d.y, d.r, this.time]);
          // leave a bead now and then
          if (Math.random() < dt * 1.8 && d.r > 5) {
            alive.push(this.newDrop(d.el, d.x + rand(-0.5, 0.5), oy - d.r, rand(1.2, 2)));
            d.r *= 0.985;
          }
        } else {
          d.vy *= 0.5;
        }
      }
      // the wiped track dries up after a few seconds
      while (d.track.length && this.time - d.track[0][3] > TRACK_LIFE) d.track.shift();
      if (d.y - d.r > r.height + 2) continue;
      alive.push(d);
    }

    // Running drops swallow whatever they touch (and grow from it).
    const movers = alive.filter((d) => d.moving);
    if (movers.length) {
      for (const d of alive) {
        if (d.moving) continue;
        for (const m of movers) {
          if (m.el !== d.el) continue;
          const dx = m.x - d.x, dy = m.y - d.y, rr = m.r + d.r;
          if (dx * dx + dy * dy < rr * rr) {
            d.dead = true;
            m.r = Math.min(10, Math.sqrt(m.r * m.r + d.r * d.r * 0.6));
            break;
          }
        }
      }
    }
    this.drops = alive.filter((d) => !d.dead);

    // Draw, panel by panel (clipped), the wet tracks first.
    const byPanel = new Map();
    for (const d of this.drops) {
      if (!byPanel.has(d.el)) byPanel.set(d.el, []);
      byPanel.get(d.el).push(d);
    }
    const { canvas: spr, scale } = this.sprite;
    for (const [el, list] of byPanel) {
      const r = rects.get(el);
      ctx.save();
      ctx.beginPath();
      ctx.rect(r.left, r.top, r.width, r.height);
      ctx.clip();
      const k = this.src.width / innerWidth;
      // Wiped tracks: the glass is clear where a drop ran, so the wallpaper
      // shows through sharp (not frosted) and fades as the glass dries.
      if (this.hasSrc) {
        if (!this.pattern) {
          this.pattern = ctx.createPattern(this.src, 'no-repeat');
          this.pattern.setTransform(new DOMMatrix([1 / k, 0, 0, 1 / k, 0, 0]));
        }
        ctx.strokeStyle = this.pattern;
        ctx.lineCap = 'round';
        for (const d of list) {
          for (let i = 1; i < d.track.length; i++) {
            const a = d.track[i - 1], b = d.track[i];
            const fresh = 1 - (this.time - b[3]) / TRACK_LIFE;
            ctx.globalAlpha = 0.55 * fresh * fresh;
            ctx.lineWidth = b[2] * 1.3;
            ctx.beginPath();
            ctx.moveTo(r.left + a[0], r.top + a[1]);
            ctx.lineTo(r.left + b[0], r.top + b[1]);
            ctx.stroke();
          }
        }
        ctx.globalAlpha = 1;
      }
      for (const d of list) {
        // fade in when landing; running drops stretch a little
        if (d.age < 0) continue;
        const a = Math.min(1, d.age * 4) * (d.moving ? 1 : Math.max(0, Math.min(1, (d.life - d.age) / 2)));
        const sy = d.sy * (d.moving ? 1 + Math.min(0.35, d.vy / 300) : 1);
        const sx = d.sx;
        const cx = r.left + d.x;
        const cy = r.top + d.y - (sy - 1) * d.r * 0.4;
        const rr = d.r * 0.97; // the sprite's lens has radius d.r; its rim covers the edge
        // the wallpaper seen through the drop: inverted, sharp, a wider view
        if (this.hasSrc && d.r >= 1) {
          const half = rr * FOV;
          ctx.save();
          ctx.globalAlpha = a * 0.92;
          ctx.beginPath();
          ctx.ellipse(cx, cy, rr * sx, rr * sy, 0, 0, TAU);
          ctx.clip();
          ctx.translate(cx, cy);
          ctx.scale(-sx, -sy);
          ctx.drawImage(this.src, (cx - half) * k, (cy - half) * k, half * 2 * k, half * 2 * k, -rr, -rr, rr * 2, rr * 2);
          ctx.restore();
        }
        const w = d.r * 2 * SPRITE * scale;
        ctx.globalAlpha = a;
        ctx.drawImage(spr, cx - (w * sx) / 2, cy - (w * sy) / 2, w * sx, w * sy);
      }
      ctx.globalAlpha = 1;
      ctx.restore();
    }
  }
}
