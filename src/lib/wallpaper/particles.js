// Wallpaper Engine particle systems, simulated on the CPU (they are small:
// usually a few dozen to a few hundred sprites) and drawn as textured quads.
// Covers the emitters / initializers / operators WE's presets actually use.

import { parseVec } from './weshader.js';

const v3 = (x, d = [0, 0, 0]) => {
  const a = parseVec(x);
  if (!a || !a.length) return [...d];
  if (a.length === 1) return [a[0], a[0], a[0]];
  return [a[0] ?? d[0], a[1] ?? d[1], a[2] ?? d[2]];
};
const num = (x, d) => {
  const a = parseVec(x);
  return a && a.length ? a[0] : d;
};
const rnd = (a, b) => a + Math.random() * (b - a);
const lerp3 = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

// Smooth 3D value noise for turbulence.
function hash(x, y, z) {
  let h = (x * 374761393 + y * 668265263 + z * 2147483647) | 0;
  h = (h ^ (h >>> 13)) * 1274126177;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
}
function noise3(x, y, z) {
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  const xf = x - xi, yf = y - yi, zf = z - zi;
  const s = (t) => t * t * (3 - 2 * t);
  const u = s(xf), v = s(yf), w = s(zf);
  let r = 0;
  for (let dz = 0; dz < 2; dz++)
    for (let dy = 0; dy < 2; dy++)
      for (let dx = 0; dx < 2; dx++)
        r += hash(xi + dx, yi + dy, zi + dz) * (dx ? u : 1 - u) * (dy ? v : 1 - v) * (dz ? w : 1 - w);
  return r * 2 - 1;
}
function curl(x, y, z) {
  return [noise3(x, y + 31.4, z), noise3(x + 17.1, y, z + 9.2), noise3(x + 3.3, y + 5.5, z + 71.7)];
}

export class ParticleSystem {
  /**
   * @param def particle JSON
   * @param override the object's instanceoverride
   */
  constructor(def, override = {}) {
    this.def = def;
    const o = override || {};
    this.ov = {
      rate: num(o.rate, 1),
      count: num(o.count, 1),
      size: num(o.size, 1),
      alpha: num(o.alpha, 1),
      speed: num(o.speed, 1),
      lifetime: num(o.lifetime, 1),
      color: o.colorn ? v3(o.colorn, [1, 1, 1]) : o.color ? v3(o.color, [255, 255, 255]).map((c) => c / 255) : [1, 1, 1],
      brightness: num(o.brightness, 1),
    };
    this.max = Math.max(1, Math.round(num(def.maxcount, 100) * this.ov.count));
    this.particles = [];
    this.emitters = (def.emitter || []).map((e) => ({ ...e, acc: 0, fired: false }));
    this.init = def.initializer || [];
    this.ops = def.operator || [];
    this.renderer = (def.renderer || [{ name: 'sprite' }])[0] || { name: 'sprite' };
    this.seq = num(def.sequencemultiplier, 1) || 1;
    this.time = 0;
    this.children = [];
    // Control points; flag 1 = follows the mouse cursor.
    this.cps = (def.controlpoint || []).map((c) => ({ flags: num(c.flags, 0), offset: v3(c.offset), pos: null }));
  }

  /** Moves the mouse-linked control points (particle-local coordinates). */
  setMouse(local) {
    for (const cp of this.cps) if (cp.flags & 1) cp.pos = local;
    for (const c of this.children) c.sys.setMouse?.(local);
  }

  /** Pre-simulate `starttime` seconds so the scene starts "full". */
  warmup() {
    const t = Math.min(num(this.def.starttime, 0), 30);
    for (let s = 0; s < t; s += 1 / 30) this.update(1 / 30);
  }

