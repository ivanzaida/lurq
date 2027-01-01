// The pass that puts a blurred backdrop back as glass (see `layout::glass`).
//
// The backdrop was copied out of the target and made into two pictures, one
// nearly sharp and one so blurred that only its colours are left
// (`layout::glass_pictures`), which lie in one texture; this lays the second
// over the first, read from where a ray through the glass comes out.
//
// The glass is the smooth union of up to eight rounded boxes. A pixel's
// distance to that union's edge says how much of it the glass covers, how
// deep inside it lies and, by the distance's gradient, which way the edge
// faces. Over the bezel the glass is round, and a pixel there is read from
// further inside: by the whole bend at the very edge, by nothing where the
// glass is flat (`layout::glass::lens_pull`). The outermost logical pixel
// also shows some of what is outside.
//
// As for a backdrop blur, the result replaces what the target held, with
// two draws of the same rect: `fs_glass_erase`, whose colour is blended
// `dst * (1 - src.a)`, which also lays the shadow, then `fs_glass_add`,
// whose colour is blended `dst + src`.
//
// The shadow takes from the colour alone: it is black laid over the target,
// so an opaque target stays opaque and a transparent one is darker there.
// The first draw cannot tell the shadow from the glass in its one alpha, so
// it lays both as black, `src + dst * (1 - src.a)`, and the second takes out
// what the glass itself lets through, `dst - src`.
//
// Vertex buffer 0: unit quad corner in [0,1]^2.

struct Shape {
    box:     vec4<f32>,  // centre in target pixels, half size along its own axes
    inverse: vec4<f32>,  // 2x2 from a target-pixel offset to the box's own axes
    radii:   vec4<f32>,  // tl, tr, br, bl
    more:    vec4<f32>,  // target pixels per unit of the box's axes, the bend, the bezel
};

struct Pass {
    rect:   vec4<f32>,  // rect drawn, in target pixels: x, y, w, h
    dest:   vec4<f32>,  // target size, then the offset added to a target pixel
    source: vec4<f32>,  // offset target pixel -> texel of the near picture, then 1 / source texture size
    limit:  vec4<f32>,  // the near picture's lowest, then highest texel centre a read may take
    haze_source: vec4<f32>,  // the haze's offset added to a target pixel, its scale to texels, how much of it there is
    haze_limit:  vec4<f32>,
    clip:         vec4<f32>,  // the innermost rounded clip, as a shape's box
    clip_inverse: vec4<f32>,
    clip_radii:   vec4<f32>,
    outer_clip:       vec4<f32>,  // and the one outside it: upright
    outer_clip_radii: vec4<f32>,
    cut:    vec4<f32>,  // the clips' scale, the opacity, the number of shapes, the merge distance
    optics: vec4<f32>,  // what is outside: how much, its bend, its bezel; then the dispersion
    tone:   vec4<f32>,  // black, white, ceiling, saturation
    look:   vec4<f32>,  // brightness, how far the haze lifts, how far it brings down, inner glow
    tint:   vec4<f32>,  // premultiplied
    shadow: vec4<f32>,  // radius, distance down, alpha; the light a large glass takes up
    light:  vec4<f32>,  // vector toward the light, the rim's light, how far round it reaches in radians
    edge:   vec4<f32>,  // the dark line at the sides, above and below; target pixels to a logical one; the rim's gain
    touch:  vec4<f32>,  // centre in target pixels, radius, strength
    shapes: array<Shape, 8>,
};

@group(0) @binding(0) var<uniform> glass: Pass;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var backdrop_sampler: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_main(@location(0) corner: vec2<f32>) -> VsOut {
    let px = glass.rect.xy + corner * glass.rect.zw;
    let size = glass.dest.xy;
    var out: VsOut;
    out.clip = vec4<f32>((px.x / size.x) * 2.0 - 1.0, 1.0 - (px.y / size.y) * 2.0, 0.0, 1.0);
    return out;
}

// What is behind the target pixel `pixel` as the glass shows it: the near
// picture, the haze laid over it, and what is darker than the haze lifted to
// it or what is lighter brought down. Past the texels a picture holds, its
// edge repeats.
fn behind(pixel: vec2<f32>) -> vec4<f32> {
    let texel = (pixel + glass.dest.zw) * glass.source.xy;
    let near = textureSampleLevel(backdrop, backdrop_sampler, clamp(texel, glass.limit.xy, glass.limit.zw) * glass.source.zw, 0.0);
    if (glass.haze_source.z <= 0.0) {
        return near;
    }
    let far = clamp((pixel + glass.haze_source.xy) * glass.haze_source.z, glass.haze_limit.xy, glass.haze_limit.zw);
    let haze = textureSampleLevel(backdrop, backdrop_sampler, far * glass.source.zw, 0.0);
    var color = mix(near, haze, glass.haze_source.w);
    color = mix(color, max(color, haze), glass.look.y);
    return mix(color, min(color, haze), glass.look.z);
}

