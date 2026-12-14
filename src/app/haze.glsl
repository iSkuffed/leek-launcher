// The haze behind the pages: the blurred picture, large coloured blobs added
// to it with screen blending, chromatic fringing and a little film grain.
// One triangle covers the viewport; every colour is computed in the
// framebuffer's own (gamma) space, as egui does.
#define BLOBS 6

uniform sampler2D u_picture;
uniform vec4 u_uv;            // the picture's visible part: min.xy, max.xy
uniform float u_aspect;       // viewport width / height
uniform vec4 u_blob[BLOBS];   // x, y (0..1), radius (of the height), strength
uniform vec3 u_color[BLOBS];
uniform float u_contrast;
uniform float u_palms;        // how much the palms keep the haze off
uniform float u_dim;          // how much of the picture's light is kept
uniform float u_fringe;       // red/blue split, in picture widths
uniform float u_grain;        // grain amplitude
uniform float u_seed;         // changes ~30 times a second while animating
uniform float u_vignette;
uniform float u_time;         // seconds of motion, already sped up
uniform float u_warp;         // how far the shapes bend
uniform float u_mist;         // drifting mist brightness
uniform vec3 u_mist_color;

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031 + u_seed);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// smooth value noise, for the mist and the bending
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
    return 0.6 * vnoise(p * 2.2 + vec2(t, -t * 0.7))
         + 0.4 * vnoise(p * 4.7 - vec2(t * 1.3, t * 0.4));
}

// the blobs' light at `p`, a soft falloff so no edge shows
vec3 glow(vec2 p) {
    // bend the space a little so the blobs ripple and smear, not just slide
    float t = u_time * 0.05;
    p += u_warp * vec2(
        sin(p.y * 4.0 + t * 1.3) + sin(p.x * 2.3 - t),
        cos(p.x * 3.6 - t * 1.1) + sin(p.y * 2.9 + t * 0.7)) * 0.5;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < BLOBS; i++) {
        vec2 d = (p - u_blob[i].xy) * vec2(u_aspect, 1.0);
        float k = dot(d, d) / (u_blob[i].z * u_blob[i].z);
        sum += u_color[i] * (u_blob[i].w / (1.0 + k * k));
    }
    return sum;
}

vec4 pick(vec2 uv, float shift) {
    return texture(u_picture, mix(u_uv.xy, u_uv.zw, uv + vec2(shift, 0.0)));
}

vec3 fetch(vec2 uv, float shift) {
    return pick(uv, shift).rgb;
}

void main() {
    vec2 uv = v_uv;
    vec3 base = vec3(
        fetch(uv, u_fringe).r,
        fetch(uv, 0.0).g,
        fetch(uv, -u_fringe).b);
    base = pow(base, vec3(u_contrast)) * u_dim;
    // the bloom is split too, so its edges go pink on one side and blue on the other
    vec3 light = vec3(
        glow(uv + vec2(u_fringe, 0.0)).r,
        glow(uv).g,
        glow(uv - vec2(u_fringe, 0.0)).b);
    // the alpha is 0.5 on bare sky and lower on a palm
    light *= mix(1.0, clamp(pick(uv, 0.0).a * 2.0, 0.0, 1.0), u_palms);
    light += u_mist_color * (u_mist * mist(uv * vec2(u_aspect, 1.0)));
    light = 1.0 - exp(-light);
    vec3 col = 1.0 - (1.0 - base) * (1.0 - light);
    vec2 c = uv - 0.5;
    col *= 1.0 - u_vignette * dot(c, c) * 2.0;
    col += (hash(gl_FragCoord.xy) - 0.5) * u_grain;
    o_color = vec4(clamp(col, 0.0, 1.0), 1.0);
}
