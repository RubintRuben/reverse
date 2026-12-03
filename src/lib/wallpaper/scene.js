// A WebGL2 renderer for Wallpaper Engine "scene" wallpapers.
//
// It reads the wallpaper exactly like the engine does — scene.json, models,
// materials, .tex textures, effect definitions and the effect shaders
// themselves (translated by weshader.js) — and renders image layers with
// their full effect chains (multi-pass, named render targets), particle
// systems, the camera projection and mouse parallax.

import { buildShader, compileProgram, parseVec, setUniform } from './weshader.js';
import { ParticleSystem } from './particles.js';

const COPY_VS = `#version 300 es
in vec3 a_Position; in vec2 a_TexCoord; out vec2 v_uv;
uniform vec4 u_uvScale;
void main(){ gl_Position = vec4(a_Position, 1.0); v_uv = a_TexCoord * u_uvScale.xy + u_uvScale.zw; }`;
const COPY_FS = `#version 300 es
precision highp float; in vec2 v_uv; uniform sampler2D u_tex; out vec4 o;
void main(){ o = texture(u_tex, v_uv); }`;

// Draws a layer (or the final frame) with a 2D transform in clip space.
const LAYER_VS = `#version 300 es
in vec3 a_Position; in vec2 a_TexCoord; out vec2 v_uv;
uniform mat3 u_m; // local quad (-.5….5) → clip
void main(){ vec2 c = a_Position.xy * 0.5; gl_Position = vec4((u_m * vec3(c, 1.0)).xy, 0.0, 1.0); v_uv = vec2(a_TexCoord.x, 1.0 - a_TexCoord.y); }`;
const LAYER_FS = `#version 300 es
precision highp float; in vec2 v_uv; uniform sampler2D u_tex; uniform vec4 u_color; out vec4 o;
void main(){ vec4 c = texture(u_tex, v_uv); o = vec4(c.rgb * u_color.rgb, c.a * u_color.a); }`;

const PART_VS = `#version 300 es
in vec2 a_pos; in vec2 a_uv; in vec4 a_color; out vec2 v_uv; out vec4 v_color;
uniform mat3 u_m; // particle local space → clip
void main(){ gl_Position = vec4((u_m * vec3(a_pos, 1.0)).xy, 0.0, 1.0); v_uv = a_uv; v_color = a_color; }`;
const PART_FS = `#version 300 es
precision highp float; in vec2 v_uv; in vec4 v_color;
uniform sampler2D u_tex; uniform sampler2D u_tex1; uniform sampler2D u_scene;
uniform float u_overbright; uniform float u_fmt; uniform float u_fmt1; uniform float u_refract; uniform float u_amount; uniform vec2 u_screen;
out vec4 o;
void main(){
  vec4 t = texture(u_tex, v_uv);
  // WE's single/dual-channel textures: R8 = alpha only, RG88 = luminance + alpha.
  if (u_fmt > 8.5) t = vec4(1.0, 1.0, 1.0, t.r);
  else if (u_fmt > 7.5) t = vec4(t.rrr, t.g);
  vec4 c = t * v_color;
  if (u_refract > 0.5) {
    // REFRACT: the normal map (texture 1) bends the picture behind the particle.
    vec4 nm = texture(u_tex1, v_uv);
    vec2 n = nm.rg * 2.0 - 1.0;
    float mask = u_fmt1 > 7.5 ? 1.0 : nm.a;
    vec2 suv = gl_FragCoord.xy / u_screen + n * u_amount * 0.03 * c.a;
    vec3 bg = texture(u_scene, suv).rgb;
    o = vec4(bg * mix(vec3(1.0), c.rgb * u_overbright, 0.35), c.a * mask);
    return;
  }
  o = vec4(c.rgb * u_overbright, c.a);
}`;

// Presents the frame, bending it around click ripples (a small gravitational lens).
const WARP_FS = `#version 300 es
precision highp float; in vec2 v_uv; uniform sampler2D u_tex; uniform vec4 u_r[4]; uniform vec2 u_aspect; out vec4 o;
void main(){
  vec2 off = vec2(0.0);
  for (int i = 0; i < 4; i++) {
    vec4 r = u_r[i];
    if (r.w <= 0.0) continue;
    vec2 d = (v_uv - r.xy) * u_aspect;
    float dist = length(d);
    // a small swell of bent space: pulls the picture outward, no visible edge
    float radius = 0.006 + r.z * 0.065;
    float k = exp(-pow((dist - radius) / 0.022, 2.0)) * r.w * (1.0 - r.z) * (1.0 - r.z);
    vec2 dir = dist > 1e-5 ? d / dist : vec2(0.0);
    off -= dir / u_aspect * k * 0.012;
  }
  o = vec4(texture(u_tex, v_uv + off).rgb, 1.0);
}`;

const IDENT4 = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const IDENT3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];

function vec(v, d) {
  const a = parseVec(v);
  if (!a || !a.length) return d;
  return d.map((x, i) => a[i] ?? (a.length === 1 ? a[0] : x));
}
function value(v, d) {
  if (v && typeof v === 'object' && !Array.isArray(v) && 'value' in v) return v.value;
  return v ?? d;
}

