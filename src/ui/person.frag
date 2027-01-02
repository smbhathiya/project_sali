#version 330
// Brings Sali's 3D character artwork to life with 2.5D depth parallax, anatomical breathing,
// contrapposto hip sway, spring hair physics, brow expressions, soft eyelids, wet eye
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
uniform vec2 eye_bias;      // painted gaze of this picture, or where a drawn iris rests
uniform float iris;         // size of the iris to draw, 0 where the picture has its own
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

uniform sampler2D cup_arm;  // a forearm, upright, and the coffee beside it
uniform float cup_y;        // height of the coffee in her picture, 0 without one
uniform vec4 cup_pose;      // elbow (xy, in pixels of her picture), turn of the forearm and of the wrist

vec2 apply_rot(vec2 cs, vec2 v) {
    return vec2(cs.x * v.x - cs.y * v.y, cs.y * v.x + cs.x * v.y);
}

vec4 pick(vec2 q) {
    vec2 t = q / vec2(1024.0, 1536.0);
    if (t != clamp(t, 0.0, 1.0)) return vec4(0.0);
    // Assets are 640 x 960 (640 / 1024 = 0.625); explicit LOD avoids warp mipmap seams.
    return textureLod(art, t, max(log2(pixel / scale * 0.625), 0.0));
}

// A round brown iris. `d` is the place in it, 1 at its rim, and `aa` the size of a pixel there.
vec4 iris_color(vec2 d, float aa) {
    float r = length(d);
    float a = atan(d.y, d.x);
    // Light falls in from above and glows at the bottom, as in a glass ball.
    float glow = smoothstep(-0.7, 0.95, d.y);
    float rays = 0.5 + 0.5 * sin(a * 23.0 + sin(a * 7.0) * 2.0);
    vec3 c = mix(vec3(0.235, 0.110, 0.055), vec3(0.590, 0.330, 0.150), glow);
    c *= 0.93 + 0.12 * rays * smoothstep(0.55, 0.75, r);
    c = mix(c, vec3(0.120, 0.050, 0.030), smoothstep(0.80, 0.97, r));
    c = mix(vec3(0.030, 0.016, 0.014), c, smoothstep(0.60 - aa, 0.67 + aa, r));
    vec2 g = (d - vec2(0.30, -0.38)) / vec2(0.17, 0.155);
    c = mix(c, vec3(0.97, 0.97, 1.0), 1.0 - smoothstep(0.75, 1.15 + aa * 3.0, length(g)));
    g = (d - vec2(-0.30, 0.36)) / vec2(0.15, 0.10);
    c += vec3(0.16, 0.10, 0.06) * exp(-dot(g, g));
    return vec4(c, 1.0 - smoothstep(1.0 - aa, 1.0 + aa, r));
}

// How much of a lash is at `e`, in half sizes of the eye from its middle.
float lashes(vec2 e, float side, float down, float aspect) {
    // The rim of the lid: thin at her nose, fuller towards the outer corner.
    float lid_y = mix(-1.06, 0.58, down) * sqrt(max(1.0 - e.x * e.x / 1.16, 0.0));
    float outward = -e.x * side;
    float thick = mix(0.045, 0.115, smoothstep(-1.05, 0.55, outward)) * (1.0 - smoothstep(0.75, 1.12, outward) * 0.6);
    float line = (1.0 - smoothstep(thick - 0.03, thick + 0.03, abs(e.y - lid_y - thick * 0.35)))
               * (1.0 - smoothstep(0.98, 1.08, abs(e.x)));
    // Fine lashes along it, longer on the outside. They swing from up to down as it shuts,
    // each one bent a little and thin at its tip.
    float swing = smoothstep(0.15, 0.85, down);
    for (int n = 0; n < 13; n++) {
        float at = -0.62 + 0.138 * float(n);
        vec2 root = vec2(-side * at, mix(-1.06, 0.58, down) * sqrt(max(1.0 - at * at / 1.16, 0.0)));
        float reach = mix(0.13, 0.40, smoothstep(-0.8, 0.8, at)) * (0.90 + 0.10 * cos(float(n) * 2.4));
        vec2 to = vec2(-side * mix(0.02, 0.62, smoothstep(-0.5, 1.05, at)), mix(-0.95, 0.80, swing)) * reach;
        float along = clamp(dot(e - root, to) / dot(to, to), 0.0, 1.0);
        vec2 bent = to * along + vec2(-side * 0.10, -0.16 * swing) * reach * along * along;
        float d = length((e - root - bent) * vec2(aspect, 1.0));
        float w = 0.040 * (1.0 - 0.8 * along);
        line = max(line, (1.0 - smoothstep(w - 0.015, w + 0.02, d)) * (1.0 - 0.45 * along));
    }
    return line;
}