  spawn(at = null) {
    if (this.particles.length >= this.max) return;
    const p = {
      pos: [0, 0, 0], vel: [0, 0, 0], rot: [0, 0, 0], angVel: [0, 0, 0],
      size: 20, baseSize: 20, alpha: 1, baseAlpha: 1, color: [1, 1, 1], baseColor: [1, 1, 1],
      life: 1, age: 0, phase: Math.random() * 100, frame: 0,
    };
    for (const e of this.emitters) {
      const origin = v3(e.origin);
      const dirs = v3(e.directions, [1, 1, 0]);
      let off = [0, 0, 0];
      if (e.name === 'boxrandom') {
        const mx = v3(e.distancemax, [64, 64, 0]);
        const mn = v3(e.distancemin, [0, 0, 0]);
        off = [0, 1, 2].map((i) => {
          const d = rnd(mn[i], mx[i]);
          return (Math.random() < 0.5 ? -d : d) * dirs[i];
        });
      } else {
        // sphererandom: a random direction at a random distance
        const mx = num(e.distancemax, 256);
        const mn = num(e.distancemin, 0);
        let d = [rnd(-1, 1), rnd(-1, 1), rnd(-1, 1)].map((x, i) => x * dirs[i]);
        const len = Math.hypot(...d) || 1;
        const r = rnd(mn, mx);
        off = d.map((x) => (x / len) * r);
        const sp = [num(e.speedmin, 0), num(e.speedmax, 0)];
        if (sp[1] > 0) {
          const s = rnd(sp[0], sp[1]);
          p.vel = d.map((x) => (x / len) * s);
        }
      }
      const cp = this.cps[num(e.controlpoint, 0)];
      if (cp?.pos) {
        origin[0] += cp.pos[0] + cp.offset[0];
        origin[1] += cp.pos[1] + cp.offset[1];
      }
      p.pos = [origin[0] + off[0], origin[1] + off[1], origin[2] + off[2]];
      break;
    }
    if (at) p.pos = [p.pos[0] + at[0], p.pos[1] + at[1], p.pos[2] + at[2]];
    for (const i of this.init) {
      switch (i.name) {
        case 'lifetimerandom':
          p.life = rnd(num(i.min, 1), num(i.max, 1)) * this.ov.lifetime;
          break;
        case 'sizerandom':
          p.baseSize = rnd(num(i.min, 20), num(i.max, 20)) * this.ov.size;
          break;
        case 'velocityrandom': {
          const a = v3(i.min, [-32, -32, 0]), b = v3(i.max, [32, 32, 0]);
          p.vel = [0, 1, 2].map((k) => p.vel[k] + rnd(a[k], b[k]));
          break;
        }
        case 'colorrandom': {
          const a = v3(i.min, [255, 255, 255]), b = v3(i.max ?? i.min, [255, 255, 255]);
          const t = Math.random();
          p.baseColor = lerp3(a, b, t).map((c) => c / 255);
          break;
        }
        case 'alpharandom':
          p.baseAlpha = rnd(num(i.min, 1), num(i.max, 1));
          break;
        case 'rotationrandom': {
          const a = v3(i.min, [0, 0, 0]), b = v3(i.max, [0, 0, 6.28318]);
          p.rot = [0, 1, 2].map((k) => rnd(a[k], b[k]));
          break;
        }
        case 'angularvelocityrandom': {
          const a = v3(i.min, [0, 0, -5]), b = v3(i.max, [0, 0, 5]);
          p.angVel = [0, 1, 2].map((k) => rnd(a[k], b[k]));
          break;
        }
        case 'turbulentvelocityrandom': {
          const s = rnd(num(i.speedmin, 100), num(i.speedmax, 250));
          const sc = num(i.scale, 1) * 0.01;
          const c = curl(p.pos[0] * sc, p.pos[1] * sc, this.time * 0.1 + num(i.offset, 0));
          const l = Math.hypot(...c) || 1;
          p.vel = [0, 1, 2].map((k) => p.vel[k] + (c[k] / l) * s * (k === 2 ? 0 : 1));
          break;
        }
        case 'positionoffsetrandom': {
          const d = num(i.distance, 0);
          p.pos[0] += rnd(-d, d);
          p.pos[1] += rnd(-d, d);
          break;
        }
      }
    }
    p.vel = p.vel.map((x) => x * this.ov.speed);
    p.color = [...p.baseColor];
    p.size = p.baseSize;
    p.alpha = p.baseAlpha;
    this.particles.push(p);
    return p;
  }

