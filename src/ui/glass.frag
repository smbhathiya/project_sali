#version 330
// The panel as one large drop of the same liquid glass as the pill: a soft tail that flows
// toward the companion, a bright rim, and slow colour moving under the surface.
precision highp float;

in vec2 uv;
out vec4 color;

uniform vec2 half_win;  // half the window, in points
uniform vec2 body;      // half the glass body, in points
uniform vec4 tail;      // from inside the body (xy) to the tip (zw)
uniform float has_tail;
uniform float px_size;  // one screen pixel, in points
uniform float time;
uniform float dark;
uniform float worry;    // 0 calm .. 1 strained

float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float shape(vec2 p) {
    vec2 q = abs(p) - (body - 26.0);
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 26.0;
    if (has_tail > 0.5) {
        vec2 ab = tail.zw - tail.xy;
        float t = clamp(dot(p - tail.xy, ab) / dot(ab, ab), 0.0, 1.0);
        float drop = length(p - tail.xy - ab * t) - mix(13.0, 2.0 + 0.5 * sin(time * 1.9), t);
        d = smin(d, drop, 12.0);
    }
    return d;
}

float blob(vec2 p, vec2 at, float size) {
    vec2 v = (p - at) / size;
    return exp(-dot(v, v));
}

void main() {
    vec2 p = vec2(uv.x, -uv.y) * half_win;
    float d = shape(p);
    float alpha = 1.0 - smoothstep(-px_size * 0.75, px_size * 0.75, d);
    float shadow = exp(-max(d, 0.0) * 0.30) * mix(0.16, 0.34, dark);
    // Fade out before the window's edge, or the shadow would end in a hard line.
    vec2 edge = half_win - abs(p);
    shadow *= smoothstep(0.0, 9.0, min(edge.x, edge.y));

    vec3 cyan = mix(vec3(0.24, 0.78, 0.96), vec3(0.98, 0.66, 0.30), worry);
    vec3 mint = mix(vec3(0.36, 0.92, 0.72), vec3(0.98, 0.48, 0.40), worry);
    vec3 iris = mix(vec3(0.58, 0.50, 0.98), vec3(0.92, 0.38, 0.55), worry);

    // Slow colour, bent a little so the patches look poured instead of round.
    float t = time * 0.22;
    vec2 w = p + 26.0 * vec2(sin(p.y * 0.014 + t * 1.7), cos(p.x * 0.017 - t * 1.3));
    float a = blob(w, body * vec2(-0.75 + 0.22 * sin(t), -0.86 + 0.10 * cos(t * 1.3)), 185.0);
    float b = blob(w, body * vec2(0.85 + 0.15 * cos(t * 0.8), -0.25 + 0.30 * sin(t * 0.9)), 165.0);
    float c = blob(w, body * vec2(-0.35 + 0.45 * sin(t * 0.7 + 2.0), 0.90), 190.0);

    vec3 base = mix(vec3(0.945, 0.965, 0.985), vec3(0.050, 0.060, 0.088), dark);
    float strength = mix(0.34, 0.27, dark);
    vec3 col = base;
    col = mix(col, cyan, a * strength);
    col = mix(col, iris, b * strength * 0.85);
    col = mix(col, mint, c * strength * 0.80);

    // The curved rim, lit from the top left like the pill.
    float e = 0.8;
    vec2 grad = vec2(shape(p + vec2(e, 0.0)) - shape(p - vec2(e, 0.0)),
                     shape(p + vec2(0.0, e)) - shape(p - vec2(0.0, e))) / (2.0 * e);
    float rim = clamp(1.0 + d / 10.0, 0.0, 1.0);
    vec2 n = grad * rim * 0.9;
    vec3 normal = vec3(n, sqrt(max(1.0 - dot(n, n), 0.06)));
    float shine = pow(max(dot(normal, normalize(vec3(-0.42, -0.66, 0.62))), 0.0), 14.0) * rim;
    float bounce = pow(max(dot(normal, normalize(vec3(0.5, 0.6, 0.62))), 0.0), 12.0) * rim;
    float bend = pow(1.0 - normal.z, 2.0);
    vec3 glow = mix(cyan, iris, 0.5 + 0.5 * sin(p.x * 0.008 + p.y * 0.006 + t * 2.0));
    col += vec3(1.0) * shine * mix(0.30, 0.34, dark);
    col += glow * bounce * mix(0.05, 0.30, dark);
    col = mix(col, glow, bend * mix(0.50, 0.55, dark));

    color = vec4(col * alpha, alpha) + vec4(0.0, 0.0, 0.0, shadow * (1.0 - alpha));
}
