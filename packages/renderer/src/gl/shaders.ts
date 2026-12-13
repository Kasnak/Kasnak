// GLSL ES 3.00 sources.
//
// Geometry: every segment is one instance. A static 8-vertex "corner" buffer describes two quads
// (shadow quad, then thread quad); the vertex shader stretches them along the segment and pads
// them so a capsule (segment with round ends) fits inside. The fragment shaders compute the
// distance to the segment analytically, which gives round ends and anti-aliasing without MSAA.
//
// Attribute locations are fixed with layout qualifiers so one VAO per layer works with every
// program:  0 = a_corner (vec3: along 0|1, side -1|+1, quad 0 shadow|1 thread)
//           1 = a_seg    (vec4: x0, y0, x1, y1 in mm; per instance)
//           2 = a_color  (vec4: normalized RGBA8; per instance)
//           3 = a_run    (float: run number, see segments.ts; per instance)

import { SPREAD_GLSL } from '../spread';

/**
 * Shared vertex shader of the line program (flat stitches, jumps, loose threads, highlights,
 * overlay). Partial segment: instance `u_partialIndex` ends at `u_partialEnd` (the needle) —
 * this is how fractional progress animates without touching the buffers.
 * Spread (D-96): with `u_spread` the thread half width comes from the instance's alpha byte
 * (`spread.ts`); `u_base` draws the matte bands instead: square ends at the needle points, and
 * instances whose band is not wider than their thread are collapsed. With a depth step in
 * `u_runDepth` the line sits at its run's depth, like the realistic threads.
 */
export const LINE_VS = /* glsl */ `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_corner;
layout(location = 1) in vec4 a_seg;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_run;

uniform float u_base;      // > 0: spread bands
uniform float u_spread;    // > 0: per-instance thread width (alpha byte)
uniform vec2 u_runDepth;   // (run scale, depth step); step 0 = no depth
uniform float u_halfWidthPx;
uniform vec2 u_center;     // view centre, mm
uniform vec2 u_clipPerMm;  // (2 zoom / cssWidth, -2 zoom / cssHeight)
uniform float u_pxPerMm;   // device px per mm
uniform float u_radiusPx;  // quad half-height in device px (half width + AA margin + glow)
uniform vec2 u_offsetPx;   // whole-line offset in device px (loose-thread shadow)
uniform float u_sagPx;     // max sideways sag of loose threads, device px (0 = straight)
uniform int u_partialIndex;
uniform vec2 u_partialEnd; // mm
uniform float u_fadeCount; // > 0: alpha ramps up with gl_InstanceID over this many instances

out vec2 v_local;          // device px: x along the segment from its start, y across it
flat out float v_lenPx;
flat out vec3 v_color;
flat out float v_sag;      // signed sag at the middle of the segment, device px
flat out float v_fade;
flat out float v_halfW;    // spread: band or thread half width, device px
${SPREAD_GLSL}
void main() {
  vec2 p0 = a_seg.xy;
  vec2 p1 = gl_InstanceID == u_partialIndex ? u_partialEnd : a_seg.zw;
  vec2 d = p1 - p0;
  float lenMm = length(d);
  vec2 dir = lenMm > 0.0 ? d / lenMm : vec2(1.0, 0.0);
  vec2 nrm = vec2(-dir.y, dir.x);
  float lenPx = lenMm * u_pxPerMm;
  // Loose threads sag "down" the screen (the side whose normal points to +y).
  float side = (nrm.y > 0.0 || (nrm.y == 0.0 && nrm.x > 0.0)) ? 1.0 : -1.0;
  float sag = side * min(u_sagPx, 0.06 * lenPx);
  vec2 hw = u_spread > 0.0 ? spreadHalfWidths(a_color.a, u_halfWidthPx, u_pxPerMm) : vec2(0.0, u_halfWidthPx);
  float halfW = u_base > 0.0 ? hw.x : hw.y;
  float radius = u_base > 0.0 ? (hw.x > hw.y ? hw.x + 1.0 : 0.0) : (u_spread > 0.0 ? hw.y + 1.0 : u_radiusPx);
  float cap = u_base > 0.0 ? 0.0 : radius;
  float along = mix(-cap, lenPx + cap, a_corner.x);
  float across = a_corner.y * (radius + abs(sag));
  vec2 world = p0 + (dir * along + nrm * across + u_offsetPx) / u_pxPerMm;
  float z = u_runDepth.y > 0.0 ? (1.0 - (floor(a_run * u_runDepth.x) + 1.0) * u_runDepth.y) * 2.0 - 1.0 : 0.0;
  gl_Position = vec4((world - u_center) * u_clipPerMm, z, 1.0);
  v_local = vec2(along, across);
  v_lenPx = lenPx;
  v_color = a_color.rgb;
  v_sag = sag;
  v_fade = u_fadeCount > 0.0 ? (float(gl_InstanceID) + 1.0) / u_fadeCount : 1.0;
  v_halfW = halfW;
}
`;

