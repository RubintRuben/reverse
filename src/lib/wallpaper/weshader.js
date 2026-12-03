// Wallpaper Engine shaders → WebGL2 (GLSL ES 3.00).
//
// WE ships its effect shaders as GLSL 1.x with HLSL-style helpers (mul, frac,
// saturate, texSample2D…), implicit int→float conversions, a #include system
// and JSON annotations that bind uniforms to material values. This module
// resolves the includes, applies the combos, and rewrites the code so the
// strict ES 3.00 compiler accepts it: every scalar becomes a float (which is
// how WE's shaders actually use them), literals get a decimal point, array
// indices are cast back to int and reserved ES keywords are renamed.

const RESERVED = [
  'sample', 'input', 'output', 'filter', 'active', 'common', 'partition', 'half', 'fixed', 'interface', 'union',
  'enum', 'class', 'template', 'namespace', 'using', 'cast', 'sizeof', 'external', 'long', 'short', 'double',
  'unsigned', 'superp', 'patch', 'resource', 'noperspective', 'goto', 'inline', 'noinline', 'public', 'static',
  'extern', 'typedef', 'this', 'volatile', 'asm', 'precise', 'buffer', 'shared', 'coherent', 'restrict', 'readonly',
  'writeonly', 'atomic_uint', 'subroutine', 'smooth', 'flat', 'centroid', 'invariant',
];

const PRELUDE = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
#define GLSL 1
#define HLSL 0
#define mul(x, y) ((y) * (x))
#define frac fract
#define lerp mix
#define saturate(x) clamp((x), 0.0, 1.0)
#define CAST2(x) (vec2(x))
#define CAST3(x) (vec3(x))
#define CAST4(x) (vec4(x))
#define CAST3X3(x) (mat3(x))
#define texSample2D texture
#define texSample2DLod textureLod
#define texture2D texture
#define texture2DLod textureLod
#define atan2 atan
#define ddx dFdx
#define ddy(x) dFdy(-(x))
#define fmod(x, y) ((x) - (y) * trunc((x) / (y)))
#define log10(x) (log2(x) * 0.30102999566)
#define sampler2DComparison sampler2D
`;

/** Parses the `// {json}` annotation after a declaration. */
function annotation(line) {
  const i = line.indexOf('//');
  if (i < 0) return null;
  const j = line.indexOf('{', i);
  if (j < 0) return null;
  try {
    return JSON.parse(line.slice(j));
  } catch {
    return null;
  }
}