/** 2D affine as a column-major mat3. */
function mat3(a, b, c, d, tx, ty) {
  return [a, b, 0, c, d, 0, tx, ty, 1];
}
function mul3(m, n) {
  const r = new Array(9);
  for (let i = 0; i < 3; i++)
    for (let j = 0; j < 3; j++) r[j * 3 + i] = m[i] * n[j * 3] + m[3 + i] * n[j * 3 + 1] + m[6 + i] * n[j * 3 + 2];
  return r;
}

export class SceneRenderer {
  /**
   * @param canvas target canvas
   * @param base URL of the project folder, ending with "/"
   */
  constructor(canvas, base, opts = {}) {
    this.canvas = canvas;
    this.base = base;
    this.opts = { quality: 1, fps: 60, ...opts };
    this.pointer = [0.5, 0.5];
    this.smoothPointer = [0.5, 0.5];
    this.running = false;
    this.texCache = new Map();
    this.textCache = new Map();
    this.progCache = new Map();
    this.objects = [];
    this.errors = [];
    this.t0 = performance.now();
    this.onFrame = null;
  }

  // ---------------------------------------------------------------- loading
  async fetchText(path) {
    if (this.textCache.has(path)) return this.textCache.get(path);
    const p = fetch(this.base + encodePath(path)).then((r) => {
      if (!r.ok) throw new Error(`${path}: ${r.status}`);
      return r.text();
    });
    this.textCache.set(path, p);
    return p;
  }
  async fetchJSON(path) {
    const t = await this.fetchText(path);
    return JSON.parse(t.replace(/^﻿/, ''));
  }

  async load() {
    const gl = this.canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, premultipliedAlpha: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('WebGL2 is not available');
    this.gl = gl;
    this.quad = this.makeQuad();
    this.copy = compileProgram(gl, COPY_VS, COPY_FS);
    this.layerProg = compileProgram(gl, LAYER_VS, LAYER_FS);
    this.warpProg = compileProgram(gl, COPY_VS, WARP_FS);
    this.partProg = this.makeParticleProgram();
    this.white = this.solidTexture([255, 255, 255, 255]);
    this.black = this.solidTexture([0, 0, 0, 255]);

    const scene = await this.fetchJSON('scene.json');
    this.scene = scene;
    const g = scene.general || {};
    const ortho = g.orthogonalprojection || {};
    this.W = Number(ortho.width) || 1920;
    this.H = Number(ortho.height) || 1080;
    if (ortho.auto) {
      this.W = 1920;
      this.H = 1080;
    }
    const fov = (Number(value(g.fov, 50)) || 50) * Math.PI / 180;
    this.eye = [this.W / 2, this.H / 2, this.H / 2 / Math.tan(fov / 2)];
    this.clear = vec(g.clearcolor, [0, 0, 0]);
    this.parallax = {
      on: !!value(g.cameraparallax, false),
      amount: Number(value(g.cameraparallaxamount, 0.5)),
      delay: Number(value(g.cameraparallaxdelay, 0.1)),
      mouse: Number(value(g.cameraparallaxmouseinfluence, 0.5)),
    };
    this.ambient = vec(g.ambientcolor, [0.3, 0.3, 0.3]);
    this.skylight = vec(g.skylightcolor, [0.3, 0.3, 0.3]);

    for (const obj of scene.objects || []) {
      if (value(obj.visible, true) === false) continue;
      try {
        if (obj.image) {
          const layer = await this.loadImageObject(obj);
          if (layer) this.objects.push(layer);
        } else if (obj.particle) {
          const ps = await this.loadParticleObject(obj);
          if (ps) this.objects.push(ps);
        }
      } catch (e) {
        this.errors.push(`${obj.name || obj.id}: ${e.message || e}`);
      }
    }
    for (const o of this.objects) if (o.kind === 'particles') o.sys.warmup();
    this.resize();
  }