/** Line fragment shader: solid, dashed, sagging, shaded or glowing capsule. Premultiplied. */
export const LINE_FS = /* glsl */ `#version 300 es
precision highp float;
in vec2 v_local;
flat in float v_lenPx;
flat in vec3 v_color;
flat in float v_sag;
flat in float v_fade;
flat in float v_halfW;

uniform float u_halfWidthPx; // line half width, device px (>= 0.5)
uniform vec4 u_override;     // rgb + weight; weight 0 = instance colour, 1 = override colour
uniform float u_alpha;       // global opacity
uniform vec2 u_dash;         // (on length, period) in device px; period 0 = solid
uniform float u_glowPx;      // > 0: draw a soft halo of this radius instead of the line
uniform float u_shade;       // 0..1: round-thread shading (darker rims, small highlight)
uniform float u_base;        // > 0: spread band (D-96): matte, a shade darker, square ends
uniform float u_spread;      // > 0: per-instance thread half width (v_halfW)

out vec4 o_color;

// Thread seen between the threads on top: in their shade.
const float BASE_SHADE = 0.78;

void main() {
  if (u_base > 0.0) {
    float b = clamp(v_halfW + 0.5 - abs(v_local.y), 0.0, 1.0) * u_alpha;
    if (b < 0.002) discard;
    o_color = vec4(v_color * BASE_SHADE * b, b);
    return;
  }
  float hwPx = u_spread > 0.0 ? v_halfW : u_halfWidthPx;
  float t = clamp(v_local.x, 0.0, v_lenPx);
  float u = v_lenPx > 0.0 ? t / v_lenPx : 0.0;
  float centre = v_sag * 4.0 * u * (1.0 - u);  // parabolic sag, 0 at both ends
  float across = v_local.y - centre;
  float dist = length(vec2(v_local.x - t, across));
  float cov;
  if (u_glowPx > 0.0) {
    float g = 1.0 - clamp((dist - hwPx) / u_glowPx, 0.0, 1.0);
    cov = g * g;
  } else {
    cov = clamp(hwPx + 0.5 - dist, 0.0, 1.0);
  }
  if (u_dash.y > 0.0) {
    float m = mod(v_local.x, u_dash.y);
    cov *= clamp(u_dash.x - m + 0.5, 0.0, 1.0);
  }
  float a = cov * u_alpha * v_fade;
  if (a < 0.002) discard;
  vec3 rgb = mix(v_color, u_override.rgb, u_override.a);
  if (u_shade > 0.0) {
    float s = clamp(across / max(hwPx, 0.5), -1.0, 1.0);
    float crown = sqrt(1.0 - s * s);
    // Spread threads overlap: a highlight centred across keeps them alike whichever way they were sewn.
    float tilt = u_spread > 0.0 ? 0.0 : 0.25;
    vec3 lit = rgb * (0.55 + 0.5 * crown) + vec3(0.35) * pow(max(crown - tilt * s, 0.0), 12.0);
    rgb = mix(rgb, lit, u_shade);
  }
  o_color = vec4(rgb * a, a);
}
`;

