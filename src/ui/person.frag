#version 330
// Sali as a 3D person: a signed distance field, ray marched once per pixel.
// Units are metres. Feet stand on y = 0, the figure faces +z, heads are about 1.7 high.
precision highp float;

in vec2 uv;              // -1..1 across the window
out vec4 color;

uniform vec2 half_size;  // half of the visible area, in metres
uniform float pixel;     // size of one pixel, in metres
uniform float time;
uniform vec2 look;       // head yaw and pitch, radians
uniform float tilt;      // head roll
uniform float smile;     // -1 worried .. 1 smiling
uniform float talk;      // 0 mouth closed, 1 open
uniform float blink;     // 0 eyes open, 1 closed
uniform vec3 body;       // turn, lean sideways, bow forwards
uniform vec2 hips;       // hips moved sideways, whole body lifted
// Index 0 is her left side (+x), index 1 her right.
uniform vec3 elbow[2], wrist[2], fingers[2], palm[2];
uniform vec3 knee[2], ankle[2];
uniform float spread[2]; // 0 relaxed hand, 1 open hand

const float HEAD = 1.22; // a slightly large head keeps the face readable
const float SKIN = 1.0, HAIR = 2.0, EYE = 3.0, JACKET = 4.0, TROUSERS = 5.0, SHOE = 6.0, SOLE = 7.0;

mat2 rot(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }

float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}
float smax(float a, float b, float k) { return -smin(-a, -b, k); }

float ball(vec3 p, vec3 r) {
    float k0 = length(p / r), k1 = length(p / (r * r));
    return k0 * (k0 - 1.0) / k1;
}
float limb(vec3 p, vec3 a, vec3 b, float ra, float rb) {
    vec3 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - mix(ra, rb, h);
}
vec2 near(vec2 a, vec2 b) { return a.x < b.x ? a : b; }

// Body space: undo the jump and the turn.
vec3 to_body(vec3 p) {
    p.y -= hips.y;
    p.xz *= rot(body.x);
    return p;
}
// Undo the lean and bow above the hips; `amount` is 0 at the legs and 1 at the chest.
vec3 to_chest(vec3 p, float amount) {
    p -= vec3(hips.x, 0.9, 0.0);
    p.xy *= rot(-body.y * amount);
    p.yz *= rot(body.z * amount);
    return p + vec3(0.0, 0.9, 0.0);
}
// Head space: origin at the base of the skull, turned towards the mouse.
vec3 to_head(vec3 p) {
    p -= vec3(0.0, 1.47, 0.0);
    p.xz *= rot(look.x);
    p.yz *= rot(look.y);
    p.xy *= rot(tilt);
    return p / HEAD;
}
float mouth_lift(float x) { return 8.5 * smile * x * x; }

float face(vec3 p) {
    vec3 q = vec3(abs(p.x), p.yz);
    float d = ball(p - vec3(0.0, 0.155, 0.0), vec3(0.077, 0.098, 0.094));
    d = smin(d, ball(p - vec3(0.0, 0.088, 0.026), vec3(0.055, 0.07, 0.062)), 0.05);
    d = smin(d, ball(p - vec3(0.0, 0.036, 0.066), vec3(0.021, 0.016, 0.018)), 0.035);      // chin
    d = smin(d, ball(q - vec3(0.043, 0.108, 0.058), vec3(0.022, 0.02, 0.02)), 0.035);      // cheeks
    d = smin(d, ball(q - vec3(0.03, 0.168, 0.083), vec3(0.027, 0.007, 0.01)), 0.022);      // brow bone
    d = smax(d, -ball(q - vec3(0.0315, 0.143, 0.107), vec3(0.025, 0.017, 0.019)), 0.016);  // sockets
    d = smin(d, limb(p, vec3(0.0, 0.15, 0.09), vec3(0.0, 0.108, 0.108), 0.006, 0.0095), 0.016);
    d = smin(d, ball(q - vec3(0.01, 0.104, 0.098), vec3(0.008, 0.007, 0.009)), 0.008);     // nostrils
    vec3 m = p - vec3(0.0, 0.0735 + mouth_lift(p.x), 0.0);
    d = smin(d, ball(m - vec3(0.0, 0.0045, 0.0865), vec3(0.022, 0.0055, 0.01)), 0.007);    // lips
    d = smin(d, ball(m - vec3(0.0, -0.0055, 0.0855), vec3(0.018, 0.0065, 0.0105)), 0.007);
    m.y += talk * 0.003;
    d = smax(d, -ball(m - vec3(0.0, 0.0, 0.1), vec3(0.025 - talk * 0.01, 0.0011 + talk * 0.0065, 0.014)), 0.003);
    return d;
}

