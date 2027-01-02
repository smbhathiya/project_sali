#version 330
// Brings Sali's 3D character artwork to life with 2.5D depth parallax, anatomical breathing,
// contrapposto hip sway, spring hair physics, brow expressions, 3D shaded eyelids, wet eye
// reflections and vowel-shaped lip-sync — all in a single lightweight pass (1 texture lookup).
// Picture positions are in pixels of the 1024 x 1536 reference space, y downwards.
precision highp float;

in vec2 uv;                 // -1..1 across the window
out vec4 color;

uniform sampler2D art;
uniform vec2 half_view;     // half of the visible area, in art pixels
uniform float pixel;        // size of one screen pixel, in art pixels
uniform vec2 ground;        // point of the picture that stands on the ground
uniform float scale;        // size of this picture compared with the standing one
uniform float hips_y;       // waist / pelvis height in art pixels
uniform vec2 neck;          // neck pivot in art pixels
uniform vec3 bun;           // messy hair bun: centre (x, y) and radius (z)
uniform vec3 skin_color;    // sampled warm skin tone for 3D shaded eyelids

uniform float shift;        // whole-body step to the side
uniform float hip;          // contrapposto hip sway (feet remain planted)
uniform float lift;         // height off the ground
uniform float lean;         // upper-body sideways lean
uniform float stretch;      // vertical squash & stretch
uniform float turn;         // |cos(yaw)| foreshortening (0.06..1.0)
uniform float turn_sin;     // sin(yaw) for 3D cylindrical perspective & shading
uniform vec2 tilt_rot;      // precomputed (cos(-tilt), sin(-tilt))
uniform vec2 look;          // fast eye gaze: -1..1, right and down
uniform vec2 head_look;     // smooth head yaw/pitch follow: -1..1, right and down
uniform float breath;       // -1..1 breathing cycle
uniform vec2 hair;          // spring-pendulum sway for bun & loose side curls

uniform float has_face;
uniform vec2 face_rot;      // precomputed (cos(face_angle), sin(face_angle))
uniform vec2 eye_bias;      // pre-drawn iris gaze direction in this artwork (-1..1)
uniform vec4 eyes[2];       // centre (xy), half size (zw)
uniform vec4 mouth;         // centre (xy), half size (zw)
uniform float blink;        // 0 open .. 1 closed
uniform float talk;         // 0 closed .. 1 open
uniform float vowel;        // -1 rounded ("oo") .. +1 wide ("ah")
uniform float smile;        // -0.5 worried .. +1.0 happy Duchenne smile
uniform float brow;         // -1.0 worried/knit .. +1.0 raised/curious
uniform float blush;        // 0.0 .. 1.0 warm rosy cheek glow
uniform float ground_shadow;// 1.0 on the floor .. 0.0 when lifted high into the air
uniform vec4 wave_pivot;    // (pivot_x, pivot_y, radius, side_sign: +1 right / -1 left / 0 none)
uniform float arm_wave;     // waving forearm rotation angle in radians

vec2 apply_rot(vec2 cs, vec2 v) {
    return vec2(cs.x * v.x - cs.y * v.y, cs.y * v.x + cs.x * v.y);
}

vec4 pick(vec2 q) {
    vec2 t = q / vec2(1024.0, 1536.0);
    if (t != clamp(t, 0.0, 1.0)) return vec4(0.0);
    // Assets are 640 x 960 (640 / 1024 = 0.625); explicit LOD avoids warp mipmap seams.
    return textureLod(art, t, max(log2(pixel / scale * 0.625), 0.0));
}