/** Realistic thread vertex shader: shadow quad + thread quad per instance. */
export const THREAD_VS = /* glsl */ `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_corner;
layout(location = 1) in vec4 a_seg;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_run;

uniform vec2 u_center;
uniform vec2 u_clipPerMm;
uniform float u_pxPerMm;
uniform float u_halfWidthPx;     // thread half width, device px
uniform float u_spread;          // > 0: per-instance thread width (alpha byte, D-96)
uniform vec2 u_shadowOffsetPx;   // device px (x right, y down)
uniform float u_shadowBlurPx;
uniform vec2 u_runDepth;         // (run scale, depth step): depth = 1 - (floor(run * scale) + 1) * step
uniform int u_partialIndex;      // this instance ends at u_partialEnd (fractional progress)
uniform vec2 u_partialEnd;       // mm
uniform int u_instanceBase;      // index of instance 0 in the layer (keeps seeds stable in sub-ranges)

out vec2 v_local;
flat out float v_lenPx;
flat out vec3 v_color;
flat out vec2 v_dir;
flat out float v_shadow;
flat out float v_seed;
flat out float v_halfW;
${SPREAD_GLSL}
float hash(uint x) {
  x ^= x >> 16u; x *= 0x7feb352du;
  x ^= x >> 15u; x *= 0x846ca68bu;
  x ^= x >> 16u;
  return float(x) * (1.0 / 4294967295.0);
}

void main() {
  vec2 p1 = gl_InstanceID == u_partialIndex ? u_partialEnd : a_seg.zw;
  vec2 d = p1 - a_seg.xy;
  float lenMm = length(d);
  vec2 dir = lenMm > 0.0 ? d / lenMm : vec2(1.0, 0.0);
  vec2 nrm = vec2(-dir.y, dir.x);
  float lenPx = lenMm * u_pxPerMm;
  bool shadow = a_corner.z < 0.5;
  float halfW = u_spread > 0.0 ? spreadHalfWidths(a_color.a, u_halfWidthPx, u_pxPerMm).y : u_halfWidthPx;
  float r = halfW + 1.0 + (shadow ? u_shadowBlurPx : 0.0);
  float along = mix(-r, lenPx + r, a_corner.x);
  float across = a_corner.y * r;
  vec2 offPx = dir * along + nrm * across;
  if (shadow) offPx += u_shadowOffsetPx;
  vec2 world = a_seg.xy + offPx / u_pxPerMm;
  // Later runs are nearer. A shadow sits half a step behind its own run, so with LEQUAL it lands
  // on the fabric and on earlier runs but never on stitches of its own run.
  float depth = 1.0 - (floor(a_run * u_runDepth.x) + 1.0) * u_runDepth.y;
  if (shadow) depth += 0.5 * u_runDepth.y;
  gl_Position = vec4((world - u_center) * u_clipPerMm, depth * 2.0 - 1.0, 1.0);
  v_local = vec2(along, across);
  v_lenPx = lenPx;
  v_color = a_color.rgb;
  v_dir = dir;
  v_shadow = shadow ? 1.0 : 0.0;
  v_seed = hash(uint(gl_InstanceID + u_instanceBase) * 2654435761u + 1013904223u);
  v_halfW = halfW;
}
`;

