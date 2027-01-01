#version 330
// Fluid interactive Liquid-Glass Pill (Dynamic Island / living ferrofluid AI capsule).
// Single-pass analytical SDF metaballs with refractive Fresnel glass rim, magnetic cursor
// meniscus bulge, click shockwave ripples, and orbiting iridescent liquid-aurora droplets.
precision highp float;

in vec2 uv;                 // -1..1 across the window
out vec4 color;

uniform vec2 half_win;      // half window size in egui points (e.g. 140 x 48)
uniform float px_size;      // 1 physical screen pixel in egui points
uniform vec2 pill_half;     // current spring-animated half-size of the capsule (points)
uniform vec2 offset;        // viscoelastic tether / jelly center offset (points)
uniform vec2 skew_vel;      // drag velocity shear / liquid stretch
uniform vec2 cursor;        // cursor position relative to window center (points)
uniform float cursor_pull;  // 0..1 magnetic meniscus attraction to cursor
uniform float ripple;       // 0..1 click / bounce shockwave progress
uniform float ripple_amp;   // shockwave strength
uniform float time;
uniform float hover;        // 0..1 hover state
uniform float talk;         // 0..1 voice waveform energy
uniform float think;        // 0..1 orbiting vortex energy
uniform float ask;          // 0..1 approval beacon pulse
uniform float worry;        // 0..1 PC load (cool cyan-mint -> amber -> coral)

// Polynomial smooth minimum for organic liquid surface-tension merging.
float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / max(k, 0.0001);
    return min(a, b) - h * h * k * 0.25;
}

float sd_capsule_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - (b - vec2(r));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

// Signed distance to the outer morphing liquid-glass pill.
float pill_sdf(vec2 p) {
    vec2 q = p - offset;
    // Viscoelastic shear & breathing wave along the liquid boundary
    q.x -= skew_vel.x * 0.012 * (1.0 - clamp(abs(q.y) / 28.0, 0.0, 1.0));
    q.y -= skew_vel.y * 0.010 * (1.0 - clamp(abs(q.x) / 90.0, 0.0, 1.0));

    float breathe = sin(time * 1.9) * 0.55;
    float wave = sin(q.x * 0.095 - time * 3.4) * (0.35 + talk * 1.65 + hover * 0.45)
               + cos(q.x * 0.17 + time * 5.2) * (talk * 1.15);
    vec2 h = pill_half + vec2(breathe, -breathe * 0.35 + wave * 0.32);
    float radius = min(h.y, h.x);
    float d = sd_capsule_box(q, h, radius);

    // Click / bounce radial shockwave ripple travelling outward through the liquid surface
    if (ripple_amp > 0.005) {
        float ring = length(q * vec2(0.55, 1.0)) - ripple * 88.0;
        d += sin(ring * 0.32) * exp(-abs(ring) * 0.075) * ripple_amp * 2.6;
    }

    // Magnetic ferrofluid meniscus bulge reaching smoothly toward the mouse cursor!
    if (cursor_pull > 0.005) {
        float blob_r = mix(6.0, 14.5, cursor_pull);
        vec2 target = mix(offset, cursor, 0.72);
        // Clamp attractor near pill perimeter so it stretches like viscous surface tension
        vec2 delta = target - offset;
        vec2 lim = pill_half + vec2(16.0, 13.0);
        target = offset + clamp(delta, -lim, lim);
        float d_blob = length(p - target) - blob_r;
        d = smin(d, d_blob, 15.0 * cursor_pull + 3.0);
    }
    return d;
}

// Signed distance to the living iridescent liquid-aurora metaballs inside the pill.
float core_sdf(vec2 p, out vec3 aurora) {
    vec2 q = p - offset;
    // Left-anchored orb cluster when compact, spreading into a fluid acoustic ribbon when active
    float spread = mix(0.36, 0.62, max(hover, max(talk, think)));
    float cx = -pill_half.x * (0.52 - 0.18 * max(talk, think));

    float speed = 1.6 + think * 2.8 + worry * 1.6;
    float t = time * speed;

    vec2 b1 = vec2(cx + cos(t) * 8.5 * spread, sin(t * 1.3) * 4.2);
    vec2 b2 = vec2(cx + cos(t * 0.85 + 2.1) * 12.0 * spread, sin(t * 1.1 + 1.7) * 4.8);
    vec2 b3 = vec2(cx + sin(t * 1.2 + 4.2) * 10.0 * spread, cos(t * 0.95 + 3.1) * 3.8);

    float r_base = 6.2 + hover * 1.1 + ask * (1.2 + sin(time * 7.0) * 0.9);
    float d1 = length(q - b1) - r_base;
    float d2 = length(q - b2) - (r_base * 0.82);
    float d3 = length(q - b3) - (r_base * 0.74);
    float d = smin(smin(d1, d2, 8.5), d3, 8.0);

    // Fluid acoustic wave ribbon running across the capsule
    float ribbon_half = pill_half.x * mix(0.46, 0.74, max(hover, max(talk, think)));
    float rx = clamp(q.x - 6.0, -ribbon_half, ribbon_half);
    float env = 1.0 - pow(abs(rx) / max(ribbon_half, 1.0), 2.0);
    float wy = (sin(q.x * 0.14 - time * (2.8 + talk * 6.0)) * (1.6 + talk * 4.8 + think * 2.2)
             + sin(q.x * 0.27 + time * 7.5) * (talk * 2.6)) * env;
    float thick = (1.5 + hover * 0.5 + talk * 1.6 + think * 0.8) * env;
    float d_rib = length(vec2(q.x - 6.0 - rx, q.y - wy)) - thick;
    d = smin(d, d_rib, 6.5);

    // Cursor proximity pulls a glowing liquid tendril inside the glass too
    if (cursor_pull > 0.02) {
        vec2 c_in = clamp(cursor - offset, -pill_half + vec2(8.0), pill_half - vec2(8.0));
        float d_cur = length(q - c_in) - 4.8 * cursor_pull;
        d = smin(d, d_cur, 11.0);
    }

    // Palette shifts smoothly with PC load (calm sapphire/mint -> busy amber -> strained coral)
    vec3 calm_a = vec3(0.24, 0.78, 0.96);   // liquid cyan-sapphire
    vec3 calm_b = vec3(0.36, 0.92, 0.72);   // mint aurora
    vec3 calm_c = vec3(0.58, 0.50, 0.98);   // soft iris violet

    vec3 warm_a = vec3(0.98, 0.68, 0.28);   // molten amber
    vec3 warm_b = vec3(0.95, 0.50, 0.36);   // warm coral
    vec3 hot_a  = vec3(0.98, 0.36, 0.42);   // strained crimson-coral
    vec3 hot_b  = vec3(1.00, 0.56, 0.34);

    float phase = 0.5 + 0.5 * sin(q.x * 0.05 - time * 1.8 + q.y * 0.08);
    vec3 base_col = mix(mix(calm_a, calm_b, phase), calm_c, 0.32 * (0.5 + 0.5 * cos(t * 0.7)));
    vec3 busy_col = mix(warm_a, warm_b, phase);
    vec3 strain_col = mix(hot_a, hot_b, phase);

    vec3 load_col = worry < 0.5
        ? mix(base_col, busy_col, worry * 2.0)
        : mix(busy_col, strain_col, (worry - 0.5) * 2.0);
    if (ask > 0.05) {
        load_col = mix(load_col, vec3(1.0, 0.64, 0.32), ask * 0.75);
    }
    aurora = load_col;
    return d;
}