vec4 sali(vec2 p) {
    p -= vec2(shift, lift);

    // Planted-feet contrapposto hip weight shift + upper-body lean.
    float up = clamp(p.y / 1480.0, 0.0, 1.0);
    float hip_curve = sin(clamp(p.y / 1320.0, 0.0, 1.0) * 3.14159265);
    float stand_mask = smoothstep(0.88, 0.97, scale);
    p.x -= hip * hip_curve * hip_curve * mix(0.22, 1.0, stand_mask);
    p.x -= lean * 1480.0 * up * sqrt(up);

    // Leg & torso squash-and-stretch with C1-continuous collar ramp so her 3D head, face & eyes
    // ride smoothly on her neck while keeping an exact 1:1 rigid aspect ratio & physical size.
    float s_stretch = max(stretch, 0.5);
    float neck_h = (ground.y - neck.y) * scale;
    float ya = max(neck_h * s_stretch - 105.0, 20.0);
    float yb = max(neck_h * s_stretch + 5.0, ya + 40.0);
    float span = yb - ya;
    float inv_s = 1.0 / s_stretch;
    float u_mid = clamp(p.y - ya, 0.0, span);
    p.y = min(p.y, ya) * inv_s
        + u_mid * (inv_s + (1.0 - inv_s) * 0.5 * u_mid / span)
        + max(p.y - yb, 0.0);
    float x_squash = mix(pow(s_stretch, 0.35), 1.0, smoothstep(ya, yb, p.y));
    float persp = 1.0 + 0.00028 * p.x * turn_sin;
    p.x = p.x * x_squash / turn * persp;

    vec2 q = ground + vec2(p.x, -p.y) / scale;

    // Anatomical breathing: gently lifts shoulders & expands upper knit-sweater ribcage.
    float upper = smoothstep(hips_y + 40.0 / scale, neck.y, q.y);
    float chest = upper * smoothstep(neck.y - 80.0 / scale, neck.y + 60.0 / scale, q.y);
    q.y += breath * 3.8 / scale * upper;
    q.x -= (q.x - neck.x) * (0.0085 * breath * chest);

    // Real-time waving forearm & hand articulation around her wrist/elbow pivot!
    if (abs(wave_pivot.w) > 0.5 && abs(arm_wave) > 0.001) {
        float side_gate = wave_pivot.w > 0.0
            ? smoothstep(wave_pivot.x - 30.0, wave_pivot.x - 4.0, q.x)
            : smoothstep(wave_pivot.x + 62.0, wave_pivot.x + 20.0, q.x);
        float r_arm = length(q - wave_pivot.xy) / max(wave_pivot.z, 1.0);
        float w_arm = side_gate
                    * (1.0 - smoothstep(0.76, 1.16, r_arm))
                    * smoothstep(wave_pivot.y + 42.0, wave_pivot.y - 26.0, q.y);
        if (w_arm > 0.002) {
            float ang = -arm_wave * w_arm;
            vec2 cs_w = vec2(cos(ang), sin(ang));
            q = wave_pivot.xy + apply_rot(cs_w, q - wave_pivot.xy);
        }
    }

    // Smooth neck & 3D head articulation (head & neck carry most of the gaze, like a real human).
    float w_head = smoothstep(neck.y + 65.0 / scale, neck.y - 60.0 / scale, q.y);
    float c_head = mix(1.0, tilt_rot.x, w_head);
    float s_head = mix(0.0, tilt_rot.y, w_head);
    q = neck + apply_rot(vec2(c_head, s_head), q - neck);
    q -= vec2(head_look.x * 15.0, head_look.y * 10.5) * w_head / scale;

    // Secondary spring physics: bouncy messy high bun & silk-pendulum loose side curls.
    vec2 db = (q - bun.xy) / bun.z;
    float w_bun = exp(-dot(db, db) * 1.75) * smoothstep(bun.y + bun.z * 0.7, bun.y - bun.z * 0.1, q.y);
    q -= vec2(hair.x * 9.5, hair.y * 5.5) * w_bun / scale;

    float side_out = smoothstep(82.0 / scale, 136.0 / scale, abs(q.x - neck.x));
    float tendril_y = smoothstep(neck.y - 185.0 / scale, neck.y - 45.0 / scale, q.y)
                    * smoothstep(neck.y + 42.0 / scale, neck.y - 25.0 / scale, q.y);
    q.x -= hair.x * 8.0 * side_out * tendril_y / scale;

    if (has_face < 0.5) {
        vec4 back_c = pick(q);
        back_c.rgb *= 1.0 - 0.12 * (1.0 - turn);
        return back_c;
    }

    // 2.5D spherical face parallax: nose, eyes and lips rotate forward across cheeks & hair.
    vec2 middle = mix((eyes[0].xy + eyes[1].xy) * 0.5, mouth.xy, 0.42);
    float face_depth = exp(-dot(q - middle, q - middle) * scale * scale / 6800.0);
    q -= vec2(head_look.x * 13.0, head_look.y * 9.0) * face_depth / scale;

    vec2 straight_cs = vec2(face_rot.x, -face_rot.y);
    vec2 back_cs = face_rot;

    // Expressive eyebrows ( strictly above eye sockets so lashes never distort ).
    for (int i = 0; i < 2; i++) {
        vec2 eb = apply_rot(straight_cs, q - eyes[i].xy) / eyes[i].zw;
        if (eb.y < -1.02 && eb.y > -2.45 && abs(eb.x) < 1.45) {
            float bx = exp(-eb.x * eb.x * 1.15);
            float by = exp(-pow((eb.y + 1.62) / 0.36, 2.0)) * smoothstep(-1.02, -1.24, eb.y);
            float mask = bx * by;
            float inner_sign = (i == 0) ? 1.0 : -1.0;
            float inner = eb.x * inner_sign;
            float raise = max(brow, 0.0) * (1.0 - 0.25 * eb.x * eb.x);
            float worry = max(-brow, 0.0);
            float dy_brow = (-raise * 0.25 + worry * (0.13 - 0.26 * inner)) * eyes[i].w * mask;
            float dx_brow = -worry * inner_sign * 0.08 * eyes[i].z * mask;
            q -= apply_rot(back_cs, vec2(dx_brow, dy_brow));
        }
    }

    vec4 lid_color = vec4(0.0);
    vec4 mouth_color = vec4(0.0);
    float corneal_glint = 0.0;
    float cheek_blush = 0.0;

    // Realistic eyes: sclera-contained iris glide, wet corneal glint, upper-lid gaze follow,
    // happy Duchenne lower-lid squint, and 3D-shaded eyelids + curved lashes.
    for (int i = 0; i < 2; i++) {
        vec2 e = apply_rot(straight_cs, q - eyes[i].xy) / eyes[i].zw;
        float r = dot(e, e);
        if (r > 2.3) continue;
        float soft = max(pixel / scale / eyes[i].w, 0.035);
        float socket = 1.0 - smoothstep(0.95 - soft, 1.03 + soft, length(e * vec2(1.04, 1.02)));

        float down_follow = max(look.y, 0.0) * 0.22;
        float open_arch = (-1.04 + down_follow) * (1.0 - 0.28 * e.x * e.x);
        // Happy squinting blinks curve gently, while normal blinks meet the lower lid cleanly.
        float happy_curve = clamp(smile, 0.0, 1.0) * 0.22;
        float closed_arch = (0.93 - 0.10 * happy_curve) - (0.24 - 0.36 * happy_curve) * e.x * e.x;
        float upper_lid = mix(open_arch, closed_arch, blink);
        float lid_active = smoothstep(0.01, 0.12, blink + down_follow * 0.8);

        if (lid_active > 0.005 && socket > 0.005) {
            // Preserve the natural upper socket crease at the top & shade with warm 3D curvature.
            float top_feather = smoothstep(-1.02, -0.68, e.y);
            float sphere = (0.85 + 0.15 * (1.0 - 0.72 * e.x * e.x))
                         * mix(0.84, 0.98, smoothstep(-0.95, 0.55, e.y));
            vec3 base_skin = skin_color * vec3(0.94, 0.87, 0.83);
            vec3 tone = base_skin * sphere;
            tone = mix(tone, base_skin * vec3(1.01, 0.81, 0.77), 0.38 * smoothstep(-0.1, 0.82, e.y));

            float closed = socket * top_feather
                         * (1.0 - smoothstep(upper_lid - soft, upper_lid + soft, e.y))
                         * lid_active;
            float outer = e.x * ((i == 0) ? -1.0 : 1.0);
            float lash_w = mix(0.08, 0.145, smoothstep(-0.6, 0.85, outer));
            float lash = (1.0 - smoothstep(lash_w * 0.45, lash_w + soft, abs(e.y - upper_lid)))
                       * (1.0 - smoothstep(0.86, 1.04, abs(e.x)))
                       * smoothstep(0.06, 0.22, blink);
            vec3 lash_rgb = vec3(0.11, 0.055, 0.045);
            float a_top = max(closed, lash * 0.96);
            if (a_top > lid_color.a) {
                lid_color = vec4(mix(tone, lash_rgb, clamp(lash * 1.15, 0.0, 1.0)), a_top);
            }
        }

        // Duchenne happy smile lower-lid cheek push.
        if (smile > 0.08 && blink < 0.85 && socket > 0.005) {
            float lower_lid = 0.98 - 0.22 * e.x * e.x - smile * 0.20 * (1.0 - 0.45 * e.x * e.x);
            float cov_bot = socket
                * smoothstep(lower_lid - soft * 1.3, lower_lid + soft * 1.3, e.y)
                * smoothstep(0.08, 0.45, smile)
                * (1.0 - blink);
            if (cov_bot > 0.005) {
                vec3 cheek_tone = skin_color * vec3(1.01, 0.84, 0.80);
                lid_color = vec4(
                    mix(lid_color.rgb, cheek_tone, cov_bot / max(lid_color.a + cov_bot, 0.001)),
                    max(lid_color.a, cov_bot)
                );
            }
        }

        // Calibrated human foveal iris shift: compensates for pre-drawn gaze bias and clamps
        // eye-in-socket angle so irises never roll unnaturally into white-sclera corners.
        vec2 eye_aim = clamp(look, vec2(-0.50, -0.38), vec2(0.50, 0.42));
        vec2 eye_shift = eye_aim - eye_bias;
        vec2 gp = (e - (vec2(-0.22, -0.24) + eye_aim * 0.09)) / vec2(0.11, 0.09);
        corneal_glint = max(corneal_glint, exp(-dot(gp, gp) * 2.2) * socket * (1.0 - blink));

        // Soft rosy Pixar cheek-blush zone right below each outer cheekbone.
        if (blush > 0.01) {
            float outer_sign = (i == 0) ? -1.0 : 1.0;
            vec2 bc = (e - vec2(outer_sign * 0.44, 1.54)) / vec2(0.82, 0.58);
            cheek_blush = max(cheek_blush, exp(-dot(bc, bc) * 1.6));
        }

        float inside = clamp(1.0 - r, 0.0, 1.0);
        q -= eye_shift * vec2(0.26, 0.21) * eyes[i].zw * inside * inside * 1.38;
    }

    // Mouth: subtle smile/worry corner curvature + vowel-shaped articulated jaw & teeth/tongue.
    vec2 m = apply_rot(straight_cs, q - mouth.xy) / mouth.zw;
    if (abs(m.x) < 1.35 && abs(m.y) < 4.2) {
        float corner = smoothstep(0.25, 0.95, abs(m.x)) * exp(-dot(m * vec2(0.75, 0.6), m * vec2(0.75, 0.6)));
        m.y += smile * 0.24 * corner;

        float width = mix(0.54, 0.82, clamp(vowel * 0.5 + 0.5, 0.0, 1.0));
        if (talk > 0.018 && abs(m.x) < width + 0.08) {
            float soft = max(pixel / scale / mouth.w, 0.05);
            float xn = clamp(abs(m.x) / width, 0.0, 1.0);
            float round_ends = sqrt(max(1.0 - xn * xn, 0.0));
            float gap = talk * 1.55 * round_ends;
            float seam = 0.12 - 0.42 * m.x * m.x;
            float y = m.y - seam;
            float open = smoothstep(-soft, soft, y)
                       * (1.0 - smoothstep(gap - soft, gap + soft, y))
                       * smoothstep(0.02, 0.26, gap);

            float yn = clamp(y / max(gap, 0.01), 0.0, 1.0);
            vec3 cavity = vec3(0.23, 0.055, 0.065);
            vec3 tongue = vec3(0.76, 0.35, 0.36);
            float tongue_mask = smoothstep(0.42, 0.78, yn) * (1.0 - 0.35 * xn * xn);
            vec3 inside_rgb = mix(cavity, tongue, tongue_mask);

            // Subtle upper ivory teeth gleam when mouth opens clearly.
            float teeth_mask = (1.0 - smoothstep(0.16, 0.28, yn))
                             * (1.0 - smoothstep(0.68, 0.86, xn))
                             * smoothstep(0.36, 0.62, gap);
            vec3 teeth_rgb = vec3(0.95, 0.91, 0.88) * mix(0.82, 1.0, smoothstep(0.0, 0.14, yn));
            inside_rgb = mix(inside_rgb, teeth_rgb, teeth_mask);

            mouth_color = vec4(inside_rgb, open);
            // Lower lip and chin drop naturally with jaw opening.
            if (y > 0.0) {
                m.y -= min(gap, y) * smoothstep(4.2, 0.85, m.y);
            }
        }
        q = mouth.xy + apply_rot(back_cs, m * mouth.zw);
    }

    vec4 c = pick(q);
    // Warm subsurface rosy cheek blush (masked strictly to warm skin so hair strands stay brown).
    if (blush > 0.01 && cheek_blush > 0.005) {
        float skin_mask = smoothstep(0.35, 0.62, c.r - c.b * 0.45)
                        * smoothstep(0.35, 0.58, dot(c.rgb, vec3(0.333)));
        float glow = blush * cheek_blush * skin_mask * 0.34;
        c.rgb = mix(c.rgb, vec3(0.98, 0.40, 0.43) * c.a, glow);
    }
    // Apply wet corneal glint only over dark iris/pupil pixels not covered by eyelids.
    float iris_dark = 1.0 - smoothstep(0.14, 0.34, dot(c.rgb, vec3(0.333)));
    c.rgb += vec3(0.26, 0.25, 0.24) * corneal_glint * iris_dark * (1.0 - lid_color.a) * c.a;

    // Premultiplied-safe facial overlays + subtle 3D wrap shading during spins.
    c.rgb = mix(c.rgb, mouth_color.rgb * c.a, mouth_color.a);
    c.rgb = mix(c.rgb, lid_color.rgb * c.a, lid_color.a);
    c.rgb *= 1.0 - 0.12 * (1.0 - turn);
    return c;
}

void main() {
    vec2 p = vec2(uv.x * half_view.x, (uv.y + 1.0) * half_view.y - 14.0);
    vec4 c = sali(p);
    // Soft ambient-occlusion contact shadow on the floor (fades out as she is lifted into the air).
    float wide = mix(1.0, 1.42, smoothstep(0.95, 0.85, scale));
    vec2 s = (p - vec2(shift + hip * 0.15, 6.0)) / vec2(205.0 * wide, 16.0);
    float shadow = 0.40 * ground_shadow * exp(-dot(s, s) * 1.55) / (1.0 + lift * 0.022);
    color = c + vec4(0.0, 0.0, 0.0, shadow) * (1.0 - c.a);
}
