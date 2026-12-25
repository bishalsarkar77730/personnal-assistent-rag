const REST_AFTER = 14000;
const WAVE = 32;
const WAVE_STEP = 0.028;

const LOOKS = {
  idle: { gyro: 0, scan: 0, inward: 0, swirl: 0.1, stir: 0.55, heat: 0.0, fps: 30 },
  listening: { gyro: 0, scan: 0, inward: 1, swirl: -0.16, stir: 0.9, heat: 0.15, fps: 60 },
  thinking: { gyro: 1, scan: 0, inward: 0, swirl: 0.75, stir: 1.5, heat: 0.25, fps: 60 },
  searching: { gyro: 0, scan: 1, inward: 0, swirl: 0.3, stir: 1.0, heat: 0.1, fps: 60 },
  speaking: { gyro: 0, scan: 0, inward: 0, swirl: 0.22, stir: 1.15, heat: 0.45, fps: 60 },
};

const POINTS = `
precision highp float;
attribute vec4 a;
uniform float time, turn, level, gyro, scan, inward, heat, grow, size, density;
uniform float wave[${WAVE}];
varying vec3 ink;
varying float strength;

float heard(float at) {
  float spot = clamp(at, 0.0, 1.0) * ${(WAVE - 1).toFixed(1)};
  float found = 0.0;
  float share = 0.0;
  for (int i = 0; i < ${WAVE}; i++) {
    float w = exp(-(float(i) - spot) * (float(i) - spot) * 0.22);
    found += wave[i] * w;
    share += w;
  }
  return found / share;
}

mat2 rot(float r) { float s = sin(r), c = cos(r); return mat2(c, -s, s, c); }

float folds(vec3 n) {
  float p = sin(3.1 * n.x + time * 0.9 + 1.7 * sin(2.3 * n.y + time * 0.6));
  float q = cos(2.6 * n.z - time * 0.7 + 1.4 * sin(2.9 * n.x - time * 0.5));
  float r = sin(4.2 * n.y + time * 0.8 + 1.2 * cos(2.2 * n.z + time * 0.4));
  return p * q * 0.7 + r * 0.35;
}

void main() {
  float angle = a.x * 6.2831853;
  vec3 p;
  float shine;
  vec3 deep = vec3(0.07, 0.22, 1.0);
  vec3 blue = vec3(0.16, 0.46, 1.0);
  vec3 cyan = vec3(0.36, 0.86, 1.0);
  vec3 white = vec3(0.86, 0.96, 1.0);
  vec3 amber = vec3(1.0, 0.62, 0.28);

  if (a.z < 0.5) {
    float y = 1.0 - 2.0 * a.y;
    float ring = sqrt(max(0.0, 1.0 - y * y));
    vec3 n = vec3(cos(angle) * ring, y, sin(angle) * ring);
    n.xz = rot(turn * 1.6 + y * 0.9) * n.xz;
    float f = folds(n);
    float body = 0.27 * (1.0 + 0.24 * f) + level * (0.05 + 0.07 * abs(f));
    p = n * body;
    shine = 0.20 + 0.22 * smoothstep(-0.4, 0.9, f) + level * 0.25;
    ink = mix(mix(deep, cyan, smoothstep(-0.6, 0.8, f)), white, smoothstep(0.35, 1.0, f) * 0.7);
    ink = mix(ink, amber, heat * smoothstep(0.1, -0.7, f) * (0.35 + level));
  } else {
    float lane = a.y;
    float r = mix(0.44, 0.93, lane);
    float swing = angle + turn * (1.5 - lane * 0.8) + 1.9 * log(r + 0.4);
    float arms = 0.5 + 0.5 * sin(swing * 2.0 - lane * 7.0 + turn * 2.0);
    float sound = heard(mix(lane, 1.0 - lane, inward));
    float lift = 0.022 * sin(swing * 3.0 + time * 0.9 + lane * 9.0) + 0.016 * sin(swing * 5.0 - time * 1.3);
    lift += sound * 0.085 * sin(lane * 15.0 + 0.8 * sin(swing * 2.0) + (inward * 2.0 - 1.0) * time * 6.0);
    vec3 flat_ring = vec3(cos(swing) * r, lift, sin(swing) * r);

    float band = (a.z - 1.0) * 4.0;
    float own = angle + turn * (2.6 - band * 1.5) + band;
    float wide = 0.48 + band * 0.15 + 0.012 * sin(lane * 9.0 + own * 3.0);
    vec3 loop_ring = vec3(cos(own) * wide, (lane - 0.5) * 0.17 + 0.02 * sin(own * 4.0 + time * 2.0), sin(own) * wide);
    loop_ring.xy = rot(band * 1.1 + time * 0.35 * (1.0 - band)) * loop_ring.xy;
    loop_ring.yz = rot(band * 0.9 - time * 0.28) * loop_ring.yz;
    p = mix(flat_ring, loop_ring, gyro);

    float edge = smoothstep(0.0, 0.10, lane) * (1.0 - smoothstep(0.62, 1.0, lane));
    shine = mix(edge * (0.16 + 0.50 * arms * arms), (0.16 + 0.60 * pow(0.5 + 0.5 * sin(own - time * 1.5), 3.0)) * (0.35 + 0.65 * sin(lane * 3.14159)), gyro);
    float crest = 0.5 + 0.5 * sin(lane * 15.0 + 0.8 * sin(swing * 2.0) + (inward * 2.0 - 1.0) * time * 6.0);
    shine += sound * (0.12 + 0.55 * crest * crest) * edge * (1.0 - gyro);
    ink = mix(mix(cyan, deep, smoothstep(0.0, 0.75, lane)), white, clamp(sound * crest * 0.75 + (1.0 - smoothstep(0.0, 0.16, lane)) * 0.4, 0.0, 0.8));
    ink = mix(ink, amber, heat * smoothstep(0.25, 0.9, sound * crest * (0.6 + arms)));
    float beam = pow(0.5 + 0.5 * cos(swing - time * 2.6), 16.0);
    shine = mix(shine, shine * 0.55 + beam * 0.85 * edge, scan);
    ink = mix(ink, white, scan * beam * 0.6);
  }

  vec3 far = p * (2.4 + a.w * 2.0) + vec3(sin(a.w * 91.0), cos(a.w * 57.0), sin(a.w * 33.0)) * 0.5;
  float come = smoothstep(a.w * 0.45, 0.55 + a.w * 0.45, grow);
  p = mix(far, p, come);
  shine *= come;

  p.yz = rot(-0.50 + 0.05 * sin(time * 0.31)) * p.yz;
  p.xy = rot(0.36 + 0.04 * sin(time * 0.23)) * p.xy;
  float near = 1.0 / (1.0 - p.z * 0.34);
  float facing = smoothstep(-0.6, 0.6, p.z);
  if (a.z > 0.5 && p.z < 0.0) shine *= mix(0.12, 1.0, smoothstep(0.22, 0.34, length(p.xy)));
  if (a.z < 0.5) shine *= mix(0.45, 1.0, smoothstep(-0.2, 0.25, p.z));

  gl_Position = vec4(p.xy * near * 0.98, 0.0, 1.0);
  gl_PointSize = max(1.0, size * (0.0052 + 0.0036 * facing) * near * (0.8 + a.w * 0.5) * density);
  strength = shine * mix(0.45, 1.0, facing);
}`;