// The distance from `pixel` to a rounded box's edge along the box's own
// axes: negative inside.
fn box_distance(pixel: vec2<f32>, box: vec4<f32>, inverse: vec4<f32>, radii: vec4<f32>) -> f32 {
    let offset = pixel - box.xy;
    let p = vec2<f32>(inverse.x * offset.x + inverse.z * offset.y, inverse.y * offset.x + inverse.w * offset.y);
    var radius = radii.x;
    if (p.x >= 0.0 && p.y < 0.0) {
        radius = radii.y;
    } else if (p.x >= 0.0) {
        radius = radii.z;
    } else if (p.y >= 0.0) {
        radius = radii.w;
    }
    let q = abs(p) - box.zw + vec2<f32>(radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn box_coverage(pixel: vec2<f32>, box: vec4<f32>, inverse: vec4<f32>, radii: vec4<f32>, scale: f32) -> f32 {
    return clamp(0.5 - box_distance(pixel, box, inverse, radii) * scale, 0.0, 1.0);
}

// How much of the result shows at `pixel`: the opacity, cut to the clips.
fn shown(pixel: vec2<f32>) -> f32 {
    let upright = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    return glass.cut.y
        * box_coverage(pixel, glass.clip, glass.clip_inverse, glass.clip_radii, glass.cut.x)
        * box_coverage(pixel, glass.outer_clip, upright, glass.outer_clip_radii, glass.cut.x);
}

// The lower of two distances, rounded where they are within `k` of each
// other.
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if (k <= 0.0) {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

const FAR: f32 = 1.0e9;

// The distance from `pixel` to the glass's edge in target pixels, negative
// inside.
fn field(pixel: vec2<f32>) -> f32 {
    var distance = FAR;
    let count = i32(glass.cut.z);
    for (var index = 0; index < 8; index++) {
        if (index >= count) {
            break;
        }
        let shape = glass.shapes[index];
        if (shape.box.z <= 0.0 || shape.box.w <= 0.0) {
            continue;
        }
        let own = box_distance(pixel, shape.box, shape.inverse, shape.radii) * shape.more.x;
        if (distance >= FAR) {
            distance = own;
        } else {
            distance = smooth_min(distance, own, glass.cut.w);
        }
    }
    return distance;
}

// How much further than its radius a continuous corner, the system's, begins
// to turn: what its curve is known by.
const CORNER_REACH: f32 = 1.528665;

// A rounded box's distance at `pixel`, as `box_distance` gives it, and the
// way out of the box. The edge is the box's own round corner; the way out
// turns as by a continuous one, which starts sooner, along the straight side.
fn box_slope(pixel: vec2<f32>, box: vec4<f32>, inverse: vec4<f32>, radii: vec4<f32>) -> vec3<f32> {
    let offset = pixel - box.xy;
    let p = vec2<f32>(inverse.x * offset.x + inverse.z * offset.y, inverse.y * offset.x + inverse.w * offset.y);
    var radius = radii.x;
    if (p.x >= 0.0 && p.y < 0.0) {
        radius = radii.y;
    } else if (p.x >= 0.0) {
        radius = radii.z;
    } else if (p.y >= 0.0) {
        radius = radii.w;
    }
    let q = abs(p) - box.zw + vec2<f32>(radius);
    let far = length(max(q, vec2<f32>(0.0)));
    let wide = max(q + vec2<f32>(min(radius * CORNER_REACH, min(box.z, box.w)) - radius), vec2<f32>(0.0));
    let turned = length(wide);
    // Along the box's own axes: round a corner, or across the nearer side.
    var along = vec2<f32>(0.0, 1.0);
    if (turned > 1.0e-5) {
        along = wide / turned;
    } else if (q.x > q.y) {
        along = vec2<f32>(1.0, 0.0);
    }
    along *= vec2<f32>(select(-1.0, 1.0, p.x >= 0.0), select(-1.0, 1.0, p.y >= 0.0));
    // Back to the target's axes: the transpose of `inverse`.
    let out = vec2<f32>(inverse.x * along.x + inverse.y * along.y, inverse.z * along.x + inverse.w * along.y);
    var slope = vec2<f32>(0.0);
    if (dot(out, out) > 1.0e-12) {
        slope = normalize(out);
    }
    return vec3<f32>(far + min(max(q.x, q.y), 0.0) - radius, slope);
}

struct Surface {
    distance: f32,
    lens:     vec2<f32>,  // the bend and the bezel of the nearest shape
    slope:    vec2<f32>,  // the way the distance grows fastest: out of the glass
};

// `field` with the lens there and the way out, found with the distance in
// one pass over the shapes.
fn surface_at(pixel: vec2<f32>) -> Surface {
    var distance = FAR;
    var nearest = FAR;
    var lens = vec2<f32>(0.0, 1.0);
    var slope = vec2<f32>(0.0);
    let count = i32(glass.cut.z);
    let merge = glass.cut.w;
    for (var index = 0; index < 8; index++) {
        if (index >= count) {
            break;
        }
        let shape = glass.shapes[index];
        if (shape.box.z <= 0.0 || shape.box.w <= 0.0) {
            continue;
        }
        let found = box_slope(pixel, shape.box, shape.inverse, shape.radii);
        let own = found.x * shape.more.x;
        if (own < nearest) {
            nearest = own;
            lens = shape.more.yz;
        }
        if (distance >= FAR) {
            distance = own;
            slope = found.yz;
        } else {
            // The smooth minimum leans from the nearer shape's way toward the
            // other's by half of how near the two distances are.
            var lean = 0.0;
            if (merge > 0.0) {
                lean = 0.5 * max(merge - abs(distance - own), 0.0) / merge;
            }
            if (own < distance) {
                slope = mix(found.yz, slope, lean);
            } else {
                slope = mix(slope, found.yz, lean);
            }
            distance = smooth_min(distance, own, merge);
        }
    }
    if (dot(slope, slope) > 1.0e-8) {
        slope = normalize(slope);
    } else {
        slope = vec2<f32>(0.0);
    }
    return Surface(distance, vec2<f32>(lens.x, max(lens.y, 1.0)), slope);
}

// How much of the bend the glass pulls the backdrop in by `u` of the way in
// over the bezel (see `layout::glass::lens_pull`).
fn lens_pull(u: f32) -> f32 {
    let out = clamp(1.0 - u, 0.0, 1.0);
    return 1.0 - sqrt(1.0 - out * out);
}

// How much of a pixel the glass covers, `distance` pixels from its edge. The
// system's edge is a little softer than one pixel and lies inside its shape:
// the outermost row of a straight one is three quarters there.
fn covered(distance: f32) -> f32 {
    return clamp(0.4 - 0.74 * distance, 0.0, 1.0);
}

fn luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// The light on the edge that faces `outward`, `depth` logical pixels in: on
// the ones that face up and down, a bright line a little over a pixel wide
// with a faint light under it, a little weaker in its outermost half. A light from a side (`glass.light`) adds to
// the edge that faces it and takes from the one that does not. On a clear
// glass it is stronger the lighter what it lies on (`glass.edge.w`), `lit`.
fn rim_light(outward: vec2<f32>, depth: f32, lit: f32) -> f32 {
    let faces = max(1.0 - acos(min(abs(outward.y), 1.0)) / glass.light.w, 0.0);
    let line = max(1.0 - depth / 1.28, 0.0) * min(0.6 + 0.8 * depth, 1.0);
    let below = max(1.0 - depth / 8.0, 0.0);
    return glass.light.z * (1.0 + glass.edge.w * lit) * (faces * line + 0.23 * pow(faces, 2.3) * below * below)
        * (1.0 + dot(outward, glass.light.xy));
}

// How much of what is beside the glass its dark line takes, at the edge that
// faces `outward`: the same step from any colour, as far as there is so much.
fn outline_at(pixel: vec2<f32>, outward: vec2<f32>) -> f32 {
    let side = pow(clamp((abs(outward.x) - 0.26) / 0.74, 0.0, 1.0), 1.2);
    let deep = mix(glass.edge.y, glass.edge.x, side);
    return min(deep / max(luma(behind(pixel).rgb), 1.0e-3), 1.0);
}

@fragment
fn fs_glass_erase(in: VsOut) -> @location(0) vec4<f32> {
    let pixel = in.clip.xy;
    let distance = field(pixel);
    let coverage = covered(distance);
    var left = 1.0 - coverage;
    if (coverage < 1.0) {
        // Half a logical pixel just outside the glass.
        let line = (covered(distance - 0.5 * glass.edge.z) - coverage) * clamp(0.75 + 0.5 * distance, 0.0, 1.0);
        if (line > 0.0 && glass.edge.x + glass.edge.y > 0.0) {
            left -= line * outline_at(pixel, surface_at(pixel).slope);
        }
        if (glass.shadow.z > 0.0) {
            // The glass's shape moved down and blurred: half as dark at its
            // edge as under it, and gone three quarters of the radius out.
            let away = field(pixel - vec2<f32>(0.0, glass.shadow.y));
            let reach = max(glass.shadow.x * 0.75, 1.0);
            left *= 1.0 - glass.shadow.z * (1.0 - smoothstep(-reach, reach, away));
        }
    }
    return vec4<f32>(0.0, 0.0, 0.0, shown(pixel) * (1.0 - left));
}

@fragment
fn fs_glass_add(in: VsOut) -> @location(0) vec4<f32> {
    let pixel = in.clip.xy;
    let here = surface_at(pixel);
    let coverage = covered(here.distance);
    if (coverage <= 0.0) {
        return vec4<f32>(0.0);
    }
    let outward = here.slope;
    let depth = max(-here.distance, 0.0);
    let u = clamp(depth / here.lens.y, 0.0, 1.0);

    let pull = here.lens.x * lens_pull(u);
    let spread = glass.optics.w;
    var color: vec4<f32>;
    if (pull <= 0.01) {
        color = behind(pixel);
    } else if (spread > 0.0) {
        // Red is bent least and blue most.
        let red = behind(pixel - outward * pull * (1.0 - spread));
        let green = behind(pixel - outward * pull);
        let blue = behind(pixel - outward * pull * (1.0 + spread));
        color = vec4<f32>(red.r, green.g, blue.b, green.a);
    } else {
        color = behind(pixel - outward * pull);
    }
    let points = depth / glass.edge.z;
    let outside = glass.optics.x * max(1.0 - points, 0.0);
    if (outside > 0.0) {
        let push = glass.optics.y * lens_pull(depth / max(glass.optics.z, 1.0));
        color = mix(color, behind(pixel + outward * push), outside);
    }

    // The material, on straight colours: the lightest is held back to the
    // ceiling, what is left is fitted between the glass's black and white,
    // and the colour's distance from grey is kept by about as much.
    var rgb = color.rgb / max(color.a, 1.0e-3);
    let light_behind = luma(rgb);
    let held = light_behind - (1.0 - glass.tone.z) * light_behind * light_behind;
    let kept = glass.tone.w * pow(held / max(light_behind, 1.0e-4), 0.75);
    let fitted = glass.tone.x + (glass.tone.y - glass.tone.x) * held;
    rgb = vec3<f32>(fitted) + (rgb - vec3<f32>(light_behind)) * select(glass.tone.w, kept, light_behind > 1.0e-4);
    // Then the light it adds, a large one the more the lighter what is behind,
    // and the tint over it. Colours are premultiplied.
    let added = glass.look.x + glass.shadow.w * min(0.25 + 1.5 * light_behind, 1.0);
    rgb = clamp(rgb + vec3<f32>(added), vec3<f32>(0.0), vec3<f32>(1.07)) * color.a;
    rgb = glass.tint.rgb + rgb * (1.0 - glass.tint.a);
    var alpha = glass.tint.a + color.a * (1.0 - glass.tint.a);

    // The light: on the rim, a glow that falls off over the bezel, and a
    // touch.
    var light = rim_light(outward, points, luma(rgb)) + glass.look.w * (1.0 - u) * (1.0 - u) * 0.5;
    if (glass.touch.w > 0.0) {
        let from_touch = (pixel - glass.touch.xy) / glass.touch.z;
        let near = exp(-dot(from_touch, from_touch));
        light += glass.touch.w * near * (0.28 + 0.6 * max(1.0 - points / 1.28, 0.0));
    }
    light = clamp(light, 0.0, 1.0);
    alpha = min(alpha + light * (1.0 - alpha), 1.0);
    rgb = clamp(rgb + vec3<f32>(light), vec3<f32>(0.0), vec3<f32>(alpha));

    // The alpha is taken from the target's, which the first draw left opaque
    // under the glass.
    return vec4<f32>(rgb, 1.0 - alpha) * (coverage * shown(pixel));
}