  update(dt) {
    this.time += dt;
    // Emission
    for (const e of this.emitters) {
      if (num(e.instantaneous, 0) > 0) {
        if (!e.fired) {
          e.fired = true;
          for (let k = 0; k < num(e.instantaneous, 0) * this.ov.count; k++) this.spawn();
        }
        continue;
      }
      const rate = num(e.rate, 5) * this.ov.rate * Math.min(this.ov.count, 1);
      e.acc += rate * dt;
      while (e.acc >= 1) {
        e.acc -= 1;
        this.spawn();
      }
    }
    // Simulation
    const alive = [];
    for (const p of this.particles) {
      p.age += dt;
      if (p.age >= p.life) continue;
      const t = p.age / p.life;
      p.size = p.baseSize;
      p.alpha = p.baseAlpha;
      p.color[0] = p.baseColor[0];
      p.color[1] = p.baseColor[1];
      p.color[2] = p.baseColor[2];
      let offset = null;
      for (const op of this.ops) {
        switch (op.name) {
          case 'movement': {
            const g = v3(op.gravity, [0, 0, 0]);
            const drag = num(op.drag, 0);
            for (let k = 0; k < 3; k++) {
              p.vel[k] += g[k] * dt;
              p.vel[k] -= p.vel[k] * Math.min(1, drag * dt);
            }
            break;
          }
          case 'angularmovement': {
            const f = v3(op.force, [0, 0, 0]);
            const drag = num(op.drag, 0);
            for (let k = 0; k < 3; k++) {
              p.angVel[k] += f[k] * dt;
              p.angVel[k] -= p.angVel[k] * Math.min(1, drag * dt);
            }
            break;
          }
          case 'alphafade': {
            const fin = num(op.fadeintime, 0.5), fout = num(op.fadeouttime, 0.5);
            if (t < fin) p.alpha *= t / Math.max(fin, 1e-4);
            if (t > fout) p.alpha *= Math.max(0, 1 - (t - fout) / Math.max(1 - fout, 1e-4));
            break;
          }
          case 'sizechange': {
            const st = num(op.starttime, 0), et = num(op.endtime, 1);
            const k = Math.min(1, Math.max(0, (t - st) / Math.max(et - st, 1e-4)));
            p.size *= num(op.startvalue, 1) + (num(op.endvalue, 0) - num(op.startvalue, 1)) * k;
            break;
          }
          case 'alphachange': {
            const st = num(op.starttime, 0), et = num(op.endtime, 1);
            const k = Math.min(1, Math.max(0, (t - st) / Math.max(et - st, 1e-4)));
            p.alpha *= num(op.startvalue, 1) + (num(op.endvalue, 0) - num(op.startvalue, 1)) * k;
            break;
          }
          case 'colorchange': {
            const st = num(op.starttime, 0), et = num(op.endtime, 1);
            const k = Math.min(1, Math.max(0, (t - st) / Math.max(et - st, 1e-4)));
            const c = lerp3(v3(op.startvalue, [1, 1, 1]), v3(op.endvalue, [1, 1, 1]), k);
            p.color = p.color.map((x, i) => x * c[i]);
            break;
          }
          case 'oscillatealpha': {
            const f = rnd(num(op.frequencymin, 0), num(op.frequencymax, 10)) || 1;
            const s = num(op.scalemin, 0) + (num(op.scalemax, 1) - num(op.scalemin, 0)) * (0.5 + 0.5 * Math.sin(p.phase + p.age * f));
            p.alpha *= s;
            break;
          }
          case 'oscillatesize': {
            const f = num(op.frequencymax, 5);
            const s = num(op.scalemin, 0.8) + (num(op.scalemax, 1.2) - num(op.scalemin, 0.8)) * (0.5 + 0.5 * Math.sin(p.phase + p.age * f));
            p.size *= s;
            break;
          }
          case 'oscillateposition': {
            const f = (num(op.frequencymin, 0) + num(op.frequencymax, 5)) / 2;
            const s = (num(op.scalemin, 0) + num(op.scalemax, 10)) / 2;
            const m = v3(op.mask, [1, 1, 0]);
            offset = [0, 1, 2].map((k) => Math.sin(p.phase * (k + 1) + p.age * f) * s * m[k]);
            break;
          }
          case 'turbulence': {
            const sc = num(op.scale, 0.005);
            const sp = (num(op.speedmin, 500) + num(op.speedmax, 1000)) / 2;
            const ts = num(op.timescale, 1);
            const m = v3(op.mask, [1, 1, 0]);
            const c = curl(p.pos[0] * sc, p.pos[1] * sc, this.time * ts * 0.1 + p.phase);
            for (let k = 0; k < 3; k++) p.vel[k] += c[k] * sp * m[k] * dt;
            break;
          }
          case 'vortex': {
            const sp = num(op.speedinner, 100);
            const ctr = v3(op.offset, [0, 0, 0]);
            const dx = p.pos[0] - ctr[0], dy = p.pos[1] - ctr[1];
            const l = Math.hypot(dx, dy) || 1;
            p.vel[0] += (-dy / l) * sp * dt;
            p.vel[1] += (dx / l) * sp * dt;
            break;
          }
        }
      }
      for (let k = 0; k < 3; k++) {
        p.pos[k] += p.vel[k] * dt;
        p.rot[k] += p.angVel[k] * dt;
      }
      p.drawPos = offset ? [p.pos[0] + offset[0], p.pos[1] + offset[1], p.pos[2] + offset[2]] : p.pos;
      p.frame = (t * this.seq) % 1;
      alive.push(p);
    }
    this.particles = alive;
    // Child systems (e.g. the glow that follows a shooting star).
    for (const c of this.children) {
      if (c.type === 'eventfollow') {
        const rate = c.rate;
        for (const p of this.particles) {
          p.childAcc = (p.childAcc || 0) + rate * dt;
          while (p.childAcc >= 1) {
            p.childAcc -= 1;
            c.sys.spawn(p.drawPos || p.pos);
          }
        }
      } else if (c.type === 'eventspawn' || c.type === 'eventdeath') {
        // approximated as following the parent once
        for (const p of this.particles) {
          if (!p.childDone) {
            p.childDone = true;
            c.sys.spawn(p.drawPos || p.pos);
          }
        }
      }
      c.sys.update(dt);
    }
  }

  /** Attaches a child system. Follow-type children are fed by the parent. */
  addChild(type, sys) {
    let rate = 0;
    if (type !== 'static') {
      rate = sys.emitters.reduce((a, e) => a + num(e.rate, 5), 0) * sys.ov.rate;
      sys.emitters = [];
    }
    this.children.push({ type: type || 'static', sys, rate });
  }

  /** All live particles of this system and its children. */
  *all() {
    yield [this, this.particles];
    for (const c of this.children) yield* c.sys.all();
  }
}
