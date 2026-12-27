// Echo Vision: one full-screen pass over the finished world. Surfaces are
// rebuilt from depth; caves are ray marched through a voxel volume and mobs
// are ray-box hits, so both show through walls. Positions are camera-relative.
struct Echo {
    inverse: mat4x4<f32>,
    origin: vec4<f32>,  // pulse centre, seconds since it left
    wave: vec4<f32>,    // radius, range, speed, box count
    volume: vec4<f32>,  // camera within the volume, 1 when it holds caves
    screen: vec4<f32>,  // target size, depth size
    boxes: array<vec4<f32>, 96>,
}
@group(0) @binding(0) var<uniform> echo: Echo;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var cells: texture_3d<u32>;

const SIZE: vec3<i32> = vec3<i32>(64, 48, 64);
const GLOW: f32 = 3.0;
const CYAN: vec3<f32> = vec3<f32>(0.1, 0.9, 1.0);
const DEEP: vec3<f32> = vec3<f32>(0.25, 0.3, 1.0);
const RED: vec3<f32> = vec3<f32>(1.0, 0.08, 0.3);
// Caves are warm, to stand apart from the wave.
const AMBER: vec3<f32> = vec3<f32>(1.0, 0.68, 0.08);
const EMBER: vec3<f32> = vec3<f32>(1.0, 0.32, 0.02);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn unproject(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let h = echo.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return h.xyz / h.w;
}

fn raw_depth(uv: vec2<f32>) -> f32 {
    let size = echo.screen.zw;
    let at = clamp(uv * size, vec2<f32>(0.0), size - 1.0);
    return textureLoad(depth, vec2<i32>(at), 0);
}

fn distance_at(uv: vec2<f32>) -> f32 {
    let d = raw_depth(uv);
    if (d <= 0.0) { return 1000.0; }
    return length(unproject(uv, d));
}

