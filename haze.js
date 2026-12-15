// The launcher's haze (src/app/haze.rs and haze.glsl) behind the page.
// img/haze.webp is the backdrop blurred as the app blurs it (top half), and
// where the palms are (bottom half). Without WebGL2 the plain sky stays.
(() => {
  const canvas = document.getElementById("haze");
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
  if (!gl) return;

  const vertex = `#version 300 es
out vec2 v_uv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  v_uv = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;
  const fragment = `#version 300 es
precision highp float;
in vec2 v_uv;
out vec4 o_color;
uniform sampler2D u_picture;
uniform vec4 u_uv;
uniform float u_aspect, u_seed, u_time;
uniform vec4 u_blob[6];
uniform vec3 u_color[6];

float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031 + u_seed);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float vnoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  float a = fract(sin(dot(i, vec2(127.1, 311.7))) * 43758.5453);
  float b = fract(sin(dot(i + vec2(1.0, 0.0), vec2(127.1, 311.7))) * 43758.5453);
  float c = fract(sin(dot(i + vec2(0.0, 1.0), vec2(127.1, 311.7))) * 43758.5453);
  float d = fract(sin(dot(i + vec2(1.0, 1.0), vec2(127.1, 311.7))) * 43758.5453);
  return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
float mist(vec2 p) {
  float t = u_time * 0.02;
  return 0.6 * vnoise(p * 2.2 + vec2(t, -t * 0.7)) + 0.4 * vnoise(p * 4.7 - vec2(t * 1.3, t * 0.4));
}
vec3 glow(vec2 p) {
  float t = u_time * 0.05;
  p += 0.06 * vec2(
    sin(p.y * 4.0 + t * 1.3) + sin(p.x * 2.3 - t),
    cos(p.x * 3.6 - t * 1.1) + sin(p.y * 2.9 + t * 0.7)) * 0.5;
  vec3 sum = vec3(0.0);
  for (int i = 0; i < 6; i++) {
    vec2 d = (p - u_blob[i].xy) * vec2(u_aspect, 1.0);
    float k = dot(d, d) / (u_blob[i].z * u_blob[i].z);
    sum += u_color[i] * (u_blob[i].w / (1.0 + k * k));
  }
  return sum;
}
// the picture is the top half of the texture, the palms the bottom half
vec2 at(vec2 uv, float shift) {
  vec2 p = clamp(mix(u_uv.xy, u_uv.zw, uv + vec2(shift, 0.0)), vec2(0.002, 0.003), vec2(0.998, 0.997));
  return p * vec2(1.0, 0.5);
}
void main() {
  vec2 uv = v_uv;
  vec3 base = vec3(
    texture(u_picture, at(uv, 0.004)).r,
    texture(u_picture, at(uv, 0.0)).g,
    texture(u_picture, at(uv, -0.004)).b);
  base = pow(base, vec3(3.2)) * 0.95;
  vec3 light = vec3(
    glow(uv + vec2(0.004, 0.0)).r,
    glow(uv).g,
    glow(uv - vec2(0.004, 0.0)).b);
  float detail = texture(u_picture, at(uv, 0.0) + vec2(0.0, 0.5)).r;
  light *= mix(1.0, clamp(detail * 2.0, 0.0, 1.0), 0.85);
  light += vec3(0.85, 0.45, 1.0) * (0.16 * mist(uv * vec2(u_aspect, 1.0)));
  light = 1.0 - exp(-light);
  vec3 col = 1.0 - (1.0 - base) * (1.0 - light);
  vec2 c = uv - 0.5;
  col *= 1.0 - 0.55 * dot(c, c) * 2.0;
  col += (hash(gl_FragCoord.xy) - 0.5) * 0.035;
  o_color = vec4(clamp(col, 0.0, 1.0), 1.0);
}`;

  const program = gl.createProgram();
  for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return;
  gl.useProgram(program);
  const u = name => gl.getUniformLocation(program, name);

  // home, sway, period, phase, radius, strength, colour: haze.rs
  const magenta = [1, .16, .72], pink = [1, .3, .55], violet = [.55, .22, 1], blue = [.05, .2, 1], peach = [1, .55, .3];
  const blobs = [
    [.2, .14, .24, .15, 47, 61, 0, .55, .53, magenta],
    [.35, .78, .27, .18, 53, 41, 2, .55, .8, blue],
    [.55, .45, .3, .24, 67, 43, 4.1, .6, .4, violet],
    [.88, .12, .15, .18, 59, 71, 1.2, .45, .37, pink],
    [.8, .72, .18, .12, 73, 57, 5.3, .4, .31, peach],
    [.85, .5, .15, .27, 49, 79, 3.3, .4, .28, blue],
  ];
  gl.uniform3fv(u("u_color"), blobs.flatMap(b => b[9]));
  const places = new Float32Array(24);

  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let clock = 0, last = 0;

  function draw(moving) {
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      gl.viewport(0, 0, w, h);
    }
    blobs.forEach(([x, y, sx, sy, px, py, phase, radius, strength], i) => {
      const t = 2 * Math.PI * clock;
      places.set([x + sx * Math.sin(t / px + phase), y + sy * Math.cos(t / py + phase * 1.7), radius, strength], i * 4);
    });
    // cover the window, keeping the palms in the bottom right corner
    const scale = Math.max(w / 1672, h / 941);
    gl.uniform4f(u("u_uv"), 1 - w / (1672 * scale), 1 - h / (941 * scale), 1, 1);
    gl.uniform1f(u("u_aspect"), w / h);
    gl.uniform4fv(u("u_blob"), places);
    gl.uniform1f(u("u_time"), clock);
    gl.uniform1f(u("u_seed"), moving ? Math.floor(clock * 30) % 97 * 0.0173 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function frame(now) {
    if (still.matches) return draw(false);
    requestAnimationFrame(frame);
    if (now - last < 32) return; // 30 frames a second, as in the app
    if (last) clock += Math.min((now - last) / 1000, .25) * 2.4;
    last = now;
    draw(true);
  }

  const picture = new Image();
  picture.onload = () => {
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, picture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    canvas.hidden = false;
    requestAnimationFrame(frame);
    addEventListener("resize", () => still.matches && draw(false));
    still.addEventListener("change", () => { last = 0; requestAnimationFrame(frame); });
  };
  picture.src = "img/haze.webp";
})();