/**
 * Realistic thread fragment shader.
 *
 * The thread is a cylinder lying on the fabric; its round caps are where it dives into the fabric.
 * - Diffuse: wrapped Lambert on the cross-section normal from a nearly overhead light, so every
 *   thread has a bright crown and darker rims (the grooves between neighbouring threads).
 * - Fibre sheen (Kajiya-Kay style): proportional to sin(thread direction, half vector) of a
 *   lower light from the top left. Stitches across the light shine, stitches pointing at it stay
 *   matte; this is what makes satin columns and fills change brightness with their angle.
 * - A tight highlight centred on the crown (centred so overlapping satin threads cannot hide it
 *   on one side of a column), also scaled by the stitch direction.
 * - Two-ply twist when a ply is several pixels long: helical grooves, ply bulges that tilt the
 *   normal, fibres tilted by the twist angle (diagonal glints), faint fibre striations.
 * - Penetration ends darkened (ambient occlusion), small per-stitch brightness variation.
 * - Zoomed out (u_detail -> 0) everything converges to the cross-section average of the same
 *   model (colour * 0.93 + directional sheen), so brightness does not jump while zooming.
 * Shadow quads (v_shadow = 1) output a soft black capsule offset towards the bottom right.
 */
export const THREAD_FS = /* glsl */ `#version 300 es
precision highp float;
in vec2 v_local;
flat in float v_lenPx;
flat in vec3 v_color;
flat in vec2 v_dir;
flat in float v_shadow;
flat in float v_seed;

flat in float v_halfW;     // thread half width, device px (spread: per instance)
uniform float u_spread;
uniform float u_pxPerMm;
uniform float u_alpha;
uniform float u_detail;      // 0..1 shading detail (thread width in px)
uniform float u_texDetail;   // 0..1 twist texture detail
uniform float u_shadowBlurPx;
uniform float u_shadowAlpha;
uniform vec4 u_override;     // rgb + weight: replaces the thread colour (selection overlay)

out vec4 o_color;

// Directions use world axes: x right, y down, z towards the viewer.
const vec3 LIGHT = vec3(-0.12, -0.16, 0.98);       // diffuse light: nearly overhead, slightly top-left
const vec3 HALF_VEC = vec3(-0.247, -0.329, 0.911); // sheen: normalize(L + V), L = (-0.45, -0.6, 0.66)
const float PITCH_MM = 1.5;  // one full twist of the two plies
const float PLIES = 2.0;
const float TWIST_ANGLE = 0.45; // fibre tilt from the thread axis, radians
const float PI = 3.14159265;

void main() {
  float t = clamp(v_local.x, 0.0, v_lenPx);
  vec2 off = vec2(v_local.x - t, v_local.y);
  float dist = length(off);

  if (v_shadow > 0.5) {
    float a = (1.0 - smoothstep(v_halfW - u_shadowBlurPx, v_halfW + u_shadowBlurPx, dist))
              * u_shadowAlpha * u_alpha;
    if (a < 0.003) discard;
    o_color = vec4(0.0, 0.0, 0.0, a);
    return;
  }

  float cov = clamp(v_halfW + 0.5 - dist, 0.0, 1.0);
  float alpha = cov * u_alpha;
  if (alpha < 0.002) discard;

  // sRGB -> linear with 2.2, back with 2.0 (sqrt): slightly richer colours offset the sheen.
  vec3 base = pow(mix(v_color, u_override.rgb, u_override.a), vec3(2.2));
  base *= 0.94 + 0.12 * v_seed;                   // per-stitch tension / sheen variation
  vec3 sheen = mix(vec3(1.0), base, 0.7);         // highlight colour: white tinted by the thread

  // Fibre sheen (Kajiya-Kay style): a bundle of fibres along T reflects towards the viewer in
  // proportion to sin(T, H). Stitches across the light shine, stitches pointing at it stay
  // matte - this is what makes satin columns change brightness with their direction.
  float tH = dot(v_dir, HALF_VEC.xy);
  float sinTH = sqrt(max(1.0 - tH * tH, 0.0));
  float kkFlat = pow(sinTH, 24.0);
  float p48 = pow(sinTH, 48.0);

  // ---- Zoomed out: average of the detailed model over the cross-section.
  vec3 flatLit = base * 0.93 + sheen * (0.20 * kkFlat + 0.06 * p48);
  if (u_detail <= 0.0) {
    o_color = vec4(sqrt(flatLit) * alpha, alpha);
    return;
  }

  // ---- Detailed: cylinder cross-section.
  vec2 nrm = vec2(-v_dir.y, v_dir.x);
  vec2 q = off / max(v_halfW, 0.5);         // (along, across) on the unit cross-section
  float r2 = min(dot(q, q), 1.0);
  float s = clamp(q.y, -1.0, 1.0);

  // Twist: helical ply grooves (only when a ply is several pixels long).
  float alongMm = v_local.x / u_pxPerMm;
  float theta = asin(s);
  float phase = (alongMm / PITCH_MM + theta / (2.0 * PI)) * PLIES + v_seed * 3.0;
  float f = fract(phase);
  float ply = sin(PI * f);                         // 0 in the groove, 1 on the ply crest
  float slope = cos(PI * f);
  float fibre = sin(alongMm * 40.0 + theta * 6.0 + v_seed * 17.0) * 0.5 + 0.5;

  vec3 N = vec3(v_dir * q.x + nrm * q.y, sqrt(1.0 - r2) + 0.02);
  N += vec3(v_dir, 0.0) * (slope * 0.30 * u_texDetail);
  N = normalize(N);

  // Fibres follow the twist: tilt the tangent around the cylinder by the twist angle.
  // Spread threads: fibres along the axis, so neither half of an overlapped thread glints more.
  float tw = (u_spread > 0.0 ? 0.0 : TWIST_ANGLE) * u_texDetail;
  vec3 C = vec3(nrm * cos(theta), -sin(theta));
  vec3 Tf = normalize(vec3(v_dir, 0.0) * cos(tw) + C * sin(tw));
  float tfh = dot(Tf, HALF_VEC);
  float kk = pow(sqrt(max(1.0 - tfh * tfh, 0.0)), 24.0) * mix(0.55, 1.0, N.z);

  // Spread threads overlap their neighbours: light from straight above lights both rims alike,
  // so the half left showing looks the same whichever way the rows were sewn (no section bands).
  float ndl = dot(N, u_spread > 0.0 ? vec3(0.0, 0.0, 1.0) : LIGHT);
  float diffuse = 0.48 + 0.66 * clamp(ndl * 0.75 + 0.25, 0.0, 1.0);
  // Centre the tight highlight across the thread (overlapping satin threads would otherwise hide
  // it on one side of a column) and keep its strength direction-dependent via p48.
  vec3 n3 = vec3(nrm, 0.0);
  vec3 Hc = normalize(HALF_VEC - n3 * dot(HALF_VEC, n3));
  float nh = max(dot(N, Hc), 0.0);
  float spec = 0.23 * kk + 0.40 * pow(nh, 48.0) * p48;

  float groove = mix(1.0, mix(0.74, 1.0, sqrt(ply)) * mix(0.94, 1.0, fibre), u_texDetail);

  // Penetration ends: the thread dives into the fabric.
  float endMm = min(v_local.x, v_lenPx - v_local.x) / u_pxPerMm;
  float ao = mix(0.6, 1.0, smoothstep(-0.15, 0.28, endMm));

  vec3 lit = base * diffuse * groove * ao + sheen * spec * ao * mix(1.0, 0.35 + 0.65 * ply, u_texDetail);

  vec3 rgb = sqrt(max(mix(flatLit, lit, u_detail), 0.0));
  o_color = vec4(rgb * alpha, alpha);
}
`;