float hair(vec3 p) {
    vec3 q = vec3(abs(p.x), p.yz);
    float d = ball(p - vec3(0.0, 0.172, -0.012), vec3(0.092, 0.104, 0.108));
    // Open the front around the face, with a parting to one side.
    vec3 f = p - vec3(-0.006, 0.105, 0.1);
    d = smax(d, -ball(f, vec3(0.066 + 0.06 * (0.15 - p.y) * step(p.y, 0.15), 0.104 - abs(p.x + 0.02) * 0.35, 0.085)), 0.014);
    float sway = sin(time * 1.1) * 0.003;
    float side = limb(q, vec3(0.076, 0.19, 0.012), vec3(0.086 + sway, 0.03, 0.006), 0.022, 0.027);
    side = smin(side, limb(q, vec3(0.086 + sway, 0.03, 0.006), vec3(0.083, -0.1, 0.03), 0.027, 0.012), 0.03);
    d = smin(d, side, 0.03);
    d = smin(d, ball(p - vec3(0.0, 0.05, -0.062), vec3(0.092, 0.165, 0.045)), 0.05);
    float a = atan(p.x, p.z + 0.02);
    return d - 0.0013 * sin(a * 46.0 + sin(p.y * 30.0) * 1.5) - 0.0008 * sin(a * 105.0 + p.y * 24.0);
}

// A relaxed or open hand. Fingers point along -y, the palm faces +z.
float hand(vec3 p, float spread, float side) {
    float bound = length(p - vec3(0.0, -0.07, 0.0)) - 0.11;
    if (bound > 0.06) return bound;
    float d = ball(p - vec3(0.0, -0.035, 0.0), vec3(0.031, 0.044, 0.016));
    for (int i = 0; i < 4; i++) {
        float x = (float(i) - 1.5) * 0.0145;
        float len = 0.066 - 0.0055 * (float(i) - 1.3) * (float(i) - 1.3);
        vec3 tip = vec3(x * (1.0 + spread * 1.3), -0.07 - len, mix(0.018, 0.002, spread));
        d = smin(d, limb(p, vec3(x, -0.066, 0.0), tip, 0.0085, 0.0062), 0.006);
    }
    vec3 thumb = vec3(side * mix(0.032, 0.056, spread), -0.075, 0.016);
    return smin(d, limb(p, vec3(side * 0.02, -0.018, 0.004), thumb, 0.011, 0.0075), 0.012);
}

vec2 arm(vec3 p, int i, float side) {
    vec3 s = vec3(side * 0.158, 1.362, -0.005), e = elbow[i], w = wrist[i];
    float bound = min(limb(p, s, e, 0.06, 0.06), limb(p, e, w + fingers[i] * 0.12, 0.06, 0.07));
    if (bound > 0.05) return vec2(bound, JACKET);
    float bend = length(p - e);
    float cloth = smin(limb(p, s, e, 0.05, 0.039), limb(p, e, w, 0.039, 0.03), 0.008);
    cloth += 0.0016 * sin(bend * 130.0) * smoothstep(0.1, 0.02, bend);
    vec3 down = fingers[i];
    vec3 right = normalize(cross(down, palm[i]));
    vec3 h = p - w - down * 0.006;
    vec3 local = vec3(dot(h, right), -dot(h, down), dot(h, cross(right, down)));
    return near(vec2(cloth, JACKET), vec2(hand(local, spread[i], -side), SKIN));
}

float opening(float y) { return 0.03 + 0.034 * smoothstep(1.2, 1.42, y) + 0.016 * smoothstep(1.1, 0.9, y); }