void main() {
    // Flip Y so +y is downwards in screen coordinates, matching egui cursor space
    vec2 p = vec2(uv.x * half_win.x, -uv.y * half_win.y);
    float d = pill_sdf(p);

    // Soft ambient drop-glow / contact shadow around the floating capsule
    float drop = exp(-max(d, 0.0) * 0.24) * 0.26;
    if (d > 14.0) {
        color = vec4(0.0);
        return;
    }

    float aa = max(px_size * 0.85, 0.55);
    float alpha = 1.0 - smoothstep(-aa, aa, d);

    // Analytic 2D SDF gradient for real 3D liquid-glass surface normal & refraction!
    float eps = 0.8;
    vec2 grad = vec2(
        pill_sdf(p + vec2(eps, 0.0)) - pill_sdf(p - vec2(eps, 0.0)),
        pill_sdf(p + vec2(0.0, eps)) - pill_sdf(p - vec2(0.0, eps))
    ) / (2.0 * eps);
    // Reconstruct curved 3D glass dome normal near the capsule rim
    float rim = clamp(1.0 + d / 11.0, 0.0, 1.0);
    vec3 normal = normalize(vec3(grad * rim * 0.85, sqrt(max(1.0 - dot(grad * rim * 0.85, grad * rim * 0.85), 0.06))));

    // Deep obsidian liquid-glass body (rich contrast on both white and dark desktop bars)
    vec3 glass = mix(vec3(0.055, 0.062, 0.085), vec3(0.10, 0.115, 0.155), clamp(-p.y / 22.0 * 0.5 + 0.5, 0.0, 1.0));

    // Inner living liquid-aurora core with refractive offset through the curved glass dome
    vec3 aurora;
    float dc = core_sdf(p - normal.xy * 2.4, aurora);
    float core_glow = exp(-max(dc, 0.0) * 0.17) * 0.48;
    float core_body = 1.0 - smoothstep(-1.4, 1.4, dc);
    float core_spec = (1.0 - smoothstep(-3.5, -0.5, dc)) * 0.35;

    vec3 col = glass;
    col += aurora * core_glow;
    col = mix(col, aurora * (1.05 + core_spec), core_body * 0.92);
    // Bright hot white-iridescent center filament inside the liquid droplets
    col += vec3(0.95, 0.98, 1.0) * smoothstep(-1.2, -5.0, dc) * 0.38;

    // 3D Liquid-Glass studio specular reflections & Fresnel caustic edge
    vec3 key_light = normalize(vec3(-0.35, -0.62, 0.70));
    vec3 rim_light = normalize(vec3(0.45, 0.55, 0.70));
    float spec_top = pow(max(dot(normal, key_light), 0.0), 26.0);
    float spec_bot = pow(max(dot(normal, rim_light), 0.0), 18.0);
    float fresnel = pow(1.0 - normal.z, 2.4);

    col += vec3(1.0, 0.99, 0.98) * spec_top * 0.52 * rim;
    col += mix(vec3(0.55, 0.75, 1.0), aurora, 0.65) * spec_bot * 0.28 * rim;
    col += mix(vec3(0.75, 0.82, 0.95), aurora, 0.45) * fresnel * (0.42 + hover * 0.22);

    // Subtle crisp inner glass hairline so it always reads sharply on dark wallpapers too
    float border_band = exp(-pow((d + 0.9) / 0.85, 2.0));
    col = mix(col, mix(vec3(0.38, 0.43, 0.54), aurora, 0.35 + hover * 0.25), border_band * 0.42);

    // Premultiplied output: crisp anti-aliased capsule + soft ambient outer shadow
    vec4 body = vec4(col * alpha, alpha);
    vec4 shadow = vec4(0.0, 0.0, 0.0, drop * (1.0 - alpha));
    color = body + shadow;
}
