#version 330
// Brings Sali's artwork to life. For each pixel this works backwards: it undoes the jump,
// lean, squash, turn and head movement to find which point of the picture belongs there.
// Picture positions are in pixels of the original 1024 x 1536 art, y downwards.
precision highp float;

in vec2 uv;                 // -1..1 across the window
out vec4 color;

uniform sampler2D art;
uniform vec2 half_view;     // half of the visible area, in art pixels
uniform float pixel;        // size of one screen pixel, in art pixels
uniform float shift;        // steps to the side
uniform vec2 skin;          // a clean spot of skin, for the eyelids
uniform vec2 ground;        // the point of the picture that stands on the ground
uniform float scale;        // size of this picture compared with the standing one
uniform float lift, lean, stretch, turn;
uniform vec2 neck;          // the head turns around this point
uniform float tilt;
uniform vec2 look;          // where she looks: -1..1, right and down
uniform float breath;
uniform float has_face;
uniform float face_angle;   // how far the drawn face already tilts
uniform vec4 eyes[2];       // centre, half size
uniform vec4 mouth;
uniform float blink, talk;

mat2 rot(float a) { float c = cos(a), s = sin(a); return mat2(c, s, -s, c); }
// The detail level is given, because warped spots would confuse the automatic choice.
vec4 pick(vec2 q) {
    vec2 t = q / vec2(1024.0, 1536.0);
    if (t != clamp(t, 0.0, 1.0)) return vec4(0.0);
    return textureLod(art, t, max(log2(pixel / scale * 0.703), 0.0));
}

vec4 sali(vec2 p) {
    p -= vec2(shift, lift);
    float up = clamp(p.y / 1500.0, 0.0, 1.0);
    p.x -= lean * 1500.0 * up * sqrt(up);
    p.y /= stretch;
    p.x *= sqrt(stretch) / turn;
    vec2 q = ground + vec2(p.x, -p.y) / scale;

    // Breathing lifts the shoulders and head a little.
    q.y += breath * 4.0 / scale * smoothstep(neck.y + 420.0, neck.y, q.y);
    float w = smoothstep(neck.y + 50.0 / scale, neck.y - 70.0 / scale, q.y);
    q = neck + rot(-tilt * w) * (q - neck);
    q -= vec2(look.x * 7.0, look.y * 5.0) * w / scale;
    if (has_face < 0.5) return pick(q);

    // The face sits in front of the head, so it moves further: this gives depth.
    vec2 middle = mix((eyes[0].xy + eyes[1].xy) * 0.5, mouth.xy, 0.4);
    float near = exp(-dot(q - middle, q - middle) * scale * scale / 5200.0);
    q -= look * vec2(8.0, 6.0) * near / scale;

    mat2 straight = rot(-face_angle), back = rot(face_angle);
    vec4 lid_color = vec4(0.0), mouth_color = vec4(0.0);   // painted over the picture
    for (int i = 0; i < 2; i++) {
        vec2 e = straight * (q - eyes[i].xy) / eyes[i].zw;
        float r = dot(e, e), soft = pixel / scale / eyes[i].w;
        if (r > 2.2) continue;
        if (blink > 0.02) {
            float lid = mix(-1.25, 0.6, blink) * (1.0 - 0.45 * e.x * e.x);
            float eye = 1.0 - smoothstep(1.2 - soft, 1.2 + soft, length(e * vec2(1.0, 0.92)));
            vec3 tone = pick(skin).rgb * mix(0.86, 1.0, smoothstep(-1.2, 0.4, e.y));
            float closed = eye * (1.0 - smoothstep(lid - soft, lid + soft, e.y));
            float lash = (1.0 - smoothstep(0.1, 0.14 + soft, abs(e.y - lid))) * (1.0 - smoothstep(0.95, 1.2, abs(e.x)));
            lid_color = vec4(mix(tone, vec3(0.13, 0.07, 0.06), lash), max(closed, lash * 0.95));
        }
        float inside = clamp(1.0 - r, 0.0, 1.0);
        q -= look * vec2(0.3, 0.26) * eyes[i].zw * inside * inside * 1.4;
    }

    vec2 m = straight * (q - mouth.xy) / mouth.zw;
    if (talk > 0.02 && abs(m.x) < 0.8 && abs(m.y) < 4.0) {
        float soft = pixel / scale / mouth.w;
        float round_ends = sqrt(max(1.0 - m.x * m.x / 0.3, 0.0));
        float gap = talk * 1.5 * round_ends;
        float y = m.y - (0.15 - 0.6 * m.x * m.x);
        float open = smoothstep(-soft, soft, y) * (1.0 - smoothstep(gap - soft, gap + soft, y)) * smoothstep(0.0, 0.35, gap);
        vec3 tongue = mix(vec3(0.3, 0.08, 0.09), vec3(0.76, 0.35, 0.34), smoothstep(0.5, 0.9, y / max(gap, 0.01)));
        mouth_color = vec4(tongue, open);
        // The lower lip and chin move down with the jaw.
        if (y > 0.0) m.y -= min(gap, y) * smoothstep(4.0, 1.0, m.y);
        q = mouth.xy + back * (m * mouth.zw);
    }
    vec4 c = pick(q);
    c.rgb = mix(c.rgb, mouth_color.rgb, mouth_color.a);
    c.rgb = mix(c.rgb, lid_color.rgb, lid_color.a);
    return c;
}

void main() {
    vec2 p = vec2(uv.x * half_view.x, (uv.y + 1.0) * half_view.y - 14.0);
    vec4 c = sali(p);
    // A soft shadow under her feet.
    vec2 s = (p - vec2(shift, 6.0)) / vec2(210.0 * mix(1.0, 1.35, scale < 0.9 ? 1.0 : 0.0), 17.0);
    float shadow = 0.42 * exp(-dot(s, s) * 1.5) / (1.0 + lift * 0.02);
    color = c + vec4(0.0, 0.0, 0.0, shadow) * (1.0 - c.a);
}