/** Resolves #include "x.h" recursively (each file once). */
async function resolveIncludes(src, fetchText, seen = new Set()) {
  const out = [];
  for (const line of src.split(/\r?\n/)) {
    const m = line.match(/^\s*#include\s+"([^"]+)"/);
    if (m) {
      if (seen.has(m[1])) continue;
      seen.add(m[1]);
      const inc = await fetchText(`shaders/${m[1]}`).catch(() => '');
      out.push(await resolveIncludes(inc, fetchText, seen));
    } else {
      out.push(line);
    }
  }
  return out.join('\n');
}

/**
 * Moves every uniform declaration to the top (once per name). WE does the
 * same: includes such as common_blur.h use g_Texture0 before the shader
 * that includes them declares it.
 */
function hoistUniforms(src) {
  const seen = new Set();
  const decl = [];
  const body = [];
  let depth = 0; // only top-level declarations move (no #if around them)
  for (const line of src.split('\n')) {
    const t = line.trim();
    if (/^#\s*if/.test(t)) depth++;
    else if (/^#\s*endif/.test(t)) depth--;
    const m = depth === 0 && line.match(/^\s*uniform\s+\w+\s+(\w+)\s*(\[\s*\d*\s*\])?\s*;/);
    if (m) {
      if (!seen.has(m[1])) {
        seen.add(m[1]);
        decl.push(line);
      }
      body.push('');
    } else {
      body.push(line);
    }
  }
  return decl.join('\n') + '\n' + body.join('\n');
}

/** Info gathered from a shader's annotations. */
export function scanAnnotations(src) {
  const combos = {};
  const uniforms = {}; // name -> { type, material, default, combo }
  for (const line of src.split('\n')) {
    const c = line.match(/^\s*\/\/\s*\[COMBO\]\s*(\{.*\})/);
    if (c) {
      try {
        const j = JSON.parse(c[1]);
        if (j.combo) combos[j.combo] = j.default ?? 0;
      } catch { /* ignore */ }
      continue;
    }
    const u = line.match(/^\s*uniform\s+(\w+)\s+(\w+)\s*(\[[^\]]*\])?\s*;/);
    if (u) {
      const a = annotation(line) || {};
      uniforms[u[2]] = { type: u[1], array: !!u[3], ...a };
    }
  }
  return { combos, uniforms };
}

/** Makes WE's loosely typed GLSL acceptable to the ES 3.00 compiler. */
function rewrite(code, stage, intMacros = []) {
  const lines = code.split('\n');
  const out = [];
  // Integer macros (combos, `#define FORMAT_RG88 8`) stay ints for #if, but
  // in code they meet floats (all ints become floats here): cast them there.
  const known = new Set(intMacros);
  for (const m of code.matchAll(/^\s*#\s*define\s+(\w+)\s+-?\d+\s*(\/\/.*)?$/gm)) known.add(m[1]);
  const macroRe = known.size ? new RegExp(`\\b(${[...known].join('|')})\\b`, 'g') : null;
  for (let line of lines) {
    const t = line.trim();
    if (/^#\s*(if|ifdef|ifndef|elif|else|endif|extension|version|pragma|undef|error|line)\b/.test(t)) {
      out.push(line);
      continue;
    }
    if (/^#\s*require\b/.test(t)) continue;
    // `#define N 4` is typically tested by #if: keep it an integer.
    if (/^#\s*define\s+\w+\s+-?\d+\s*(\/\/.*)?$/.test(t)) {
      out.push(line);
      continue;
    }
    // Split off a trailing comment so annotations are not mangled.
    let comment = '';
    const ci = line.indexOf('//');
    if (ci >= 0) {
      comment = line.slice(ci);
      line = line.slice(0, ci);
    }
    // Interface keywords.
    if (stage === 'vert') {
      line = line.replace(/\battribute\b/g, 'in').replace(/\bvarying\b/g, 'out');
    } else {
      line = line.replace(/\bvarying\b/g, 'in').replace(/\bgl_FragColor\b/g, '_fragColor');
    }
    // Every integer scalar becomes a float.
    line = line.replace(/\buint\b/g, 'float').replace(/\bint\b/g, 'float').replace(/\b[iu]vec([234])\b/g, 'vec$1');
    line = line.replace(/\bbool\s*\(/g, 'bool(');
    // Reserved words in ES 3.00 that WE shaders use as names.
    for (const w of RESERVED) {
      if (line.includes(w)) line = line.replace(new RegExp(`\\b${w}\\b`, 'g'), `${w}_`);
    }
    if (macroRe && !/^#\s*define\b/.test(t)) line = line.replace(macroRe, 'float($1)');
    // Integer literals → float literals, except array sizes / indices.
    line = line.replace(/\[([^\[\]]*)\]/g, (m, inner) => `[${/^\s*\d+\s*$/.test(inner) ? inner : `int(${inner})`}]`);
    line = line.replace(/(\d*\.\d+|\d+\.\d*|\d+)([eE][+-]?\d+)?/g, (tok, num, exp, at, str) => {
      if (/\w/.test(str[at - 1] || '')) return tok; // part of an identifier (vec4, g_Texture0…)
      if (exp || num.includes('.')) return tok; // already a float
      const before = str.slice(0, at).trimEnd();
      const after = str.slice(at + tok.length).trimStart();
      if (before.endsWith('[') && after.startsWith(']')) return tok; // array size / constant index
      return `${num}.0`;
    });
    // `#define X 3` keeps working (only used in #if); but numbers inside
    // other #define bodies are code, so the replacement above is fine.
    out.push(line + comment);
  }
  return out.join('\n');
}

/**
 * Builds the vertex + fragment source for a WE shader.
 * @param fetchText (path) => Promise<string>, project-relative ("shaders/…")
 * @param name e.g. "effects/waterflow"
 * @param combos combo values from the material / effect pass
 * @param textures which g_TextureN slots are bound (enables their combos)
 */
export async function buildShader(fetchText, name, combos = {}, textures = []) {
  const [vsRaw, fsRaw] = await Promise.all([fetchText(`shaders/${name}.vert`), fetchText(`shaders/${name}.frag`)]);
  const vs = await resolveIncludes(vsRaw, fetchText);
  const fs = await resolveIncludes(fsRaw, fetchText);
  const va = scanAnnotations(vs);
  const fa = scanAnnotations(fs);
  const defines = { ...va.combos, ...fa.combos };
  // Texture-dependent combos, e.g. {"combo":"MASK"} on g_Texture1.
  const uniforms = { ...va.uniforms, ...fa.uniforms };
  for (const [uname, u] of Object.entries(uniforms)) {
    const m = uname.match(/^g_Texture(\d+)$/);
    if (m && u.combo && textures[+m[1]]) defines[u.combo] = 1;
  }
  for (const [k, v] of Object.entries(combos || {})) defines[k] = v;

  const prelude = (stage) => {
    let p = PRELUDE;
    for (const [k, v] of Object.entries(defines)) p += `#define ${k} ${Number(v) | 0}\n`;
    if (stage === 'frag') p += 'out vec4 _fragColor;\n';
    return p;
  };
  // Any identifier tested by #if but never defined is 0 (ANGLE rejects unknowns).
  const undefinedMacros = (src) => {
    const known = new Set(Object.keys(defines));
    for (const m of src.matchAll(/^\s*#\s*define\s+(\w+)/gm)) known.add(m[1]);
    const missing = new Set();
    for (const m of src.matchAll(/^\s*#\s*(?:if|elif)\b(.*)$/gm)) {
      for (const id of m[1].replace(/defined\s*\(?\s*\w+\s*\)?/g, '').matchAll(/\b([A-Za-z_]\w*)\b/g)) {
        if (!known.has(id[1])) missing.add(id[1]);
      }
    }
    return [...missing].map((x) => `#define ${x} 0\n`).join('');
  };
  const vsMissing = undefinedMacros(vs);
  const fsMissing = undefinedMacros(fs);
  const names = (s) => [...s.matchAll(/#define (\w+)/g)].map((m) => m[1]);
  const vsOut = prelude('vert') + vsMissing + rewrite(hoistUniforms(vs), 'vert', [...Object.keys(defines), ...names(vsMissing)]);
  const fsOut = prelude('frag') + fsMissing + rewrite(hoistUniforms(fs), 'frag', [...Object.keys(defines), ...names(fsMissing)]);
  return { vs: vsOut, fs: fsOut, uniforms, defines };
}

const SWZ = ['', 'x', 'xy', 'xyz', 'xyzw'];

/** Index of the bracket matching the one at `open` (or -1). */
function matchParen(s, open) {
  const o = s[open], c = o === '(' ? ')' : ']';
  let d = 0;
  for (let i = open; i < s.length; i++) {
    if (s[i] === o) d++;
    else if (s[i] === c && --d === 0) return i;
  }
  return -1;
}

/** Start of the operand that ends right before `end` (identifier, call, swizzle, (…)). */
function operandStart(s, end) {
  let i = end;
  while (i > 0 && s[i - 1] === ' ') i--;
  for (;;) {
    if (s[i - 1] === ')' || s[i - 1] === ']') {
      let d = 0, j = i - 1;
      for (; j >= 0; j--) {
        if (s[j] === ')' || s[j] === ']') d++;
        else if ((s[j] === '(' || s[j] === '[') && --d === 0) break;
      }
      i = j;
    }
    while (i > 0 && /[\w.]/.test(s[i - 1])) i--;
    if (s[i - 1] === ')' || s[i - 1] === ']') continue;
    return i;
  }
}

/** End (exclusive) of the operand that starts at/after `start`. */
function operandEnd(s, start) {
  let i = start;
  while (s[i] === ' ') i++;
  if (s[i] === '-' || s[i] === '+') i++;
  for (;;) {
    while (i < s.length && /[\w.]/.test(s[i])) i++;
    if (s[i] === '(' || s[i] === '[') {
      const j = matchParen(s, i);
      if (j < 0) return i;
      i = j + 1;
      continue;
    }
    return i;
  }
}

/** Component count of a simple operand, when it can be told (else 0). */
function dimOf(expr, types) {
  const e = expr.trim();
  let m = e.match(/^(?:vec|CAST)([234])\s*\(/);
  if (m && matchParen(e, e.indexOf('(')) === e.length - 1) return +m[1];
  m = e.match(/\.([xyzwrgba]{1,4})$/);
  if (m) return m[1].length;
  m = e.match(/^(\w+)(\[[^\]]*\])?$/);
  return m ? types[m[1]] || 0 : 0;
}

/**
 * HLSL silently truncates vectors (float3 x = tex2D(…); float2 - float3) and
 * takes numbers as conditions; GLSL refuses both. Reads the compiler's
 * errors and patches exactly the lines it names. Returns null if it can't.
 */
function fixFromLog(src, log) {
  const lines = src.split('\n');
  const types = {};
  for (const m of src.matchAll(/\b(float|vec2|vec3|vec4)\s+(\w+)\s*[;=,)[]/g)) types[m[2]] = m[1] === 'float' ? 1 : +m[1][3];
  let changed = false;
  const done = new Set();
  for (const err of log.matchAll(/ERROR:\s*\d+:(\d+):\s*([^\n]*)/g)) {
    const n = +err[1] - 1, msg = err[2];
    let line = lines[n];
    if (line == null) continue;
    const key = `${n}|${msg}`;
    if (done.has(key)) continue;
    done.add(key);
    let m;
    if (/boolean expression expected/.test(msg)) {
      // if (x) / while (x) with a number: compare it with 0.
      const k = line.search(/\b(if|while)\s*\(/);
      if (k < 0) continue;
      const open = line.indexOf('(', k), close = matchParen(line, open);
      if (close < 0) continue;
      const cond = line.slice(open + 1, close);
      if (/^\s*bool\(/.test(cond)) continue;
      line = `${line.slice(0, open + 1)}bool(${cond})${line.slice(close)}`;
    } else if ((m = msg.match(/cannot convert from '(?:\w+ )?(\d)-component vector of float' to '(?:\w+ )?(?:(\d)-component vector of float|float)'/))) {
      // float3 x = <float4>  →  (…).xyz
      const from = +m[1], to = m[2] ? +m[2] : 1;
      if (to >= from) continue;
      const eq = line.search(/[^=!<>+\-*/]=[^=]/);
      const semi = line.lastIndexOf(';');
      if (eq < 0 || semi < eq) continue;
      line = `${line.slice(0, eq + 2)}(${line.slice(eq + 2, semi)}).${SWZ[to]}${line.slice(semi)}`;
    } else if ((m = msg.match(/no operation '([^']+)' exists that takes a left-hand operand of type '[^']*?(\d)-component[^']*' and a right operand of type '[^']*?(\d)-component/))) {
      // float3 - float2 → truncate the bigger side.
      const op = m[1], l = +m[2], r = +m[3];
      let at = -1;
      for (let i = line.indexOf(op); i >= 0; i = line.indexOf(op, i + 1)) {
        const ls = operandStart(line, i), re = operandEnd(line, i + op.length);
        const ld = dimOf(line.slice(ls, i), types), rd = dimOf(line.slice(i + op.length, re), types);
        if ((ld === l || !ld) && (rd === r || !rd) && (ld || rd)) {
          at = i;
          break;
        }
      }
      if (at < 0) continue;
      if (l > r) {
        const ls = operandStart(line, at);
        let e = at;
        while (line[e - 1] === ' ') e--;
        line = `${line.slice(0, ls)}(${line.slice(ls, e)}).${SWZ[r]}${line.slice(e)}`;
      } else {
        const s = at + op.length, re = operandEnd(line, s);
        line = `${line.slice(0, s)}(${line.slice(s, re)}).${SWZ[l]}${line.slice(re)}`;
      }
    } else {
      continue;
    }
    if (line !== lines[n]) {
      lines[n] = line;
      changed = true;
    }
  }
  return changed ? lines.join('\n') : null;
}

export function compileProgram(gl, vs, fs) {
  const make = (type, src) => {
    for (let attempt = 0; ; attempt++) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (gl.getShaderParameter(s, gl.COMPILE_STATUS)) return s;
      const log = gl.getShaderInfoLog(s);
      gl.deleteShader(s);
      const fixed = attempt < 12 ? fixFromLog(src, log) : null;
      if (!fixed) throw new Error(log);
      src = fixed;
    }
  };
  const v = make(gl.VERTEX_SHADER, vs);
  const f = make(gl.FRAGMENT_SHADER, fs);
  const p = gl.createProgram();
  gl.attachShader(p, v);
  gl.attachShader(p, f);
  gl.bindAttribLocation(p, 0, 'a_Position');
  gl.bindAttribLocation(p, 1, 'a_TexCoord');
  gl.linkProgram(p);
  gl.deleteShader(v);
  gl.deleteShader(f);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  // Uniform locations + types.
  const uniforms = {};
  const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < n; i++) {
    const info = gl.getActiveUniform(p, i);
    const name = info.name.replace(/\[0\]$/, '');
    uniforms[name] = { loc: gl.getUniformLocation(p, info.name), type: info.type, size: info.size };
  }
  return { program: p, uniforms };
}

/** Parses "1 0.5 0" / numbers / {value} into an array of floats. */
export function parseVec(v) {
  if (v == null) return null;
  if (typeof v === 'object' && !Array.isArray(v)) v = v.value;
  if (typeof v === 'number') return [v];
  if (typeof v === 'boolean') return [v ? 1 : 0];
  if (Array.isArray(v)) return v.map(Number);
  return String(v).trim().split(/[\s,]+/).map(Number).filter((x) => !Number.isNaN(x));
}

/** Sets a uniform from loose WE values, padding/truncating to its type. */
export function setUniform(gl, u, value) {
  if (!u || value == null) return;
  const a = Array.isArray(value) ? value : [value];
  const need = {
    [gl.FLOAT]: 1, [gl.FLOAT_VEC2]: 2, [gl.FLOAT_VEC3]: 3, [gl.FLOAT_VEC4]: 4,
    [gl.FLOAT_MAT3]: 9, [gl.FLOAT_MAT4]: 16, [gl.BOOL]: 1,
  }[u.type];
  if (!need) return;
  const total = need * (u.size || 1);
  const v = new Float32Array(total);
  for (let i = 0; i < total; i++) v[i] = a[i] ?? (a.length === 1 ? a[0] : 0);
  switch (u.type) {
    case gl.FLOAT: case gl.BOOL: gl.uniform1fv(u.loc, v); break;
    case gl.FLOAT_VEC2: gl.uniform2fv(u.loc, v); break;
    case gl.FLOAT_VEC3: gl.uniform3fv(u.loc, v); break;
    case gl.FLOAT_VEC4: gl.uniform4fv(u.loc, v); break;
    case gl.FLOAT_MAT3: gl.uniformMatrix3fv(u.loc, false, v); break;
    case gl.FLOAT_MAT4: gl.uniformMatrix4fv(u.loc, false, v); break;
  }
}