/**
 * Needle / presser-foot marker (simulation): one quad around the needle position. Clean vector
 * look drawn with distance functions: soft drop shadow, translucent foot with an open toe (gap
 * towards +y), ink ring with a contrasting halo, metallic needle dot.
 */
/** Appliqué fabric raster (AP-07): one world-space quad sampling a premultiplied texture. */
export const FABRIC_VS = /* glsl */ `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;   // -1..1 quad
uniform vec2 u_center;
uniform vec2 u_clipPerMm;
uniform vec4 u_rect;                  // min x, min y, width, height (mm)
out vec2 v_uv;
void main() {
  v_uv = a_pos * 0.5 + 0.5;
  vec2 world = u_rect.xy + v_uv * u_rect.zw;
  gl_Position = vec4((world - u_center) * u_clipPerMm, 0.0, 1.0);
}
`;

export const FABRIC_FS = /* glsl */ `#version 300 es
precision mediump float;
in vec2 v_uv;
uniform sampler2D u_tex;
out vec4 o_color;
void main() {
  o_color = texture(u_tex, v_uv);
}
`;

export const NEEDLE_VS = /* glsl */ `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;   // -1..1 quad
uniform vec2 u_center;
uniform vec2 u_clipPerMm;
uniform float u_pxPerMm;
uniform vec2 u_needle;               // mm
uniform float u_extentPx;            // quad half size, device px
out vec2 v_px;                       // device px from the needle (x right, y down)
void main() {
  v_px = a_pos * u_extentPx;
  vec2 world = u_needle + v_px / u_pxPerMm;
  gl_Position = vec4((world - u_center) * u_clipPerMm, 0.0, 1.0);
}
`;