vec2 map(vec3 p) {
    vec2 r = vec2(1e3, 0.0);
    vec3 legs = to_body(p), chest = to_chest(legs, 1.0);
    p = to_chest(legs, smoothstep(0.84, 1.16, legs.y));
    if (p.y > 1.27) {
        vec3 h = to_head(chest);
        float bound = length(h - vec3(0.0, 0.1, 0.0)) - 0.24;
        if (bound > 0.1) r = vec2(bound * HEAD, SKIN);
        else {
            vec3 q = vec3(abs(h.x), h.yz);
            r = vec2(face(h), SKIN);
            r = near(r, vec2(length(q - vec3(0.0315, 0.1425, 0.0745)) - 0.0182, EYE));
            r = near(r, vec2(hair(h), HAIR));
            r.x *= HEAD;
        }
        float neck = limb(p, vec3(0.0, 1.34, -0.012), vec3(0.0, 1.53, 0.004), 0.05, 0.043);
        neck = smin(neck, ball(p - vec3(0.0, 1.36, 0.01), vec3(0.11, 0.03, 0.05)), 0.05);
        r = near(r, vec2(neck, SKIN));
    }
    vec3 q = vec3(abs(p.x), p.yz);
    float breath = 0.0035 * sin(time * 1.5);
    if (p.y > 0.7) {
        float d = ball(p - vec3(0.0, 1.27, 0.0), vec3(0.142, 0.155, 0.096 + breath));
        d = smin(d, limb(q, vec3(0.03, 1.395, -0.012), vec3(0.145, 1.362, -0.008), 0.045, 0.05), 0.05);
        d = smin(d, ball(q - vec3(0.055, 1.26, 0.055), vec3(0.055, 0.055, 0.05 + breath)), 0.05);
        d = smin(d, ball(p - vec3(0.0, 1.09, 0.0), vec3(0.112, 0.15, 0.08)), 0.07);
        d = smin(d, ball(p - vec3(0.0, 0.92, -0.004), vec3(0.15, 0.13, 0.102)), 0.08);
        d = smax(d, 0.845 - p.y - 0.02 * smoothstep(0.0, 0.1, q.x), 0.012);
        d += 0.0012 * sin(p.y * 75.0 + q.x * 60.0) * smoothstep(0.16, 0.0, abs(p.y - 1.08));
        // The open jacket stands proud of the shirt.
        float open = opening(p.y);
        d -= 0.009 * smoothstep(open - 0.003, open + 0.003, q.x) * step(0.0, p.z);
        float collar = open + 0.05 * smoothstep(1.16, 1.24, p.y) * smoothstep(1.43, 1.25, p.y);
        d -= 0.005 * step(0.0, p.z) * step(open, q.x) * smoothstep(collar + 0.002, collar - 0.002, q.x);
        r = near(r, vec2(d * 0.85, JACKET));
    }
    r = near(r, arm(chest, 0, 1.0));
    r = near(r, arm(chest, 1, -1.0));
    if (legs.y < 1.05) {
        for (int i = 0; i < 2; i++) {
            float side = 1.0 - 2.0 * float(i);
            vec3 hip = vec3(hips.x + side * 0.074, 0.88, 0.0), k = knee[i], a = ankle[i];
            float leg = smin(limb(legs, hip, k, 0.084, 0.054), limb(legs, k, a, 0.054, 0.041), 0.008);
            float fold = smoothstep(0.1, 0.0, length(legs - k)) + smoothstep(0.1, 0.0, length(legs - a));
            leg += 0.002 * sin(legs.y * 95.0 + legs.x * 40.0) * fold;
            r = near(r, vec2(leg * 0.9, TROUSERS));

            vec3 f = legs - vec3(a.x, a.y - 0.09, a.z + 0.012);
            f.xz *= rot(side * 0.16);
            float shoe = ball(f - vec3(0.0, 0.032, 0.045), vec3(0.042, 0.04, 0.108));
            shoe = smin(shoe, ball(f - vec3(0.0, 0.05, -0.015), vec3(0.041, 0.055, 0.05)), 0.03);
            shoe = smax(shoe, -f.y, 0.006);
            r = near(r, vec2(shoe, f.y < 0.014 ? SOLE : SHOE));
        }
    }
    return r;
}

// The loops below matter: written out by hand, every call would become another full copy
// of map() and the graphics driver would need many seconds to compile this file.
vec3 normal(vec3 p) {
    float e = max(pixel * 0.35, 0.0004);
    vec3 n = vec3(0.0);
    for (int i = min(int(time), 0); i < 4; i++) {
        vec3 d = 0.5773 * (2.0 * vec3((((i + 3) >> 1) & 1), ((i >> 1) & 1), (i & 1)) - 1.0);
        n += d * map(p + d * e).x;
    }
    return normalize(n);
}

float occlusion(vec3 p, vec3 n) {
    float sum = 0.0;
    for (int i = min(int(time), 0); i < 2; i++) {
        float h = i == 0 ? 0.03 : 0.09;
        sum += 0.5 * clamp(map(p + n * h).x / h, 0.0, 1.0);
    }
    return sum;
}