  makeQuad() {
    const gl = this.gl;
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    // x y z u v — uv (0,0) at the bottom of clip space, so render targets keep
    // the "row 0 = top of the image" layout of every other texture.
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 0, 0, 0, 1, -1, 0, 1, 0, -1, 1, 0, 0, 1, 1, 1, 0, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 20, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 20, 12);
    gl.bindVertexArray(null);
    return vao;
  }

  makeParticleProgram() {
    const gl = this.gl;
    const p = compileProgram(gl, PART_VS, PART_FS);
    p.aPos = gl.getAttribLocation(p.program, 'a_pos');
    p.aUv = gl.getAttribLocation(p.program, 'a_uv');
    p.aColor = gl.getAttribLocation(p.program, 'a_color');
    p.vao = gl.createVertexArray();
    p.buf = gl.createBuffer();
    gl.bindVertexArray(p.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, p.buf);
    gl.enableVertexAttribArray(p.aPos);
    gl.vertexAttribPointer(p.aPos, 2, gl.FLOAT, false, 32, 0);
    gl.enableVertexAttribArray(p.aUv);
    gl.vertexAttribPointer(p.aUv, 2, gl.FLOAT, false, 32, 8);
    gl.enableVertexAttribArray(p.aColor);
    gl.vertexAttribPointer(p.aColor, 4, gl.FLOAT, false, 32, 16);
    gl.bindVertexArray(null);
    p.data = new Float32Array(6 * 8 * 512);
    return p;
  }

  solidTexture(rgba) {
    const gl = this.gl;
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(rgba));
    return { tex: t, tw: 1, th: 1, iw: 1, ih: 1, frames: [] };
  }

  /** Loads a WE texture by name ("masks/x", "util/noise", "particle/drop"…). */
  loadTexture(name) {
    if (!name) return Promise.resolve(null);
    if (this.texCache.has(name)) return this.texCache.get(name);
    const p = (async () => {
      const gl = this.gl;
      const path = /\.(png|jpe?g|gif|webp)$/i.test(name) ? name : `materials/${name}.tex`;
      const r = await fetch(this.base + encodePath(path));
      if (!r.ok) throw new Error(`texture ${name}: ${r.status}`);
      const info = JSON.parse(r.headers.get('x-tex') || '{}');
      const type = r.headers.get('content-type') || '';
      const t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      let tw, th;
      if (type.startsWith('image/')) {
        const bmp = await createImageBitmap(await r.blob(), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
        tw = Math.max(info.tw || 0, bmp.width);
        th = Math.max(info.th || 0, bmp.height);
        if (tw === bmp.width && th === bmp.height) {
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
        } else {
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, tw, th, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
        }
        info.iw = info.iw || bmp.width;
        info.ih = info.ih || bmp.height;
        bmp.close?.();
      } else {
        const data = new Uint8Array(await r.arrayBuffer());
        tw = info.tw;
        th = info.th;
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, tw, th, 0, gl.RGBA, gl.UNSIGNED_BYTE, data.subarray(0, tw * th * 4));
      }
      const nearest = (info.flags & 1) !== 0;
      const clamp = (info.flags & 2) !== 0;
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, nearest ? gl.NEAREST : gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, nearest ? gl.NEAREST : gl.LINEAR);
      const wrap = clamp ? gl.CLAMP_TO_EDGE : gl.REPEAT;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
      const format = type.startsWith('image/') ? 0 : info.format || 0;
      return { tex: t, tw, th, iw: info.iw || tw, ih: info.ih || th, frames: info.frames || [], format };
    })();
    this.texCache.set(name, p);
    p.catch(() => this.texCache.delete(name));
    return p;
  }

  target(w, h) {
    const gl = this.gl;
    w = Math.max(1, Math.round(w));
    h = Math.max(1, Math.round(h));
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return { fb, tex, tw: w, th: h, iw: w, ih: h, w, h, frames: [] };
  }
  freeTarget(t) {
    if (!t) return;
    this.gl.deleteFramebuffer(t.fb);
    this.gl.deleteTexture(t.tex);
  }

  async program(shader, combos, textures) {
    const key = `${shader}|${JSON.stringify(combos || {})}|${textures.map((t) => (t ? 1 : 0)).join('')}`;
    if (!this.progCache.has(key)) {
      this.progCache.set(
        key,
        (async () => {
          const src = await buildShader((p) => this.fetchText(p), shader, combos, textures);
          const prog = compileProgram(this.gl, src.vs, src.fs);
          prog.annotations = src.uniforms;
          return prog;
        })(),
      );
    }
    return this.progCache.get(key);
  }

  async loadImageObject(obj) {
    const model = await this.fetchJSON(obj.image);
    const fullscreen = /fullscreenlayer|compositelayer/i.test(obj.image) || model.fullscreen;
    let matPass = {};
    if (model.material) {
      const mat = await this.fetchJSON(model.material).catch(() => ({}));
      matPass = (mat.passes || [])[0] || {};
    }
    const texName = (matPass.textures || [])[0];
    let base = null;
    if (!fullscreen) {
      if (!texName || String(texName).startsWith('_rt_')) return null;
      base = await this.loadTexture(texName);
    }
    const size = vec(obj.size, [base?.iw || this.W, base?.ih || this.H]);
    const layer = {
      kind: 'image',
      fullscreen,
      name: obj.name,
      base,
      w: fullscreen ? this.W : size[0],
      h: fullscreen ? this.H : size[1],
      origin: vec(obj.origin, [this.W / 2, this.H / 2, 0]),
      scale: vec(obj.scale, [1, 1, 1]),
      angle: vec(obj.angles, [0, 0, 0])[2],
      alpha: Number(value(obj.alpha, 1)),
      color: vec(value(obj.color, '1 1 1'), [1, 1, 1]),
      brightness: Number(value(obj.brightness, 1)),
      depth: vec(obj.parallaxDepth, [1, 1]),
      blending: matPass.blending || 'translucent',
      effects: [],
    };
    for (const fx of obj.effects || []) {
      if (value(fx.visible, true) === false) continue;
      try {
        const e = await this.loadEffect(fx, layer);
        if (e) layer.effects.push(e);
      } catch (err) {
        this.errors.push(`${obj.name} › ${fx.file}: ${err.message || err}`);
      }
    }
    return layer;
  }

  async loadEffect(fx, layer) {
    const def = await this.fetchJSON(fx.file);
    const passes = [];
    for (let i = 0; i < (def.passes || []).length; i++) {
      const dp = def.passes[i];
      const over = (fx.passes || [])[i] || {};
      if (!dp.material) continue;
      const mat = await this.fetchJSON(dp.material);
      const mp = (mat.passes || [])[0] || {};
      const combos = { ...(mp.combos || {}), ...(over.combos || {}) };
      // Texture slots: scene override › material › shader default.
      const names = [];
      const n = Math.max((mp.textures || []).length, (over.textures || []).length, 8);
      for (let k = 0; k < n; k++) names[k] = (over.textures || [])[k] ?? (mp.textures || [])[k] ?? null;
      const binds = {};
      for (const b of dp.bind || []) binds[b.index] = b.name;
      const bound = names.map((x, k) => !!(x || binds[k] || k === 0));
      const prog = await this.program(mp.shader, combos, bound);
      // Fill defaults from the shader annotations for unset samplers.
      for (const [uname, a] of Object.entries(prog.annotations)) {
        const m = uname.match(/^g_Texture(\d+)$/);
        if (m && !names[+m[1]] && !binds[+m[1]] && a.default && +m[1] > 0) names[+m[1]] = a.default;
      }
      const textures = await Promise.all(
        names.map((x, k) => (x && !String(x).startsWith('_rt_') && !binds[k] ? this.loadTexture(x).catch(() => null) : null)),
      );
      passes.push({
        prog,
        textures,
        names,
        binds,
        target: dp.target || null,
        values: { ...(mp.constantshadervalues || {}), ...(over.constantshadervalues || {}) },
      });
    }
    const fbos = (def.fbos || []).map((f) => ({ name: f.name, scale: Number(f.scale) || 1 }));
    return { file: fx.file, passes, fbos, targets: {} };
  }

  async loadParticleObject(obj) {
    const def = await this.fetchJSON(obj.particle);
    const sys = await this.makeSystem(def, obj.instanceoverride);
    return {
      kind: 'particles',
      name: obj.name,
      sys,
      origin: vec(obj.origin, [this.W / 2, this.H / 2, 0]),
      scale: vec(obj.scale, [1, 1, 1]),
      angle: vec(obj.angles, [0, 0, 0])[2],
      alpha: Number(value(obj.alpha, 1)),
      depth: vec(obj.parallaxDepth, [1, 1]),
    };
  }

  async makeSystem(def, override, depth = 0) {
    const sys = new ParticleSystem(def, override);
    const mat = await this.fetchJSON(def.material).catch(() => ({}));
    const mp = (mat.passes || [])[0] || {};
    const tex = await this.loadTexture((mp.textures || [])[0] || 'util/white').catch(() => this.white);
    const csv = mp.constantshadervalues || {};
    const refract = Number(value((mp.combos || {}).REFRACT, 0)) === 1;
    const normal = refract ? await this.loadTexture((mp.textures || [])[1]).catch(() => null) : null;
    sys.mat = {
      tex: tex || this.white,
      blending: mp.blending || 'translucent',
      overbright: Number(value(csv.ui_editor_properties_overbright ?? csv.overbright, 1)) || 1,
      refract: !!normal,
      normal,
      amount: Number(value(csv.ui_editor_properties_refract_amount ?? csv.refractamount, 0.04)),
    };
    if (depth < 2) {
      for (const c of def.children || []) {
        try {
          const cd = await this.fetchJSON(c.name);
          const child = await this.makeSystem(cd, override, depth + 1);
          sys.addChild(c.type || 'static', child);
        } catch (e) {
          this.errors.push(`child ${c.name}: ${e.message || e}`);
        }
      }
    }
    return sys;
  }

  /** Binds the refraction inputs (or turns refraction off) and sets blending. */
  particleRefract(mat) {
    const gl = this.gl;
    const P = this.partProg;
    const U = P.uniforms;
    if (!mat.refract) {
      if (U.u_refract) gl.uniform1f(U.u_refract.loc, 0);
      this.blend(mat.blending === 'additive' ? 'additive' : 'translucent');
      return;
    }
    // A fresh copy of what is behind the particles.
    const copy = this.namedRT('_rt_FullFrameBuffer');
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sceneTarget.fb);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, mat.normal.tex);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, copy.tex);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(U.u_tex1.loc, 1);
    gl.uniform1i(U.u_scene.loc, 2);
    gl.uniform1f(U.u_refract.loc, 1);
    gl.uniform1f(U.u_fmt1.loc, mat.normal.format || 0);
    gl.uniform1f(U.u_amount.loc, mat.amount);
    gl.uniform2f(U.u_screen.loc, this.sceneTarget.w, this.sceneTarget.h);
    this.blend('translucent');
  }

  /** "rope" renderer: one ribbon through the particles in spawn order. */
  drawRope(sys, list, o) {
    const gl = this.gl;
    const P = this.partProg;
    const n = list.length;
    if (n < 2) return;
    const need = (n - 1) * 6 * 8;
    if (P.data.length < need) P.data = new Float32Array(need * 2);
    const d = P.data;
    const ov = sys.ov;
    let i = 0;
    const col = (p) => [p.color[0] * ov.color[0] * ov.brightness, p.color[1] * ov.color[1] * ov.brightness, p.color[2] * ov.color[2] * ov.brightness, p.alpha * ov.alpha * o.alpha];
    // Per-point normals (averaged between neighbours).
    const pts = list.map((p) => p.drawPos || p.pos);
    const nrm = pts.map((q, k) => {
      const a = pts[Math.max(0, k - 1)], b = pts[Math.min(n - 1, k + 1)];
      const dx = b[0] - a[0], dy = b[1] - a[1];
      const l = Math.hypot(dx, dy) || 1;
      return [-dy / l, dx / l];
    });
    const put = (k, side) => {
      const p = list[k], q = pts[k], w = p.size * 0.5 * side, c = col(p);
      d[i++] = q[0] + nrm[k][0] * w;
      d[i++] = q[1] + nrm[k][1] * w;
      d[i++] = k / (n - 1);
      d[i++] = side < 0 ? 1 : 0;
      d[i++] = c[0]; d[i++] = c[1]; d[i++] = c[2]; d[i++] = c[3];
    };
    for (let k = 0; k < n - 1; k++) {
      const a = pts[k], b = pts[k + 1];
      if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) < 0.01) continue; // standing still
      put(k, -1); put(k, 1); put(k + 1, -1);
      put(k, 1); put(k + 1, 1); put(k + 1, -1);
    }
    if (!i) return;
    gl.bufferData(gl.ARRAY_BUFFER, d.subarray(0, i), gl.STREAM_DRAW);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, sys.mat.tex.tex);
    gl.uniform1i(P.uniforms.u_tex.loc, 0);
    gl.uniform1f(P.uniforms.u_overbright.loc, sys.mat.overbright);
    gl.uniform1f(P.uniforms.u_fmt.loc, sys.mat.tex.format || 0);
    this.particleRefract(sys.mat);
    gl.drawArrays(gl.TRIANGLES, 0, i / 8);
  }

  // ---------------------------------------------------------------- frame
  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const w = Math.max(64, Math.round(this.canvas.clientWidth * dpr * this.opts.quality));
    const h = Math.max(64, Math.round(this.canvas.clientHeight * dpr * this.opts.quality));
    if (this.canvas.width !== w || this.canvas.height !== h || !this.sceneTarget) {
      this.canvas.width = w;
      this.canvas.height = h;
      this.freeTarget(this.sceneTarget);
      this.freeTarget(this.sceneCopy);
      this.sceneTarget = this.target(w, h);
      this.sceneCopy = null;
      // Layer buffers scale with the on-screen size of the scene.
      for (const o of this.objects) {
        if (o.kind !== 'image') continue;
        this.freeTarget(o.a);
        this.freeTarget(o.b);
        o.a = o.b = null;
        for (const e of o.effects) {
          for (const k in e.targets) this.freeTarget(e.targets[k]);
          e.targets = {};
        }
      }
    }
  }

  /** Scene units → clip space ("cover" fit, y up), plus mouse parallax. */
  view(depth = [1, 1]) {
    const cw = this.canvas.width, ch = this.canvas.height;
    const ca = cw / ch, sa = this.W / this.H;
    const visW = ca > sa ? this.W : this.H * ca;
    const visH = ca > sa ? this.W / ca : this.H;
    let ox = 0, oy = 0;
    if (this.parallax.on) {
      const amt = this.parallax.amount * 0.04 * this.W;
      ox = (this.smoothPointer[0] - 0.5) * amt * depth[0];
      oy = -(this.smoothPointer[1] - 0.5) * amt * depth[1];
    }
    const sx = 2 / visW, sy = 2 / visH;
    return mat3(sx, 0, 0, sy, -(this.W / 2 + ox) * sx, -(this.H / 2 + oy) * sy);
  }

  /** The cursor in an object's local coordinates (inverse of view × model). */
  pointerLocal(o) {
    const cw = this.canvas.width, ch = this.canvas.height;
    const ca = cw / ch, sa = this.W / this.H;
    const visW = ca > sa ? this.W : this.H * ca;
    const visH = ca > sa ? this.W / ca : this.H;
    let ox = 0, oy = 0;
    if (this.parallax.on) {
      const amt = this.parallax.amount * 0.04 * this.W;
      ox = (this.smoothPointer[0] - 0.5) * amt * (o.depth?.[0] ?? 1);
      oy = -(this.smoothPointer[1] - 0.5) * amt * (o.depth?.[1] ?? 1);
    }
    const x = this.W / 2 + ox + (this.pointer[0] - 0.5) * visW - o.origin[0];
    const y = this.H / 2 + oy + (0.5 - this.pointer[1]) * visH - o.origin[1];
    const c = Math.cos(-o.angle), s = Math.sin(-o.angle);
    return [(x * c - y * s) / (o.scale[0] || 1), (x * s + y * c) / (o.scale[1] || 1), 0];
  }

  layerScale() {
    // Render layers at (about) their on-screen resolution.
    const cw = this.canvas.width, ch = this.canvas.height;
    const ca = cw / ch, sa = this.W / this.H;
    const s = ca > sa ? cw / this.W : ch / this.H;
    return Math.min(1, Math.max(0.2, s));
  }

  engineUniforms(prog, input, targetW, targetH, layer) {
    const gl = this.gl;
    const U = prog.uniforms;
    const t = this.time;
    const set = (n, v) => U[n] && setUniform(gl, U[n], v);
    set('g_Time', t);
    const d = new Date();
    set('g_Daytime', (d.getHours() * 3600 + d.getMinutes() * 60 + d.getSeconds()) / 86400);
    set('g_PointerPosition', this.pointer);
    set('g_PointerPositionLast', this.lastPointer || this.pointer);
    set('g_ParallaxPosition', this.smoothPointer);
    set('g_Screen', [this.canvas.width, this.canvas.height, this.canvas.width / this.canvas.height]);
    set('g_TexelSize', [1 / (input?.tw || targetW), 1 / (input?.th || targetH)]);
    set('g_TexelSizeHalf', [0.5 / (input?.tw || targetW), 0.5 / (input?.th || targetH)]);
    for (const m of ['g_ModelViewProjectionMatrix', 'g_ModelViewProjectionMatrixInverse', 'g_EffectTextureProjectionMatrix', 'g_EffectTextureProjectionMatrixInverse', 'g_ModelMatrix', 'g_ModelMatrixInverse', 'g_ViewProjectionMatrix', 'g_ProjectionMatrix', 'g_ViewMatrix', 'g_EffectModelViewProjectionMatrix', 'g_EffectModelMatrix']) set(m, IDENT4);
    set('g_Alpha', layer?.alpha ?? 1);
    set('g_UserAlpha', 1);
    set('g_Color', layer?.color ?? [1, 1, 1]);
    set('g_Color4', [...(layer?.color ?? [1, 1, 1]), layer?.alpha ?? 1]);
    set('g_Brightness', layer?.brightness ?? 1);
    set('g_LightAmbientColor', this.ambient);
    set('g_LightSkylightColor', this.skylight);
    // A 2D scene's perspective camera: centred on the scene, far enough back
    // to see all of it at the scene's field of view (some effects ray-march
    // from here; an eye at the origin sits inside their spheres → black).
    set('g_EyePosition', this.eye);
    set('g_ViewForward', [0, 0, -1]);
    set('g_OrientationUp', [0, 1, 0]);
    set('g_OrientationRight', [1, 0, 0]);
    set('g_OrientationForward', [0, 0, 1]);
    set('g_ViewUp', [0, 1, 0]);
    set('g_ViewRight', [1, 0, 0]);
  }

  runEffects(layer, scaleK) {
    const gl = this.gl;
    const w = layer.w * scaleK, h = layer.h * scaleK;
    if (!layer.a) {
      layer.a = this.target(w, h);
      layer.b = this.target(w, h);
    }
    // Base image (or the screen so far for full-screen layers).
    gl.bindFramebuffer(gl.FRAMEBUFFER, layer.a.fb);
    gl.viewport(0, 0, layer.a.w, layer.a.h);
    gl.disable(gl.BLEND);
    gl.useProgram(this.copy.program);
    gl.activeTexture(gl.TEXTURE0);
    if (layer.fullscreen) {
      gl.bindTexture(gl.TEXTURE_2D, this.sceneTarget.tex);
      // the scene target is stored bottom-up; flip into image layout
      gl.uniform4f(this.copy.uniforms.u_uvScale.loc, 1, -1, 0, 1);
    } else {
      gl.bindTexture(gl.TEXTURE_2D, layer.base.tex);
      gl.uniform4f(this.copy.uniforms.u_uvScale.loc, layer.base.iw / layer.base.tw, layer.base.ih / layer.base.th, 0, 0);
    }
    gl.uniform1i(this.copy.uniforms.u_tex.loc, 0);
    gl.bindVertexArray(this.quad);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    let prev = layer.a, next = layer.b;
    for (const fx of layer.effects) {
      for (const f of fx.fbos) {
        if (!fx.targets[f.name]) fx.targets[f.name] = this.target(w / f.scale, h / f.scale);
      }
      for (const pass of fx.passes) {
        const out = pass.target ? fx.targets[pass.target] : next;
        if (!out) continue;
        const prog = pass.prog;
        // Resolve the inputs first: copying the frame buffer for a
        // _rt_FullFrameBuffer input rebinds the framebuffers, so the output
        // may only be bound afterwards (else the pass draws into the copy).
        const resolved = [];
        for (let k = 0; k < 8; k++) {
          const u = prog.uniforms[`g_Texture${k}`];
          let tex = null;
          const bind = pass.binds[k];
          if (bind) tex = bind === 'previous' ? prev : fx.targets[bind] || null;
          else if (k === 0 && !pass.names[0]) tex = prev;
          else if (pass.names[k] && String(pass.names[k]).startsWith('_rt_')) tex = fx.targets[pass.names[k]] || (u ? this.namedRT(pass.names[k]) : null);
          else tex = pass.textures[k];
          resolved[k] = tex;
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, out.fb);
        gl.viewport(0, 0, out.w, out.h);
        gl.useProgram(prog.program);
        for (let k = 0; k < 8; k++) {
          const tex = resolved[k];
          const u = prog.uniforms[`g_Texture${k}`];
          if (u) {
            gl.activeTexture(gl.TEXTURE0 + k);
            gl.bindTexture(gl.TEXTURE_2D, (tex || this.black).tex);
            gl.uniform1i(u.loc, k);
          }
          const r = prog.uniforms[`g_Texture${k}Resolution`];
          if (r && tex) setUniform(gl, r, [tex.tw, tex.th, tex.iw, tex.ih]);
        }
        this.engineUniforms(prog, resolved[0], out.w, out.h, layer);
        // Material values from the annotations.
        for (const [uname, a] of Object.entries(prog.annotations)) {
          const u = prog.uniforms[uname];
          if (!u || uname.startsWith('g_Texture')) continue;
          const key = a.material;
          let v = key != null && key in pass.values ? pass.values[key] : a.default;
          if (v == null) continue;
          setUniform(gl, u, parseVec(v));
        }
        gl.bindVertexArray(this.quad);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        if (!pass.target) {
          [prev, next] = [next, prev];
        }
      }
    }
    return prev;
  }

  namedRT(name) {
    if (name === '_rt_FullFrameBuffer') {
      const gl = this.gl;
      const st = this.sceneTarget;
      if (!this.sceneCopy || this.sceneCopy.w !== st.w || this.sceneCopy.h !== st.h) {
        this.freeTarget(this.sceneCopy);
        this.sceneCopy = this.target(st.w, st.h);
      }
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, st.fb);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.sceneCopy.fb);
      gl.blitFramebuffer(0, 0, st.w, st.h, 0, 0, st.w, st.h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
      return this.sceneCopy;
    }
    return null;
  }

  blend(mode) {
    const gl = this.gl;
    if (mode === 'normal' || mode === 'disabled') {
      gl.disable(gl.BLEND);
      return;
    }
    gl.enable(gl.BLEND);
    if (mode === 'additive') gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE, gl.ZERO, gl.ONE);
    else gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
  }

  drawLayer(layer, tex) {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sceneTarget.fb);
    gl.viewport(0, 0, this.sceneTarget.w, this.sceneTarget.h);
    gl.useProgram(this.layerProg.program);
    let m;
    if (layer.fullscreen) {
      m = mat3(2, 0, 0, 2, 0, 0);
    } else {
      const c = Math.cos(layer.angle), s = Math.sin(layer.angle);
      const w = layer.w * layer.scale[0], h = layer.h * layer.scale[1];
      const model = mat3(c * w, s * w, -s * h, c * h, layer.origin[0], layer.origin[1]);
      m = mul3(this.view(layer.depth), model);
    }
    gl.uniformMatrix3fv(this.layerProg.uniforms.u_m.loc, false, m);
    const b = layer.brightness;
    gl.uniform4f(this.layerProg.uniforms.u_color.loc, layer.color[0] * b, layer.color[1] * b, layer.color[2] * b, layer.alpha);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex.tex);
    gl.uniform1i(this.layerProg.uniforms.u_tex.loc, 0);
    this.blend(layer.fullscreen ? 'normal' : layer.blending === 'normal' ? 'translucent' : layer.blending);
    gl.bindVertexArray(this.quad);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  drawParticles(o) {
    const gl = this.gl;
    const P = this.partProg;
    const c = Math.cos(o.angle), s = Math.sin(o.angle);
    const model = mat3(c * o.scale[0], s * o.scale[0], -s * o.scale[1], c * o.scale[1], o.origin[0], o.origin[1]);
    const m = mul3(this.view(o.depth), model);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sceneTarget.fb);
    gl.viewport(0, 0, this.sceneTarget.w, this.sceneTarget.h);
    gl.useProgram(P.program);
    gl.uniformMatrix3fv(P.uniforms.u_m.loc, false, m);
    gl.bindVertexArray(P.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, P.buf);
    for (const [sys, list] of o.sys.all()) {
      if (!list.length) continue;
      const mat = sys.mat;
      const tex = mat.tex;
      if (/rope/.test(sys.renderer.name || '')) {
        this.drawRope(sys, list, o);
        continue;
      }
      const trail = /trail/.test(sys.renderer.name || '');
      const frames = tex.frames || [];
      const need = list.length * 6 * 8;
      if (P.data.length < need) P.data = new Float32Array(need * 2);
      const d = P.data;
      let i = 0;
      const ov = sys.ov;
      for (const p of list) {
        const pos = p.drawPos || p.pos;
        let rx, ry, ux, uy;
        const size = p.size;
        if (trail) {
          const vl = Math.hypot(p.vel[0], p.vel[1]) || 1;
          const len = Math.max(Number(sys.renderer.minlength) || 0, Math.min(vl * (Number(sys.renderer.length) || 0.05), Number(sys.renderer.maxlength) || 10000));
          ux = (p.vel[0] / vl) * len;
          uy = (p.vel[1] / vl) * len;
          rx = (-p.vel[1] / vl) * size;
          ry = (p.vel[0] / vl) * size;
        } else {
          const r = p.rot[2];
          let ratio = tex.th / tex.tw;
          if (frames.length) ratio = frames[0][4] / frames[0][3];
          rx = Math.cos(r) * size;
          ry = Math.sin(r) * size;
          ux = -Math.sin(r) * size * ratio;
          uy = Math.cos(r) * size * ratio;
        }
        let u0 = 0, v0 = 0, u1 = 1, v1 = 1;
        if (frames.length) {
          const f = frames[Math.min(frames.length - 1, Math.floor(p.frame * frames.length))];
          u0 = f[1] / tex.tw;
          v0 = f[2] / tex.th;
          u1 = (f[1] + f[3]) / tex.tw;
          v1 = (f[2] + f[4]) / tex.th;
        }
        const col = [p.color[0] * ov.color[0] * ov.brightness, p.color[1] * ov.color[1] * ov.brightness, p.color[2] * ov.color[2] * ov.brightness, p.alpha * ov.alpha * o.alpha];
        // corners: (u, v) with v = 0 at the top (+up)
        const corner = (cu, cv) => {
          const ax = (cu - 0.5), ay = (cv - 0.5);
          d[i++] = pos[0] + rx * ax - ux * ay;
          d[i++] = pos[1] + ry * ax - uy * ay;
          d[i++] = u0 + (u1 - u0) * cu;
          d[i++] = v0 + (v1 - v0) * cv;
          d[i++] = col[0];
          d[i++] = col[1];
          d[i++] = col[2];
          d[i++] = col[3];
        };
        corner(0, 0); corner(1, 0); corner(0, 1);
        corner(1, 0); corner(1, 1); corner(0, 1);
      }
      gl.bufferData(gl.ARRAY_BUFFER, d.subarray(0, i), gl.STREAM_DRAW);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, tex.tex);
      gl.uniform1i(P.uniforms.u_tex.loc, 0);
      gl.uniform1f(P.uniforms.u_overbright.loc, mat.overbright);
      gl.uniform1f(P.uniforms.u_fmt.loc, tex.format || 0);
      this.particleRefract(mat);
      gl.drawArrays(gl.TRIANGLES, 0, i / 8);
    }
  }

  render(now) {
    const gl = this.gl;
    const dt = Math.min(0.1, (now - (this.last || now)) / 1000);
    this.last = now;
    this.time = (now - this.t0) / 1000;
    // Parallax follows the mouse with a little delay.
    const k = 1 - Math.exp(-dt / Math.max(0.02, this.parallax.delay));
    this.smoothPointer[0] += (this.pointer[0] - this.smoothPointer[0]) * k;
    this.smoothPointer[1] += (this.pointer[1] - this.smoothPointer[1]) * k;

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sceneTarget.fb);
    gl.viewport(0, 0, this.sceneTarget.w, this.sceneTarget.h);
    gl.clearColor(this.clear[0], this.clear[1], this.clear[2], 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    const ks = this.layerScale();
    for (const o of this.objects) {
      if (o.kind === 'image') {
        // A layer without effects only needs its (cropped) image copied once.
        const still = !o.effects.length && !o.fullscreen;
        const out = still && o.a ? o.a : this.runEffects(o, ks);
        this.drawLayer(o, out);
      } else {
        o.sys.setMouse(this.pointerLocal(o));
        o.sys.update(dt);
        this.drawParticles(o);
      }
    }
    // Present
    this.ripples = (this.ripples || []).filter((r) => now - r.t0 < 700);
    if (this.ripples.length) {
      const W = this.warpProg;
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, this.canvas.width, this.canvas.height);
      this.blend('disabled');
      gl.useProgram(W.program);
      const data = new Float32Array(16);
      this.ripples.slice(-4).forEach((r, k) => data.set([r.x, r.y, (now - r.t0) / 700, 1], k * 4));
      gl.uniform4fv(W.uniforms.u_r.loc, data);
      gl.uniform2f(W.uniforms.u_aspect.loc, this.canvas.width / this.canvas.height, 1);
      gl.uniform4f(W.uniforms.u_uvScale.loc, 1, 1, 0, 0);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.sceneTarget.tex);
      gl.uniform1i(W.uniforms.u_tex.loc, 0);
      gl.bindVertexArray(this.quad);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    } else {
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.sceneTarget.fb);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
      gl.blitFramebuffer(0, 0, this.sceneTarget.w, this.sceneTarget.h, 0, 0, this.canvas.width, this.canvas.height, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    }
    this.lastPointer = [...this.pointer];
    this.onFrame?.();
  }

  /** A gravitational ripple at a screen position (0..1, y down). */
  ripple(x, y) {
    (this.ripples ||= []).push({ x, y: 1 - y, t0: performance.now() });
  }

  start() {
    if (this.running) return;
    this.running = true;
    let lastDraw = 0;
    const loop = (now) => {
      if (!this.running) return;
      this.raf = requestAnimationFrame(loop);
      const fps = this.opts.fps;
      if (now - lastDraw < 1000 / fps - 1.5) return;
      lastDraw = now;
      try {
        this.render(now);
      } catch (e) {
        console.error('[scene]', e);
        this.running = false;
      }
    };
    this.raf = requestAnimationFrame(loop);
  }
  stop() {
    this.running = false;
    cancelAnimationFrame(this.raf);
    this.last = 0;
  }
  destroy() {
    this.stop();
    const ext = this.gl?.getExtension('WEBGL_lose_context');
    ext?.loseContext();
  }
}

function encodePath(p) {
  return p.split('/').map(encodeURIComponent).join('/');
}
