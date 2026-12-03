// Click effects drawn on a transparent canvas above the UI. The canvas only
// animates while an effect is alive, so it costs nothing when idle.

const TAU = Math.PI * 2;
const rand = (a, b) => a + Math.random() * (b - a);

export class ClickFx {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.items = [];
    this.raf = 0;
    this.last = 0;
    this.accent = [139, 108, 255];
  }

  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.dpr = dpr;
    this.canvas.width = Math.round(innerWidth * dpr);
    this.canvas.height = Math.round(innerHeight * dpr);
  }

  spawn(kind, x, y) {
    if (!this.dpr) this.resize();
    const add = (o) => this.items.push({ t: 0, ...o });
    if (kind === 'blackhole') {
      // A small gravitational lens: a faint Einstein ring that swells outward
      // (the wallpaper behind is warped by the scene renderer at the same time).
      add({ type: 'lens', x, y, r0: 4, r1: 64, life: 0.75 });
    } else if (kind === 'rain') {
      // A drop hitting the glass: a few droplets splash out from the cursor.
      const n = 6 + ((Math.random() * 4) | 0);
      for (let i = 0; i < n; i++) {
        const a = -Math.PI / 2 + rand(-1.25, 1.25);
        const v = rand(90, 210);
        add({ type: 'droplet', x, y, vx: Math.cos(a) * v, vy: Math.sin(a) * v, g: 640, life: rand(0.18, 0.32), size: rand(1.1, 2.2) });
      }
    } else if (kind === 'minecraft') {
      // Block-breaking particles: little square bits with gravity.
      const cols = [[113, 148, 61], [86, 118, 53], [138, 102, 67], [104, 77, 52], [121, 85, 58]];
      for (let i = 0; i < 12; i++) {
        const a = rand(-Math.PI, 0);
        const v = rand(60, 170);
        add({
          type: 'block', x: x + rand(-4, 4), y: y + rand(-4, 4), vx: Math.cos(a) * v, vy: Math.sin(a) * v - 40, g: 620,
          life: rand(0.45, 0.8), color: cols[(Math.random() * cols.length) | 0], size: (rand(3, 6) | 0),
        });
      }
    } else {
      add({ type: 'ripple', x, y, r0: 4, r1: 38, life: 0.5, color: this.accent, width: 2 });
    }
    if (!this.raf) {
      this.last = performance.now();
      this.raf = requestAnimationFrame((t) => this.frame(t));
    }
  }

  frame(now) {
    const dt = Math.min(0.05, (now - this.last) / 1000);
    this.last = now;
    const { ctx, dpr } = this;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.items = this.items.filter((o) => {
      if (o.delay > 0) {
        o.delay -= dt;
        return true;
      }
      o.t += dt;
      const p = o.t / o.life;
      if (p >= 1) return false;
      this.draw(o, p, dt);
      return true;
    });
    if (this.items.length) {
      this.raf = requestAnimationFrame((t) => this.frame(t));
    } else {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
      this.raf = 0;
    }
  }

  draw(o, p, dt) {
    const { ctx } = this;
    const rgba = (c, a) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
    switch (o.type) {
      case 'lens': {
        const e = 1 - (1 - p) ** 3;
        const r = o.r0 + (o.r1 - o.r0) * e;
        const fade = (1 - p) ** 1.5;
        ctx.globalCompositeOperation = 'lighter';
        // warm outer edge, cool inner edge: the light bent around the lens
        ctx.lineWidth = 2.2;
        ctx.strokeStyle = `rgba(255,200,150,${0.42 * fade})`;
        ctx.beginPath(); ctx.arc(o.x, o.y, r + 1.2, 0, TAU); ctx.stroke();
        ctx.lineWidth = 1.2;
        ctx.strokeStyle = `rgba(170,200,255,${0.32 * fade})`;
        ctx.beginPath(); ctx.arc(o.x, o.y, Math.max(0, r - 1.6), 0, TAU); ctx.stroke();
        // the space inside is pulled darker for a moment
        ctx.globalCompositeOperation = 'source-over';
        const g = ctx.createRadialGradient(o.x, o.y, 0, o.x, o.y, r);
        g.addColorStop(0, `rgba(0,0,0,${0.22 * fade})`);
        g.addColorStop(0.8, `rgba(0,0,0,${0.08 * fade})`);
        g.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.arc(o.x, o.y, r, 0, TAU); ctx.fill();
        break;
      }
      case 'impact': {
        const g = ctx.createRadialGradient(o.x, o.y, 0, o.x, o.y, 10 + p * 10);
        g.addColorStop(0, `rgba(225,232,255,${0.45 * (1 - p)})`);
        g.addColorStop(1, 'rgba(225,232,255,0)');
        ctx.globalCompositeOperation = 'lighter';
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.arc(o.x, o.y, 20, 0, TAU); ctx.fill();
        break;
      }
      case 'droplet': {
        o.vy += o.g * dt;
        o.x += o.vx * dt;
        o.y += o.vy * dt;
        const sp = Math.hypot(o.vx, o.vy) || 1;
        const ang = Math.atan2(o.vy, o.vx);
        const len = o.size * (1 + Math.min(2.2, sp / 120));
        const a = 1 - p * p;
        ctx.save();
        ctx.translate(o.x, o.y);
        ctx.rotate(ang);
        ctx.globalCompositeOperation = 'source-over';
        // body: a little lens of water (dark rim, bright core)
        const g = ctx.createRadialGradient(len * 0.25, -o.size * 0.3, 0, 0, 0, len);
        g.addColorStop(0, `rgba(255,255,255,${0.9 * a})`);
        g.addColorStop(0.35, `rgba(200,212,255,${0.45 * a})`);
        g.addColorStop(1, `rgba(20,24,50,${0.35 * a})`);
        ctx.fillStyle = g;
        ctx.beginPath(); ctx.ellipse(0, 0, len, o.size, 0, 0, TAU); ctx.fill();
        ctx.restore();
        break;
      }
      case 'ring': {
        const e = p * p;
        const r = o.r0 + (o.r1 - o.r0) * e;
        ctx.globalCompositeOperation = 'lighter';
        ctx.lineWidth = o.width * (1 - p * 0.5);
        ctx.strokeStyle = rgba(o.color, 0.9 * (1 - p * 0.6));
        ctx.beginPath();
        if (o.spin) ctx.ellipse(o.x, o.y, r, r * 0.42, p * 3, 0, TAU);
        else ctx.arc(o.x, o.y, r, 0, TAU);
        ctx.stroke();
        break;
      }
      case 'spiral': {
        const r = o.r * (1 - p) ** 1.6;
        o.a += o.w * dt * (1 + p * 2);
        const x = o.x + Math.cos(o.a) * r, y = o.y + Math.sin(o.a) * r * 0.55;
        ctx.globalCompositeOperation = 'lighter';
        ctx.fillStyle = rgba(o.color, Math.min(1, p * 4) * (1 - p * 0.3));
        ctx.beginPath();
        ctx.arc(x, y, o.size * (1 - p * 0.6), 0, TAU);
        ctx.fill();
        break;
      }
      case 'flash': {
        const g = ctx.createRadialGradient(o.x, o.y, 0, o.x, o.y, o.r * (1 + p));
        g.addColorStop(0, rgba(o.color, 0.8 * (1 - p)));
        g.addColorStop(1, rgba(o.color, 0));
        ctx.globalCompositeOperation = 'lighter';
        ctx.fillStyle = g;
        ctx.fillRect(o.x - 60, o.y - 60, 120, 120);
        // the dark core
        ctx.globalCompositeOperation = 'source-over';
        ctx.fillStyle = `rgba(0,0,0,${0.85 * (1 - p)})`;
        ctx.beginPath();
        ctx.arc(o.x, o.y, 3 * (1 - p), 0, TAU);
        ctx.fill();
        break;
      }
      case 'ripple': {
        const e = 1 - (1 - p) ** 3;
        const r = o.r0 + (o.r1 - o.r0) * e;
        ctx.globalCompositeOperation = 'source-over';
        ctx.lineWidth = (o.width || 1.6) * (1 - p * 0.7);
        ctx.strokeStyle = rgba(o.color, 0.75 * (1 - p));
        ctx.beginPath();
        ctx.ellipse(o.x, o.y, r, r * 0.6, 0, 0, TAU);
        ctx.stroke();
        break;
      }
      case 'drop':
      case 'block': {
        o.vy += o.g * dt;
        o.x += o.vx * dt;
        o.y += o.vy * dt;
        ctx.globalCompositeOperation = 'source-over';
        if (o.type === 'block') {
          const s = o.size;
          ctx.fillStyle = rgba(o.color, 1 - Math.max(0, p - 0.7) / 0.3);
          ctx.fillRect(Math.round(o.x - s / 2), Math.round(o.y - s / 2), s, s);
          ctx.fillStyle = 'rgba(0,0,0,.25)';
          ctx.fillRect(Math.round(o.x - s / 2), Math.round(o.y + s / 2 - 1), s, 1);
        } else {
          ctx.fillStyle = rgba(o.color, 0.85 * (1 - p));
          ctx.beginPath();
          ctx.arc(o.x, o.y, o.size, 0, TAU);
          ctx.fill();
        }
        break;
      }
    }
  }

  destroy() {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.items = [];
  }
}
