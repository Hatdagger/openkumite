
// The world-space pipelines bind a depth-range texture in place of bones.
// Only their fragment stages sample this group.
@group(2) @binding(0) var depth_range: texture_2d<f32>;
@group(2) @binding(1) var range_sampler: sampler;
@group(3) @binding(0) var planar: texture_2d<f32>;
@group(3) @binding(1) var planar_sampler: sampler;

@vertex
fn vs_surface(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>,
              @location(2) color: vec4<f32>, @location(3) material: vec4<f32>, @location(4) normal: vec4<f32>) -> VsOut {
    var o: VsOut;
    o.world = p;
    o.clip = g.view_proj * vec4(p, 1.0);
    o.fog = fog_of(normal, o.clip.w);
    o.normal = normal.xyz;
    o.uv = uv;
    o.env = material;
    o.color = color;
    return o;
}

@vertex
fn vs_depth_range(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>,
                  @location(3) material: vec4<f32>) -> VsOut {
    var o: VsOut;
    let q = shadow_picture_at(p);
    o.clip = vec4(q.x, -q.y, 0.5, 1.0);
    o.world = p;
    o.uv = uv;
    o.env = material;
    return o;
}

@fragment
fn fs_depth_range(i: VsOut) -> @location(0) vec4<f32> {
    let alpha = textureSample(tex, samp, i.uv).a;
    if (i.env.z < 0.5 && alpha < 0.5) { discard; }
    // MAX blending retains the highest and lowest points on each light
    // ray independently. B stores coverage, including at filtered edges.
    let h = clamp((i.world.y - g.shadow.z + 1.0) * 0.2, 0.0, 1.0);
    return vec4(h, 1.0 - h, 1.0, 1.0);
}

// Body and weapon share a silhouette. The bottom of the depth range gives
// tight contact shadow at the feet, the top occludes other visible surfaces.
fn blocker(uv: vec2<f32>, h: f32, bias: f32) -> vec2<f32> {
    let t = textureSampleLevel(depth_range, range_sampler, uv, 0.0).rgb;
    if (any(abs(uv - 0.5) >= vec2(0.5))) { return vec2(0.0); }
    let heights = t.rg * (5.0 / max(t.b, 0.001));
    let covered = t.b * smoothstep(bias, bias + 0.036, heights.r - 1.0 - h);
    let contact = 1.0 - smoothstep(0.02, 0.20, abs(4.0 - heights.g - h));
    return vec2(covered, covered * contact);
}

fn visibility(p: vec3<f32>, bias: f32, radius: f32) -> vec2<f32> {
    let uv = 0.5 + 0.5 * shadow_picture_at(p);
    if (g.shadow_map.w <= 0.0 || any(abs(uv - 0.5) >= vec2(0.5))) { return vec2(0.0); }
    let h = p.y - g.shadow.z;
    let d = radius * 0.5 * g.shadow_map.z;
    let mid = blocker(uv, h, bias);
    // Two rotated crosses. Keep the contact footprint tighter than the
    // penumbra so shoes do not appear to hover over bright surfaces.
    var near = blocker(uv + vec2(0.43, 0.18) * d, h, bias) + blocker(uv - vec2(0.43, 0.18) * d, h, bias);
    near += blocker(uv + vec2(-0.18, 0.43) * d, h, bias) + blocker(uv - vec2(-0.18, 0.43) * d, h, bias);
    var far = blocker(uv + vec2(0.45, 0.88) * d, h, bias) + blocker(uv - vec2(0.45, 0.88) * d, h, bias);
    far += blocker(uv + vec2(-0.88, 0.45) * d, h, bias) + blocker(uv - vec2(-0.88, 0.45) * d, h, bias);
    return vec2((2.0 * mid.x + near.x + far.x) * 0.1, (2.0 * mid.y + near.y) / 6.0);
}

// Work in display colours as the authored modulation values do, including
// on a renderer whose surface only accepts linear fragment output.
fn finish_surface(rgb: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4(select(srgb_to_linear(rgb), rgb, g.gamma.x > 0.5), cut(a));
}

fn safe_unit(v: vec3<f32>) -> vec3<f32> {
    return v * inverseSqrt(max(dot(v,v), 1e-8));
}

