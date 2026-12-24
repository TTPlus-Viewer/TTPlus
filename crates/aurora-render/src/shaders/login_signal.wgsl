// Original procedural bytecode artwork. No font atlas or outside data.
struct Uniform {
    size_time: vec4<f32>,
    cyan: vec4<f32>,
    rose: vec4<f32>,
    violet: vec4<f32>,
    dark: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniform;

const GLYPHS: array<u32, 32> = array<u32, 32>(0x699996u, 0xe44464u, 0xf24896u, 0x698687u, 0x888f99u, 0x69871fu, 0x69971eu, 0x22248fu, 0x699696u, 0x78e996u, 0x99f996u, 0x799797u, 0xe1111eu, 0x799997u, 0xf1171fu, 0x11171fu, 0x622226u, 0x644446u, 0x042124u, 0x024842u, 0xf11111u, 0xf88888u, 0x00f0f0u, 0x022f22u, 0x64474fu, 0x99f9f9u, 0x645e46u, 0x001248u, 0x0f1747u, 0x644f55u, 0xfabaafu, 0x74baf2u);

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex fn vs(@builtin(vertex_index) i: u32) -> Vertex {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Vertex(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}

fn hash(key: u32) -> f32 {
    var n = key * 0x9e3779b9u + 0x85ebca6bu;
    n = (n ^ (n >> 16u)) * 0x7feb352du;
    n = (n ^ (n >> 15u)) * 0x846ca68bu;
    return f32(n ^ (n >> 16u)) / 4294967295.0;
}

fn ink(local: vec2<f32>, symbol: u32) -> f32 {
    let p = local * vec2<f32>(6.0, 9.0);
    let cell = vec2<i32>(floor(p));
    if cell.x < 1 || cell.x > 4 || cell.y < 1 || cell.y > 6 { return 0.0; }
    let bit = u32((cell.y - 1) * 4 + cell.x - 1);
    let on = f32((GLYPHS[symbol & 31u] >> bit) & 1u);
    let f = fract(p);
    let edge = min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y));
    return on * smoothstep(0.0, 0.16, edge);
}

fn tint(seed: f32) -> vec3<f32> {
    if seed < 0.48 { return u.cyan.rgb; }
    if seed < 0.77 { return u.violet.rgb; }
    return u.rose.rgb;
}

fn rain(pixel: vec2<f32>, cell_size: vec2<f32>, salt: u32, strength: f32) -> vec3<f32> {
    let grid = pixel / cell_size;
    let column = bitcast<u32>(i32(floor(grid.x)));
    let row = bitcast<u32>(i32(floor(grid.y)));
    let seed = column * 7919u + salt;
    let speed = 3.5 + hash(seed + 11u) * 7.0;
    let tail = 15.0 + hash(seed + 23u) * 31.0;
    let period = u.size_time.y / cell_size.y + tail + 14.0;
    let head = u.size_time.z * speed + hash(seed + 41u) * period;
    let age = fract((head - floor(grid.y)) / period) * period;
    let second = fract((head + period * 0.53 - floor(grid.y)) / period) * period;
    let distance = min(age, second);
    let body = pow(clamp(1.0 - distance / tail, 0.0, 1.0), 1.35);
    let tip = 1.0 - smoothstep(0.15, 1.65, distance);
    let live = u32(floor(u.size_time.z * (1.0 + hash(seed + 83u) * 2.0) + hash(seed) * 17.0));
    let symbol = (row * 17u + column * 31u + live + salt) & 31u;
    let local = fract(grid);
    let base = ink(local, symbol);
    let pulse = smoothstep(0.90, 0.99, hash(seed + row * 113u + u32(floor(u.size_time.z * 6.0))));
    let split = 0.035 + tip * 0.05 + pulse * 0.095;
    let cyan_echo = ink(local + vec2<f32>(split, 0.0), symbol);
    let rose_echo = ink(local - vec2<f32>(split, 0.0), symbol);
    let gain = (0.045 + body * 0.57 + tip * 0.65) * strength;
    let color = tint(hash(seed + 53u));
    return (base * color + (cyan_echo * u.cyan.rgb + rose_echo * u.rose.rgb) * 0.22) * gain;
}

fn linear_from_gamma(color: vec3<f32>) -> vec3<f32> {
    return select(color / 12.92, pow((color + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), color > vec3<f32>(0.04045));
}

@fragment fn fs(v: Vertex) -> @location(0) vec4<f32> {
    let pixel = v.uv * u.size_time.xy;
    var signal = rain(pixel, vec2<f32>(11.0, 17.0), 71u, 0.94);
    signal += rain(pixel * 1.43 + vec2<f32>(29.0, 7.0), vec2<f32>(11.0, 17.0), 1193u, 0.30);
    let readability = 0.66 + 0.34 * smoothstep(0.08, 0.37, abs(v.uv.x - 0.5));
    let color = clamp(signal * readability + u.dark.rgb * 0.12, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(select(color, linear_from_gamma(color), u.size_time.w > 0.5), 0.55);
}