float shadow(vec3 p, vec3 l) {
    float s = 1.0, t = 0.015;
    for (int i = 0; i < 10; i++) {
        float d = map(p + l * t).x;
        s = min(s, 9.0 * d / t);
        t += clamp(d, 0.018, 0.09);
        if (s < 0.01) break;
    }
    return clamp(s, 0.0, 1.0);
}

float line(float d, float w) { return 1.0 - smoothstep(w, w + pixel * 1.2, abs(d)); }

// Base colour, with shine strength and sharpness in `gloss`.
vec3 surface(vec3 p, float id, out vec2 gloss) {
    vec3 legs = to_body(p);
    vec3 h = to_head(to_chest(legs, 1.0));
    p = to_chest(legs, smoothstep(0.84, 1.16, legs.y));
    gloss = vec2(0.05, 9.0);
    // A round neckline.
    if (id == JACKET && p.z > 0.0 && length(vec2(p.x / 0.066, (p.y - 1.43) / 0.068)) < 1.0) id = SKIN;
    if (id == SKIN) {
        gloss = vec2(0.13, 20.0);
        vec3 c = vec3(0.79, 0.47, 0.33);
        if (length(h - vec3(0.0, 0.1, 0.0)) < 0.17 && h.z > 0.03) {
            float x = abs(h.x);
            float cheek = length(vec2((x - 0.046) / 0.03, (h.y - 0.104) / 0.022));
            c = mix(c, vec3(0.8, 0.27, 0.22), 0.38 * smoothstep(1.2, 0.0, cheek));
            float t = (x - 0.033) / 0.023;
            float sad = max(-smile, 0.0);
            float brow = 0.1685 - 0.006 * t * t + sad * 0.007 * (0.3 - t);
            c = mix(c, vec3(0.05, 0.022, 0.014), 0.85 * line(h.y - brow, 0.0019) * smoothstep(1.12, 0.9, abs(t)));
            float m = h.y - 0.0735 - mouth_lift(h.x);
            float lips = smoothstep(1.08, 0.9, length(vec2(h.x / 0.0235, (m + 0.001 + talk * 0.003) / (0.0115 + talk * 0.005))));
            c = mix(c, vec3(0.66, 0.16, 0.17), 0.8 * lips);
            float inside = length(vec2(h.x / (0.021 - talk * 0.006), (m + talk * 0.003) / (0.0012 + talk * 0.006)));
            c = mix(c, vec3(0.12, 0.015, 0.02), smoothstep(1.3, 0.8, inside));
            float socket = length(vec2((x - 0.0315) / 0.021, (h.y - 0.1435) / 0.0125));
            c = mix(c, vec3(0.36, 0.15, 0.1), 0.45 * smoothstep(1.35, 0.8, socket));
        }
        return c;
    }
    if (id == HAIR) {
        gloss = vec2(0.0, 1.0);
        return mix(vec3(0.085, 0.034, 0.018), vec3(0.15, 0.062, 0.03), smoothstep(0.1, -0.1, h.y));
    }
    if (id == EYE) {
        gloss = vec2(0.08, 20.0);
        vec3 n = (h - vec3(0.0315 * sign(h.x), 0.1425, 0.0745)) / 0.0182;
        vec2 g = n.xy - vec2(-look.x * 0.3, -look.y * 0.3);
        float lid = mix(0.64, -0.7, blink) - 0.28 * n.x * n.x - max(smile, 0.0) * 0.04;
        if (n.y > lid) return mix(vec3(0.03, 0.012, 0.01), vec3(0.62, 0.33, 0.23), smoothstep(0.03, 0.24, n.y - lid));
        if (n.y < -0.5) return vec3(0.66, 0.36, 0.26);
        gloss = vec2(1.4, 90.0);
        float r = length(g), w = pixel / 0.02;
        vec3 iris = mix(vec3(0.17, 0.066, 0.024), vec3(0.06, 0.022, 0.01), smoothstep(0.35, 0.5, r));
        vec3 c = mix(iris, vec3(0.84, 0.82, 0.8), smoothstep(0.52 - w, 0.52 + w, r));
        c = mix(vec3(0.004), c, smoothstep(0.24 - w, 0.24 + w, r));
        return c * mix(0.35, 1.0, smoothstep(0.0, 0.35, lid - n.y));
    }
    if (id == JACKET) {
        bool front = abs(p.x) < opening(p.y) && p.y > 0.8 && p.y < 1.45 && p.z > 0.05 && p.z < 0.135;
        if (!front) return vec3(0.028, 0.03, 0.036);
        return vec3(0.85, 0.84, 0.82);
    }
    if (id == SHOE) return vec3(0.8);
    if (id == SOLE) return vec3(0.25);
    return vec3(0.045, 0.085, 0.17) * (1.0 + 0.12 * sin(legs.x * 900.0) * sin(legs.y * 900.0));
}