vec4 pick_cup(vec2 t, vec2 from, vec2 to) {
    if (t != clamp(t, from, to)) return vec4(0.0);
    return textureLod(cup_arm, t / vec2(660.0, 680.0), max(log2(pixel / scale * 1.25), 0.0));
}

// A forearm turns about the elbow, and the hand about the wrist.
vec4 forearm(vec2 q) {
    vec2 d = (q - cup_pose.xy) * 2.0;
    d = apply_rot(vec2(cos(cup_pose.z), -sin(cup_pose.z)), d);
    float bend = cup_pose.w * smoothstep(205.0, 295.0, -d.y);
    d.y += 250.0;
    d = apply_rot(vec2(cos(bend), -sin(bend)), d);
    return pick_cup(d + vec2(170.0, 290.0), vec2(1.0), vec2(438.0, 678.0));
}

// The coffee in the middle, and a hand from each side around it.
vec4 cup(vec2 q) {
    q *= 0.625;
    vec4 c = pick_cup((q - vec2(319.0, cup_y)) * 2.0 + vec2(550.0, 140.0), vec2(446.0, 2.0), vec2(658.0, 278.0));
    vec4 near = forearm(vec2(638.0 - q.x, q.y));
    c = near + c * (1.0 - near.a);
    near = forearm(q);
    return near + c * (1.0 - near.a);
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

    vec4 held = cup_y > 0.5 ? cup(q) : vec4(0.0);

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

    // 2.5D spherical face parallax: wide smooth dome so left and right eyes never squash
    // differentially against each other when turning her head toward the cursor.
    vec2 middle = mix((eyes[0].xy + eyes[1].xy) * 0.5, mouth.xy, 0.42);
    float face_depth = exp(-dot(q - middle, q - middle) * scale * scale / 26000.0);
    q -= vec2(head_look.x * 6.5, head_look.y * 4.5) * face_depth / scale;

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

    vec4 mouth_color = vec4(0.0);
    float corneal_glint = 0.0;
    float cheek_blush = 0.0;
    float lid = 0.0;
    vec3 lid_rgb = vec3(0.0);
    float lash = 0.0;
    vec4 ball = vec4(0.0);
    float ball_shade = 1.0;

    // Eyes: the irises follow `look`, with a wet glint, and the lids close over them.
    for (int i = 0; i < 2; i++) {
        vec2 e = apply_rot(straight_cs, q - eyes[i].xy) / eyes[i].zw;
        float r = dot(e, e);
        if (r > 2.4) continue;
        float soft = max(pixel / scale / eyes[i].w, 0.035);
        float socket = 1.0 - smoothstep(0.95 - soft, 1.03 + soft, length(e * vec2(1.04, 1.02)));

        // Soft rosy Pixar cheek-blush zone right below each outer cheekbone.
        if (blush > 0.01) {
            float outer_sign = (i == 0) ? -1.0 : 1.0;
            vec2 bc = (e - vec2(outer_sign * 0.44, 1.54)) / vec2(0.82, 0.58);
            cheek_blush = max(cheek_blush, exp(-dot(bc, bc) * 1.6));
        }

        // Parallel converged iris glide (fades smoothly out as eyelids close).
        float open_eye = 1.0 - smoothstep(0.18, 0.75, blink);
        vec2 eye_aim = clamp(look, vec2(-1.0), vec2(1.0)) * vec2(0.19, 0.14);
        vec2 eye_shift = clamp(eye_aim - eye_bias * 0.28, vec2(-0.21, -0.16), vec2(0.22, 0.16)) * open_eye;
        vec2 gp = (e - (vec2(-0.22, -0.24) + eye_shift * 0.45)) / vec2(0.11, 0.09);
        corneal_glint = max(corneal_glint, exp(-dot(gp, gp) * 2.2) * socket * (1.0 - smoothstep(0.15, 0.55, blink)));

        if (iris > 0.0) {
            // Both eyes look the same way. The far eye of a turned head is seen narrower.
            float narrow = pow(min(eyes[i].z / max(eyes[0].z, eyes[1].z), 1.0), 0.7);
            vec2 rest = eye_bias + clamp(look, vec2(-1.0), vec2(1.0)) * vec2(0.24, 0.17);
            float size = iris * eyes[i].w;
            vec2 d = (e - rest) * eyes[i].zw / (size * vec2(narrow, 1.0));
            vec4 drawn = iris_color(d, max(pixel / scale / size, 0.02) * 0.75);
            if (r < 1.7) {
                ball = drawn;
                // The upper lid and its lashes throw a shadow on the eyeball.
                float top = -0.86 * sqrt(max(1.0 - e.x * e.x / 1.1, 0.0));
                ball_shade = mix(0.58, 1.0, smoothstep(0.0, 0.42, e.y - top));
            }
            corneal_glint = 0.0;
        } else if (r < 1.0 && open_eye > 0.01) {
            float inside = 1.0 - r;
            q -= apply_rot(back_cs, eye_shift * eyes[i].zw) * (inside * inside);
        }

        // The lid comes down as a smooth curve in the colour of the skin around this eye.
        if (blink > 0.015) {
            float side = (i == 0) ? 1.0 : -1.0;            // towards her nose
            float edge = max(pixel / scale / eyes[i].w, 0.03);
            // The far eye of a turned head is a smaller one, so its lid is too.
            float far = smoothstep(0.95, 0.80, eyes[i].z / max(eyes[0].z, eyes[1].z));
            vec2 whole = e;
            e = (e - vec2(0.05 * side, 0.06) * far) / mix(vec2(1.0), vec2(0.90, 0.80), far);
            float round_eye = sqrt(max(1.0 - e.x * e.x / 1.16, 0.0));
            // Most blinks go to about 0.9: the eye has to be quite shut by then.
            float down = min(blink / 0.84, 1.0);
            float lid_y = mix(-1.06, 0.58, down) * round_eye;
            // Wider on the outside, where the painted lashes sweep out.
            vec2 wide = (whole - vec2(0.0, 0.04)) / vec2(mix(mix(1.44, 1.30, far), 1.32, smoothstep(-0.9, 0.3, whole.x * side)), whole.y < 0.0 ? mix(1.52, 1.40, far) : 1.66);
            float around = 1.0 - smoothstep(mix(0.84, 0.90, far), 1.05, length(wide));
            // The lower lid rises to meet it, so the eye never looks see-through.
            float shut = smoothstep(0.60, 0.98, down);
            float low_y = mix(1.45, 0.50, shut) * max(round_eye, 0.35);
            float below = smoothstep(low_y - edge, low_y + edge, e.y) * smoothstep(0.50, 0.65, down);
            float above = 1.0 - smoothstep(lid_y - edge, lid_y + edge, e.y);
            // The painted lashes beside the eye go as soon as the lid comes down.
            float beside = smoothstep(0.96, 1.08, -e.x * side) * smoothstep(0.25, 0.45, down);
            float cover = around * max(max(above, below), max(beside, smoothstep(0.90, 1.0, down))) * smoothstep(0.015, 0.14, blink);

            // Her own skin from all around the eye, the nearest the most, so that no edge shows.
            // Hair, eyebrows and lashes are left out.
            vec4 nose = pick(eyes[i].xy + apply_rot(back_cs, vec2(side * 1.45, 0.25) * eyes[i].zw));
            vec3 bridge = nose.rgb / max(nose.a, 0.01);
            vec3 skin = bridge * 0.002;
            float sum = 0.002;
            for (int n = 0; n < 16; n++) {
                float turn_by = float(n) * 0.3926991;
                vec2 at = vec2(cos(turn_by), sin(turn_by)) * vec2(1.46, 1.48);
                vec4 near = pick(eyes[i].xy + apply_rot(back_cs, at * eyes[i].zw));
                vec3 tone = near.rgb / max(near.a, 0.01);
                float bare = near.a * smoothstep(0.76, 0.88, tone.g / max(bridge.g, 0.01));
                vec2 away = whole - at;
                float weight = bare / pow(dot(away, away) + 0.05, 2.0);
                skin += tone * weight;
                sum += weight;
            }
            skin /= sum;
            // Round like the eye beneath it: a soft warm crease at the top, light on the bulge,
            // and a little shade above and below the lashes.
            float way = clamp((e.y + round_eye) / max(lid_y + round_eye, 0.05), -0.5, 1.5);
            float middle_eye = smoothstep(0.15, 0.75, round_eye);
            float crease = exp(-pow((e.y + 1.02 * round_eye) / 0.17, 2.0)) * middle_eye;
            float bulge = exp(-pow((way - 0.52) / 0.30, 2.0)) * middle_eye;
            float shade = exp(-pow((e.y - lid_y) / 0.26, 2.0)) * middle_eye;
            skin *= mix(vec3(1.0), vec3(0.93, 0.84, 0.80), crease * smoothstep(0.1, 0.5, down));
            skin *= mix(vec3(1.0), vec3(1.035, 1.045, 1.05), bulge);
            skin *= mix(vec3(1.0), vec3(0.93, 0.85, 0.82), shade);
            lid_rgb = mix(lid_rgb, skin, step(lid, cover));
            lid = max(lid, cover);

            // Her lashes are finer than a screen pixel, so they are looked at in eight places inside
            // it. Otherwise they would break into dots, and the rim into steps.
            float line = 0.0;
            if (e.y > min(lid_y, 0.0) - 0.75 && e.y < max(lid_y, 0.0) + 0.75) {
                vec2 dot_size = pixel / scale / eyes[i].zw;
                for (int k = 0; k < 8; k++) {
                    vec2 inside_px = vec2(float(k) + 0.5, mod(float(k) * 3.0, 8.0) + 0.5) / 8.0 - 0.5;
                    line += lashes(e + inside_px * dot_size * 1.25, side, down, eyes[i].z / eyes[i].w);
                }
                line /= 8.0;
            }
            lash = max(lash, line * smoothstep(0.05, 0.30, blink));
        }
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
    if (iris > 0.0) {
        // Only the white of an eye is this grey, so lids and lashes stay in front.
        float white = smoothstep(0.72, 0.84, c.b / max(c.r, 0.01)) * smoothstep(0.10, 0.30, c.r);
        vec3 eyeball = mix(c.rgb, ball.rgb * c.a, ball.a) * ball_shade;
        c.rgb = mix(c.rgb, eyeball, white);
    }
    // Warm subsurface rosy cheek blush (masked strictly to warm skin so hair strands stay brown).
    if (blush > 0.01 && cheek_blush > 0.005) {
        float skin_mask = smoothstep(0.35, 0.62, c.r - c.b * 0.45)
                        * smoothstep(0.35, 0.58, dot(c.rgb, vec3(0.333)));
        float glow = blush * cheek_blush * skin_mask * 0.34;
        c.rgb = mix(c.rgb, vec3(0.98, 0.40, 0.43) * c.a, glow);
    }
    // Apply wet corneal glint only over dark iris/pupil pixels when eyes are open.
    float iris_dark = 1.0 - smoothstep(0.14, 0.34, dot(c.rgb, vec3(0.333)));
    c.rgb += vec3(0.26, 0.25, 0.24) * corneal_glint * iris_dark * c.a;

    c.rgb = mix(c.rgb, lid_rgb * c.a, lid);
    c.rgb = mix(c.rgb, vec3(0.17, 0.085, 0.07) * c.a, lash * 0.92);
    c.rgb = mix(c.rgb, mouth_color.rgb * c.a, mouth_color.a);
    c = held + c * (1.0 - held.a);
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