// How lit something at `at` is: 0 until the wave arrives, then fading.
fn reveal(at: vec3<f32>) -> f32 {
    let s = distance(at, echo.origin.xyz);
    if (s > echo.wave.x) { return 0.0; }
    let since = echo.origin.w - s / echo.wave.z;
    return clamp(1.0 - since / GLOW, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / echo.screen.xy;
    let time = echo.origin.w;
    let radius = echo.wave.x;
    let d = raw_depth(uv);
    let p = unproject(uv, max(d, 0.00001));
    let dir = normalize(unproject(uv, 0.5));
    let surface = select(1000.0, length(p), d > 0.0);
    // World-aligned, for grid lines on block borders. Derivatives have to be
    // taken on every pixel, hit or not.
    let w = p + echo.volume.xyz;
    let fw = max(fwidth(w), vec3<f32>(0.001));
    let normal = normalize(cross(dpdx(w), dpdy(w)) + vec3<f32>(0.000001));

    var light = vec3<f32>(0.0);
    var dark = 0.0;
    let expanding = 1.0 - smoothstep(echo.wave.y * 0.8, echo.wave.y, radius);

    if (d > 0.0) {
        let s = distance(p, echo.origin.xyz);
        let fade = reveal(p);
        if (fade > 0.0) {
            let f = abs(fract(w - 0.5) - 0.5);
            let edge = vec3<f32>(1.0) - smoothstep(vec3<f32>(0.0), fw * 1.6, f);
            let across = vec3<f32>(1.0) - step(vec3<f32>(0.7), abs(normal));
            let on = edge * across;
            let grid = max(on.x, max(on.y, on.z)) * (1.0 - smoothstep(12.0, 30.0, surface));
            // Silhouettes: where depth jumps between neighbouring pixels.
            let px = vec2<f32>(1.5) / echo.screen.xy;
            let jump = abs(distance_at(uv + vec2<f32>(px.x, 0.0)) + distance_at(uv - vec2<f32>(px.x, 0.0)) - 2.0 * surface)
                + abs(distance_at(uv + vec2<f32>(0.0, px.y)) + distance_at(uv - vec2<f32>(0.0, px.y)) - 2.0 * surface);
            let outline = smoothstep(0.02, 0.08, jump / surface);
            let sweep = 0.5 + 0.5 * sin(s * 5.0 - time * 14.0);
            let crest = exp(-(radius - s) * 1.3) * expanding;
            let base = mix(DEEP, CYAN, fade);
            light += base * (grid * 0.55 + outline * 0.9 + 0.05 * sweep) * fade;
            light += (CYAN * 0.9 + vec3<f32>(crest * 0.5)) * crest;
            dark = 0.5 * fade;
        }
    }

    // The wave front hanging in the air: a thin bubble, bright at its rim.
    if (expanding > 0.0) {
        let oc = -echo.origin.xyz;
        let b = dot(oc, dir);
        let h = b * b - dot(oc, oc) + radius * radius;
        if (h > 0.0) {
            for (var k = 0; k < 2; k++) {
                let t = -b + sqrt(h) * select(-1.0, 1.0, k == 1);
                if (t > 0.3 && t < surface) {
                    let at = dir * t;
                    let n = (at - echo.origin.xyz) / radius;
                    let rim = pow(1.0 - abs(dot(n, dir)), 3.0);
                    let band = smoothstep(0.92, 1.0, sin(n.y * 60.0 - time * 9.0));
                    light += CYAN * (rim * 0.7 + band * 0.12) * expanding;
                }
            }
        }
    }

    // Hidden caves: walk the voxels along the ray; each step from cave air
    // into rock is a cave wall seen from inside.
    if (echo.volume.w > 0.5) {
        let ro = echo.volume.xyz;
        let safe = select(dir, vec3<f32>(0.00001), abs(dir) < vec3<f32>(0.00001));
        let delta = abs(1.0 / safe);
        let ahead = vec3<i32>(sign(safe));
        var cell = vec3<i32>(floor(ro));
        var next = (vec3<f32>(cell) + step(vec3<f32>(0.0), safe) - ro) / safe;
        var previous = 0u;
        var layers = 0;
        for (var i = 0; i < 100; i++) {
            var t = 0.0;
            var axis = 0;
            if (next.x < next.y && next.x < next.z) {
                t = next.x; next.x += delta.x; cell.x += ahead.x; axis = 0;
            } else if (next.y < next.z) {
                t = next.y; next.y += delta.y; cell.y += ahead.y; axis = 1;
            } else {
                t = next.z; next.z += delta.z; cell.z += ahead.z; axis = 2;
            }
            if (any(cell < vec3<i32>(0)) || any(cell >= SIZE)) { break; }
            let kind = textureLoad(cells, cell, 0).x;
            if (previous == 2u && kind == 1u && t > surface + 0.1) {
                let at = dir * t;
                let fade = reveal(at);
                if (fade > 0.0) {
                    let q = fract(ro + dir * t);
                    var face = q.yz;
                    if (axis == 1) { face = q.xz; }
                    if (axis == 2) { face = q.xy; }
                    let side = min(face, 1.0 - face);
                    let line = 1.0 - smoothstep(0.02, 0.07, min(side.x, side.y));
                    let facing = select(0.6, 1.0, axis == 1);
                    let tint = mix(EMBER, AMBER, clamp((at.y + 8.0) / 16.0, 0.0, 1.0));
                    light += tint * (0.10 * facing + 0.28 * line) * fade / f32(layers + 1);
                    layers++;
                    if (layers >= 3) { break; }
                }
            }
            previous = kind;
        }
    }

    // Mobs and players: a glowing volume with bright edges and scan lines.
    let safe = select(dir, vec3<f32>(0.00001), abs(dir) < vec3<f32>(0.00001));
    for (var i = 0u; i < u32(echo.wave.w); i++) {
        let lo = echo.boxes[i * 2u].xyz;
        let hi = echo.boxes[i * 2u + 1u].xyz;
        let a = lo / safe;
        let b = hi / safe;
        let near = min(a, b);
        let far = max(a, b);
        let tn = max(near.x, max(near.y, near.z));
        let tf = min(far.x, min(far.y, far.z));
        if (tf < max(tn, 0.0)) { continue; }
        let fade = reveal((lo + hi) * 0.5);
        if (fade <= 0.0) { continue; }
        let at = dir * max(tn, 0.0);
        let q = (at - lo) / (hi - lo);
        let side = min(q, 1.0 - q) * (hi - lo);
        // Near two faces at once is near an edge.
        let second = side.x + side.y + side.z
            - min(side.x, min(side.y, side.z)) - max(side.x, max(side.y, side.z));
        let line = 1.0 - smoothstep(0.02, 0.07, second);
        let scan = 0.6 + 0.4 * sin(at.y * 40.0 - time * 10.0);
        let body = clamp((tf - tn) * 0.8, 0.0, 1.0);
        light += RED * (body * 0.45 * scan + line) * fade;
    }

    return vec4<f32>(light, dark);
}