export const NEEDLE_FS = /* glsl */ `#version 300 es
precision highp float;
in vec2 v_px;
uniform float u_ringPx;     // foot ring radius
uniform float u_strokePx;   // ring stroke width
uniform float u_dotPx;      // needle dot radius
uniform float u_scale;      // device px per CSS px
uniform vec3 u_ink;
uniform vec3 u_halo;
out vec4 o_color;

// Premultiplied "over".
vec4 over(vec4 dst, vec3 rgb, float a) { return vec4(rgb * a + dst.rgb * (1.0 - a), a + dst.a * (1.0 - a)); }

float ringDist(vec2 p) {
  float d = abs(length(p) - u_ringPx);
  // Open toe: a gap of ~70 degrees facing +y (towards the operator).
  float ang = atan(p.x, p.y);          // 0 = straight down the screen
  float gap = smoothstep(0.55, 0.62, abs(ang));
  return mix(1e4, d, gap);
}

void main() {
  vec2 p = v_px;
  vec4 c = vec4(0.0);
  float aa = 0.75;
  // Soft shadow of foot ring and needle.
  vec2 sp = p - vec2(1.2, 1.8) * u_scale;
  float sh = max(
    1.0 - smoothstep(0.0, 2.5 * u_scale, ringDist(sp) - u_strokePx * 0.5),
    1.0 - smoothstep(u_dotPx - 0.5 * u_scale, u_dotPx + 2.5 * u_scale, length(sp)));
  c = over(c, vec3(0.0), sh * 0.28);
  // Translucent foot.
  float inside = 1.0 - smoothstep(u_ringPx - aa, u_ringPx + aa, length(p));
  c = over(c, u_halo, inside * 0.10);
  // Ring: halo then ink.
  float rd = ringDist(p);
  float halo = clamp(u_strokePx * 0.5 + 1.2 * u_scale + aa - rd, 0.0, 1.0);
  c = over(c, u_halo, halo * 0.55);
  float ring = clamp(u_strokePx * 0.5 + aa - rd, 0.0, 1.0);
  c = over(c, u_ink, ring * 0.9);
  // Needle: halo, metallic dot with a highlight, dark rim.
  float r = length(p);
  float dotHalo = clamp(u_dotPx + 1.2 * u_scale + aa - r, 0.0, 1.0);
  c = over(c, u_halo, dotHalo * 0.6);
  float dotA = clamp(u_dotPx + aa - r, 0.0, 1.0);
  vec2 q = p / max(u_dotPx, 1.0);
  float hl = pow(max(1.0 - length(q + vec2(0.35, 0.35)), 0.0), 1.5);
  vec3 metal = mix(vec3(0.42, 0.45, 0.5), vec3(0.97), hl);
  float rim = smoothstep(u_dotPx - 1.2 * u_scale, u_dotPx, r);
  metal = mix(metal, vec3(0.12, 0.13, 0.15), rim * 0.8);
  c = over(c, metal, dotA);
  if (c.a < 0.003) discard;
  o_color = c;
}
`;