const POINT_INK = `
precision mediump float;
varying vec3 ink;
varying float strength;
void main() {
  float d = length(gl_PointCoord - 0.5) * 2.0;
  float soft = 1.0 - smoothstep(0.25, 1.0, d);
  float light = soft * strength;
  gl_FragColor = vec4(ink * light, light * 0.7);
}`;

const HAZE = `
attribute vec2 corner;
varying vec2 at;
void main() { at = corner; gl_Position = vec4(corner, 0.0, 1.0); }`;

const HAZE_INK = `
precision mediump float;
varying vec2 at;
uniform float level, heat, grow;
void main() {
  float d = length(at);
  float edge = 1.0 - smoothstep(0.55, 1.0, d);
  float core = exp(-d * d * 26.0) * (0.30 + level * 0.5);
  float air = exp(-d * d * 5.0) * (0.13 + level * 0.12);
  vec3 ink = mix(vec3(0.55, 0.86, 1.0), vec3(1.0, 0.80, 0.58), heat * 0.55) * core + vec3(0.08, 0.28, 1.0) * air;
  float dither = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) / 255.0;
  gl_FragColor = vec4(ink * edge * grow + dither * edge, (core + air) * edge * grow * 0.8);
}`;

function program(gl, vertex, fragment) {
  const made = gl.createProgram();
  for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(made, shader);
  }
  gl.linkProgram(made);
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(made) || "shader failed");
  const places = {};
  return { made, at: (name) => (places[name] ??= gl.getUniformLocation(made, name)) };
}

function seeds(count) {
  const star = Math.round(count * 0.42);
  const data = new Float32Array(count * 4);
  const rows = Math.round(Math.sqrt(star / 2));
  const lanes = Math.round(Math.sqrt((count - star) / 7));
  for (let i = 0; i < count; i += 1) {
    const chance = Math.abs(Math.sin(i * 127.1 + 11.7) * 43758.5453) % 1;
    if (i < star) {
      const row = i % rows;
      data.set([(Math.floor(i / rows) + (row % 2) * 0.5) / Math.ceil(star / rows), (row + 0.5) / rows, 0, chance], i * 4);
    } else {
      const n = i - star;
      const lane = n % lanes;
      data.set([(Math.floor(n / lanes) + lane * 0.618) / Math.ceil((count - star) / lanes), (lane + 0.5) / lanes, 1 + (lane % 3) / 4, chance], i * 4);
    }
  }
  return data;
}