// A rough surface spreads the reflected image. Project through the same
// lens as the main view so the reflection meets a moving foot at contact.
fn polished(p: vec3<f32>, facing: f32) -> vec4<f32> {
    let q = g.view_proj * vec4(p, 1.0);
    let uv = q.xy / q.w * vec2(0.5, -0.5) + vec2(0.5);
    let texels = vec2<f32>(textureDimensions(planar));
    let d = vec2(1.2, 2.2) / texels;
    var c = textureSampleLevel(planar, planar_sampler, uv, 0.0) * 2.0;
    c += textureSampleLevel(planar, planar_sampler, uv + d, 0.0);
    c += textureSampleLevel(planar, planar_sampler, uv - d, 0.0);
    c += textureSampleLevel(planar, planar_sampler, uv + vec2(d.x, -d.y), 0.0);
    c += textureSampleLevel(planar, planar_sampler, uv - vec2(d.x, -d.y), 0.0);
    c *= 1.0 / 6.0;
    let reflection = select(linear_to_srgb(c.rgb), c.rgb, g.gamma.x > 0.5);
    return vec4(reflection, c.a * (0.07 + 0.93 * pow(1.0 - clamp(facing, 0.0, 1.0), 5.0)));
}

@fragment
fn fs_scenery(i: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(tex, samp, i.uv);
    let n = safe_unit(cross(dpdx(i.world), dpdy(i.world)));
    let view = safe_unit(g.eye.xyz - i.world);
    let gloss = i.env.x * t.a;
    let spec = pow(abs(dot(n, safe_unit(view + g.light_dir.xyz))), i.env.y);
    // Preserve baked colours while carrying the stage's ambient
    // hue onto the scenery. Shadows receive more of the skylight.
    let ambient = g.ambient.rgb;
    let bias = ambient - vec3(max(ambient.x,max(ambient.y,ambient.z)));
    let base = linear_to_srgb(t.rgb) * i.color.rgb * (max(vec3(0.0), 1.0 + bias * 1.32));
    let shade = visibility(i.world, 0.006, 0.049);
    let darkness = min(0.80, shade.x * g.shadow_map.w + shade.y * 0.27);
    let bounce = vec3(1.0) - darkness * vec3(1.0, 0.97, 0.90);
    // Firelight is a separate fill. The scenery normal is derived from
    // screen derivatives, so winding must not flip the response.
    let fire = g.fill.rgb * abs(n.y);
    var rgb = base * (1.0 + fire) + g.key_color.rgb * gloss * (0.07 + 0.45 * spec);
    if (g.enhance.y > 0.5 && i.env.w > 0.0 && abs(n.y) > 0.97) {
        let reflected = polished(i.world, abs(dot(n, view)));
        rgb = mix(rgb, reflected.rgb, reflected.a * i.env.w);
    }
    let haze = select(linear_to_srgb(g.fog_colour.rgb), g.fog_colour.rgb, g.gamma.x > 0.5);
    return finish_surface(mix(rgb * bounce, haze, i.fog), select(t.a, 1.0, i.env.z > 0.5));
}


// Atmospheric sheets are drawn after the solids. They have continuous
// alpha, including vertex fades at the edges of the geometry. For atlases
// the UVs address one animation cell, inset by half a texel to avoid seams.
@fragment
fn fs_layer(i: VsOut) -> @location(0) vec4<f32> {
    let grid = max(i.env.xy, vec2(1.0));
    let frame = floor(g.enhance.z / max(i.env.z, 1.0)) % (grid.x * grid.y);
    let cell = vec2(frame % grid.x, floor(frame / grid.x));
    let inset = 0.5 * grid / vec2<f32>(textureDimensions(tex));
    let local = select(i.uv, clamp(i.uv, inset, 1.0 - inset), grid > vec2(1.0));
    // Negative frame periods select continuous sheets. Confine displacement
    // to the interior so that adjacent atlas cells never bleed through.
    var uv = (cell + local) / grid;
    if i.env.z < 0.0 {
        let time = g.enhance.z / 60.0;
        let a = 6.283185 * uv;
        let ripple = vec2(sin(3.0*a.y + time*1.3) + cos(a.x - time), cos(a.x*4.0 + time*1.6));
        let clouds = vec2(4.0*sin(0.12*time+a.y), 0.45*cos(time*0.2+a.x));
        let boundary = smoothstep(vec2(0.0), vec2(0.05), min(fract(uv), 1.0-fract(uv)));
        uv += select(ripple,clouds,i.env.z < -1.5)*boundary*0.005;
    }
    let t = textureSample(tex, samp, uv);
    let color = linear_to_srgb(t.rgb) * i.color.rgb * i.env.w;
    let alpha = t.a * clamp(i.color.a, 0.0, 1.0) * (1.0 - i.fog);
    return vec4(select(srgb_to_linear(color), color, g.gamma.x > 0.5), alpha);
}