// One ray: premultiplied colour and alpha. `smooth_it` tells whether this spot has edges or
// details that need more rays.
vec4 trace(vec2 at, out bool smooth_it) {
    vec3 eye = vec3(0.0, 1.05, 5.0);
    vec3 target = vec3(at, 0.0);
    vec3 dir = normalize(target - eye);
    vec2 ground = (at - vec2(hips.x * 0.5, 0.006)) / vec2(0.2, 0.02);
    float contact = 0.5 * exp(-dot(ground, ground) * 1.6) / (1.0 + hips.y * 12.0);
    float t = 4.35, closest = 1.0;
    vec2 hit = vec2(1.0, 0.0);
    bool found = false;
    for (int i = 0; i < 80; i++) {
        hit = map(eye + dir * t);
        closest = min(closest, hit.x);
        if (hit.x < 0.0006) { found = true; break; }
        t += hit.x * 0.88;
        if (t > 5.5) break;
    }
    smooth_it = closest < pixel * 1.5;
    if (!found) return vec4(0.0, 0.0, 0.0, contact);

    vec3 p = eye + dir * t, n = normal(p);
    vec3 key = normalize(vec3(-0.5, 0.65, 0.8)), fill = normalize(vec3(0.8, 0.1, 0.6));
    vec2 gloss;
    vec3 base = surface(p, hit.y, gloss);
    bool skin = hit.y == SKIN || hit.y == EYE;
    float k = dot(n, key);
    k = skin ? clamp((k + 0.3) / 1.3, 0.0, 1.0) : max(k, 0.0);
    k *= mix(0.25, 1.0, shadow(p + n * 0.004, key));
    float ao = occlusion(p, n);
    vec3 ambient = mix(vec3(0.2, 0.18, 0.18), vec3(0.32, 0.34, 0.38), n.y * 0.5 + 0.5) * mix(0.35, 1.0, ao);
    vec3 light = 1.25 * k * vec3(1.0, 0.96, 0.9) + 0.28 * max(dot(n, fill), 0.0) * ao * vec3(0.85, 0.92, 1.0) + ambient;
    // Light scatters in skin, which warms the edge of its shadows.
    if (skin) light += vec3(0.16, 0.035, 0.015) * smoothstep(0.0, 0.3, k) * smoothstep(0.7, 0.3, k);
    vec3 halfway = normalize(key - dir);
    vec3 c = base * light + gloss.x * pow(max(dot(n, halfway), 0.0), gloss.y) * k;
    float facing = max(dot(n, -dir), 0.0);
    smooth_it = facing < 0.5 || p.y > 1.4 + hips.y || hit.y == SKIN;
    float edge = pow(1.0 - facing, 3.0);
    c += edge * (0.25 + 0.75 * smoothstep(-0.2, 0.7, n.x + n.y * 0.4)) * mix(0.5, 1.0, ao) * (skin ? 0.14 : 0.24);
    if (hit.y == HAIR) {
        // Light runs in a band across strands instead of making a spot.
        vec3 along = vec3(n.x * 0.15, -1.0, 0.25);
        float h = dot(normalize(along - n * dot(along, n)), halfway);
        c += vec3(0.3, 0.19, 0.13) * pow(sqrt(max(1.0 - h * h, 0.0)), 34.0) * mix(0.25, 1.0, k) * ao;
    }
    c = c * (1.0 + c * 0.12) / (1.0 + c * 0.35);      // gentle film curve
    return vec4(pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}

void main() {
    vec2 at = uv * half_size + vec2(0.0, half_size.y - 0.03);
    // One ray for plain areas, three more around it for edges and the face.
    bool more;
    vec4 sum = vec4(0.0);
    int rays = 1;
    for (int i = 0; i < rays; i++) {
        vec2 shift = i == 0 ? vec2(0.0) : 0.36 * vec2(sin(float(i) * 2.094 + 0.4), cos(float(i) * 2.094 + 0.4));
        sum += trace(at + pixel * shift, more);
        if (i == 0 && more) rays = 4;
    }
    color = sum / float(rays);
}
