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

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031 + u_seed);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// the blobs' light at `p`, a soft falloff so no edge shows
vec3 glow(vec2 p) {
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
    light = 1.0 - exp(-light);
    vec3 col = 1.0 - (1.0 - base) * (1.0 - light);
    vec2 c = uv - 0.5;
    col *= 1.0 - u_vignette * dot(c, c) * 2.0;
    col += (hash(gl_FragCoord.xy) - 0.5) * u_grain;
    o_color = vec4(clamp(col, 0.0, 1.0), 1.0);
}