/**
 * Function markers (display filter CV-10): one screen-sized badge per trim / stop / colour change.
 * Attributes: 0 = a_pos (quad corner -1..1, per vertex), 1 = a_marker (x, y mm, kind, slot; per
 * instance), 2 = a_color (thread colour, normalized RGBA8; per instance). Badges at the same spot
 * sit side by side (slot).
 */
export const MARKER_VS = /* glsl */ `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec4 a_marker;
layout(location = 2) in vec4 a_color;
uniform vec2 u_center;
uniform vec2 u_clipPerMm;
uniform float u_pxPerMm;
uniform float u_radiusPx;   // badge radius, device px
uniform float u_scale;      // device px per CSS px
out vec2 v_px;              // device px from the badge centre
flat out float v_kind;
flat out vec3 v_color;
void main() {
  float extent = u_radiusPx + 3.0 * u_scale;
  v_px = a_pos * extent;
  vec2 slotOff = vec2(a_marker.w * (2.0 * u_radiusPx + 2.0 * u_scale), 0.0);
  vec2 world = a_marker.xy + (v_px + slotOff) / u_pxPerMm;
  gl_Position = vec4((world - u_center) * u_clipPerMm, 0.0, 1.0);
  v_kind = a_marker.z;
  v_color = a_color.rgb;
}
`;

export const MARKER_FS = /* glsl */ `#version 300 es
precision highp float;
in vec2 v_px;
flat in float v_kind;
flat in vec3 v_color;
uniform float u_radiusPx;
uniform float u_scale;
uniform float u_alpha;
out vec4 o_color;

vec4 over(vec4 dst, vec3 rgb, float a) { return vec4(rgb * a + dst.rgb * (1.0 - a), a + dst.a * (1.0 - a)); }

float segDist(vec2 p, vec2 a, vec2 b) {
  vec2 pa = p - a;
  vec2 ba = b - a;
  float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
  return length(pa - ba * h);
}

void main() {
  float aa = 0.8;
  float R = u_radiusPx;
  float r = length(v_px);
  int kind = int(v_kind + 0.5);
  vec4 c = vec4(0.0);
  // Soft shadow, dark outline, light halo: readable on any fabric and thread.
  float sh = 1.0 - smoothstep(R - 0.5 * u_scale, R + 2.5 * u_scale, length(v_px - vec2(0.8, 1.2) * u_scale));
  c = over(c, vec3(0.0), sh * 0.3);
  float outline = clamp(R + 1.4 * u_scale + aa - r, 0.0, 1.0);
  c = over(c, vec3(0.08, 0.09, 0.11), outline * 0.85);
  float halo = clamp(R + 0.4 * u_scale + aa - r, 0.0, 1.0);
  c = over(c, vec3(1.0), halo);
  vec3 body = kind == 2 ? vec3(0.80, 0.13, 0.13) : kind == 4 ? vec3(0.80, 0.42, 0.02) : v_color;
  float inner = clamp(R - 1.2 * u_scale + aa - r, 0.0, 1.0);
  c = over(c, body, inner);
  // Glyphs: trim = white cross, stop = two white pause bars, colour change = the next thread's colour only.
  float g = 1e4;
  float w = max(0.11 * R, 0.8 * u_scale);
  if (kind == 2) {
    float k = 0.42 * R;
    g = min(segDist(v_px, vec2(-k, -k), vec2(k, k)), segDist(v_px, vec2(-k, k), vec2(k, -k)));
  } else if (kind == 4) {
    float k = 0.4 * R;
    g = min(segDist(v_px, vec2(-0.3 * R, -k), vec2(-0.3 * R, k)), segDist(v_px, vec2(0.3 * R, -k), vec2(0.3 * R, k)));
  }
  float glyph = clamp(w + aa * 0.5 - g, 0.0, 1.0) * inner;
  c = over(c, vec3(1.0), glyph);
  c *= u_alpha;
  if (c.a < 0.003) discard;
  o_color = c;
}
`;