function build(canvas, count) {
  const gl = canvas.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: "low-power" });
  if (!gl) return null;
  const points = program(gl, POINTS, POINT_INK);
  const haze = program(gl, HAZE, HAZE_INK);
  const cloud = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, cloud);
  gl.bufferData(gl.ARRAY_BUFFER, seeds(count), gl.STATIC_DRAW);
  const sheet = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, sheet);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE);
  return { gl, points, haze, cloud, sheet };
}

export function createCore(canvas, options = {}) {
  const count = options.points ?? 13000;
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const now = { gyro: 0, scan: 0, inward: 0, swirl: 0.1, stir: 0.55, heat: 0 };
  const wave = new Float32Array(WAVE);
  let kit = null;
  let state = "idle";
  let paused = false;
  let level = 0;
  let heard = 0;
  let time = 8;
  let turn = 0;
  let grow = options.assemble && !still.matches ? 0 : 1;
  let shifted = 0;
  let last = 0;
  let frame = 0;
  let touched = 0;

  function prepare() {
    try {
      kit = build(canvas, count);
    } catch (error) {
      console.error(error.message);
      kit = null;
    }
    canvas.toggleAttribute("data-flat", !kit);
  }

  function fit() {
    const pixels = Math.round(canvas.clientWidth * Math.min(devicePixelRatio || 1, 2));
    if (pixels && canvas.width !== pixels) {
      canvas.width = pixels;
      canvas.height = pixels;
    }
  }

  function advance(dt) {
    const look = LOOKS[state];
    const ease = 1 - Math.exp(-dt * 4);
    for (const key of Object.keys(now)) now[key] += (look[key] - now[key]) * ease;
    const target = state === "speaking" || state === "listening" ? level : 0;
    heard += (target - heard) * (1 - Math.exp(-dt * (target > heard ? 24 : 8)));
    time += dt * now.stir;
    turn += dt * now.swirl;
    grow = Math.min(1, grow + dt / 1.5);
    shifted += dt;
    while (shifted >= WAVE_STEP) {
      shifted -= WAVE_STEP;
      wave.copyWithin(1, 0);
      wave[0] = heard;
    }
  }

  function draw() {
    if (!kit || !canvas.width) return;
    const { gl, points, haze, cloud, sheet } = kit;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(haze.made);
    gl.bindBuffer(gl.ARRAY_BUFFER, sheet);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.uniform1f(haze.at("level"), heard);
    gl.uniform1f(haze.at("heat"), now.heat);
    gl.uniform1f(haze.at("grow"), grow);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.useProgram(points.made);
    gl.bindBuffer(gl.ARRAY_BUFFER, cloud);
    gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
    const values = { time, turn, level: heard, gyro: now.gyro, scan: now.scan, inward: now.inward, heat: now.heat, grow, size: canvas.width, density: options.density ?? 1 };
    for (const [name, value] of Object.entries(values)) gl.uniform1f(points.at(name), value);
    gl.uniform1fv(points.at("wave[0]"), wave);
    gl.drawArrays(gl.POINTS, 0, count);
  }

  function tick(at) {
    frame = 0;
    if (paused || document.hidden || !canvas.isConnected || !canvas.clientWidth) return;
    const gap = at - last;
    if (gap >= 1000 / LOOKS[state].fps - 3) {
      last = at;
      advance(Math.min(gap / 1000, 0.05));
      draw();
    }
    if (state !== "idle" || at - touched < REST_AFTER) frame = requestAnimationFrame(tick);
  }

  function wake() {
    touched = performance.now();
    if (paused || document.hidden || !kit) return;
    fit();
    if (still.matches) draw();
    else if (!frame) {
      last = touched - 16;
      frame = requestAnimationFrame(tick);
    }
  }

  canvas.addEventListener("webglcontextlost", (event) => {
    event.preventDefault();
    cancelAnimationFrame(frame);
    frame = 0;
    kit = null;
  });
  canvas.addEventListener("webglcontextrestored", () => {
    prepare();
    wake();
  });
  prepare();
  new ResizeObserver(wake).observe(canvas);
  document.addEventListener("visibilitychange", wake);
  still.addEventListener("change", wake);
  for (const kind of ["pointermove", "keydown"]) addEventListener(kind, wake, { passive: true });
  wake();

  return {
    state(next) {
      const wanted = LOOKS[next] ? next : "idle";
      if (wanted === state) return;
      state = wanted;
      wake();
    },
    level(value) {
      level = Math.max(0, Math.min(1, value / 100));
    },
    pause(on) {
      paused = on;
      if (on) {
        cancelAnimationFrame(frame);
        frame = 0;
      } else wake();
    },
    moving: () => frame !== 0,
  };
}