fn direct_light(n: vec3<f32>, view: vec3<f32>, l: vec3<f32>, gloss: f32, power: f32) -> vec2<f32> {
    let nl = dot(n, l);
    let diffuse = max(0.0, (nl + 0.12) / 1.12);
    let highlight = pow(max(0.0, dot(n, safe_unit(l + view))), power);
    return vec2(diffuse, gloss * highlight * smoothstep(0.0, 0.35, nl));
}

@fragment
fn fs_actor(i: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(tex, samp, i.uv);
    let base = linear_to_srgb(t.rgb) * i.color.rgb;
    let n = safe_unit(i.normal);
    let v = safe_unit(g.eye.xyz - i.world);
    // The solid pass stores a gloss map in alpha. Skin also has
    // a broad highlight at low gloss, while cutouts keep their coverage.
    let sheen = select(t.a, 0.26 + 0.74 * t.a, i.env.z > 1.5);
    let gloss = i.env.x * select(1.0, sheen, i.env.z > 0.5);
    let key = direct_light(n, v, g.light_dir.xyz, gloss, i.env.y);
    let fill = direct_light(n, v, g.lights[0].xyz, gloss, i.env.y);
    let back = direct_light(n, v, g.lights[2].xyz, gloss, i.env.y);
    let bias = 0.024 + 0.035 * (1.0 - abs(dot(n, g.light_dir.xyz)));
    let shade = visibility(i.world, bias, 0.018);
    let sun = g.key_color.rgb * (1.0 - 0.82 * shade.x) * i.env.w;
    let hemi = g.ambient.rgb * (0.62 + 0.38 * i.env.w) + vec3(0.118 * n.y) + g.fill.rgb * max(n.y, 0.0);
    let diffuse = hemi + sun * key.x + g.lights[1].rgb * fill.x + g.lights[3].rgb * back.x;
    let gloss_light = sun * key.y + g.lights[1].rgb * fill.y + g.lights[3].rgb * back.y;
    let edge = pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), 3.0);
    let rim = edge * max(n.y + 0.25, 0.0) * (g.ambient.rgb + sun) * 0.145;
    var rgb = base * diffuse + gloss_light + rim;
    if (i.env.z > 1.5) {
        // Skin. A wider red lobe softens the boundary of direct light.
        // Preserve the texture in shadow and keep the grazing sheen faint.
        let nl = dot(n, g.light_dir.xyz);
        let scatter = max(vec3(0.0), (nl + vec3(0.31, 0.13, 0.09)) / vec3(1.31, 1.13, 1.09));
        let wrap = (scatter - vec3(key.x)) * sun;
        let indirect = hemi + g.lights[1].rgb * fill.x + g.lights[3].rgb * back.x;
        let bounce = shade.x * vec3(0.072, 0.022, 0.012) * g.key_color.rgb;
        rgb = base * (indirect * 0.91 + sun * key.x + wrap + bounce) + gloss_light + rim * 0.27;
    }
    // Short-lived light on nearby surfaces from a hit or a weapon clash.
    let delta = g.hit_pos.xyz - i.world;
    let falloff = max(0.0, 1.0 - dot(delta, delta) * g.hit_colour.w);
    let wrap = 0.19 + 0.81 * max(dot(n, safe_unit(delta)), 0.0);
    rgb += g.hit_colour.rgb * falloff * falloff * wrap * (base + vec3(0.22));
    // Preserve colour detail in white fabric and polished metal.
    let bright = max(rgb.r, max(rgb.g, rgb.b));
    let high = max(bright - 0.85, 0.0);
    rgb *= (min(bright, 0.85) + high / (1.0 + high * 5.1)) / max(0.001, bright);
    return finish_surface(rgb, select(t.a, 1.0, i.env.z > 0.5));
}
