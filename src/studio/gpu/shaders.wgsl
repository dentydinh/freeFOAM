








struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    section_planes: array<vec4<f32>, 6>,
    section_pick: vec4<f32>,

    display_params: vec4<f32>,

    cam_right: vec4<f32>,
    cam_up: vec4<f32>,

    ucs_origin: vec4<f32>,
    ucs_x: vec4<f32>,
    ucs_y: vec4<f32>,
    ucs_z: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: CameraUniform;

@group(0) @binding(1) var<storage, read> palette: array<vec4<f32>>;



struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn bg_vs(@builtin(vertex_index) idx: u32) -> BgOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    let p = pos[idx];
    var out: BgOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn bg_fs(in: BgOut) -> @location(0) vec4<f32> {
    let dark = cam.display_params.z > 0.5;

    let top_col = select(vec3<f32>(0.90, 0.91, 0.93), vec3<f32>(0.165, 0.176, 0.196), dark);
    let bot_col = select(vec3<f32>(0.80, 0.83, 0.87), vec3<f32>(0.245, 0.258, 0.282), dark);
    let radial = 1.0 - clamp(length((in.uv - vec2<f32>(0.5, 0.48)) * vec2<f32>(1.0, 1.25)), 0.0, 1.0);
    var col = mix(top_col, bot_col, clamp(in.uv.y, 0.0, 1.0));
    col += select(vec3<f32>(0.02), vec3<f32>(0.032, 0.034, 0.038), dark) * radial;
    return vec4<f32>(col, 1.0);
}



struct SurfaceIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) face_id: u32,
    @location(3) scalar: f32,
};

struct SurfaceOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) face_id: u32,
    @location(3) scalar: f32,
};

fn is_clipped(world_pos: vec3<f32>) -> bool {
    let count = u32(cam.section_pick.x + 0.5);
    for (var i = 0u; i < count; i = i + 1u) {
        let p = cam.section_planes[i];
        if (dot(world_pos, p.xyz) - p.w > 1e-4) {
            return true;
        }
    }
    return false;
}

fn is_unclipped_face(fid: u32) -> bool {
    let exempt = u32(cam.section_pick.y + 0.5);
    return exempt != 0u && fid == exempt;
}



fn turbo_colormap(t_in: f32) -> vec3<f32> {
    let x = clamp(t_in, 0.0, 1.0);
    let kRedVec4 = vec4<f32>(0.13572138, 4.61539260, -42.66032258, 132.13108234);
    let kGreenVec4 = vec4<f32>(0.09140261, 2.19418839, 4.84296658, -14.18503333);
    let kBlueVec4 = vec4<f32>(0.10667330, 12.64194608, -60.58204836, 110.36276771);
    let kRedVec2 = vec2<f32>(-152.94239396, 59.28637943);
    let kGreenVec2 = vec2<f32>(4.27729857, 2.82956604);
    let kBlueVec2 = vec2<f32>(-89.90310912, 27.34824973);
    let v4 = vec4<f32>(1.0, x, x * x, x * x * x);
    let v2 = v4.zw * v4.z;
    return clamp(
        vec3<f32>(
            dot(v4, kRedVec4) + dot(v2, kRedVec2),
            dot(v4, kGreenVec4) + dot(v2, kGreenVec2),
            dot(v4, kBlueVec4) + dot(v2, kBlueVec2),
        ),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
}



fn distribution_ggx(ndh: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = (ndh * ndh) * (a2 - 1.0) + 1.0;
    return a2 / (3.14159265 * d * d + 1e-6);
}

fn geometry_schlick_ggx(ndx: f32, k: f32) -> f32 {
    return ndx / (ndx * (1.0 - k) + k + 1e-6);
}

fn geometry_smith(ndv: f32, ndl: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return geometry_schlick_ggx(ndv, k) * geometry_schlick_ggx(ndl, k);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_ggx_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    roughness: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let ndv = max(dot(n, v), 1e-4);
    let h = normalize(v + l);
    let ndh = max(dot(n, h), 0.0);
    let hdv = max(dot(h, v), 0.0);
    let alpha = roughness * roughness;
    let d = distribution_ggx(ndh, alpha);
    let g = geometry_smith(ndv, ndl, roughness);
    let f = fresnel_schlick(hdv, f0);
    let spec = (d * g * f) / (4.0 * ndv * ndl + 1e-4);
    let kd = vec3<f32>(1.0) - f;
    return (kd * albedo / 3.14159265 + spec) * radiance * ndl;
}

@vertex
fn surface_vs(in: SurfaceIn) -> SurfaceOut {
    var out: SurfaceOut;
    out.clip_pos = cam.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_pos = in.pos;
    out.normal = in.normal;
    out.face_id = in.face_id;
    out.scalar = in.scalar;
    return out;
}

fn shade_surface(in: SurfaceOut, front_facing: bool, pal: vec4<f32>) -> vec3<f32> {
    let v = normalize(cam.camera_pos.xyz - in.world_pos);
    let n_len = length(in.normal);
    let n_raw = select(vec3<f32>(0.0, 0.0, 1.0), in.normal / n_len, n_len > 1e-6);
    let n = select(-n_raw, n_raw, dot(n_raw, v) >= 0.0);

    var base_col = pal.rgb;
    if (cam.display_params.x > 0.5) {
        base_col = turbo_colormap(in.scalar);
    } else if (!front_facing && cam.section_pick.x > 0.5) {
        base_col = mix(base_col * 0.78, vec3<f32>(0.34, 0.30, 0.26), 0.30);
    }

    let ndv = max(dot(n, v), 0.0);
    let fresnel = pow(1.0 - ndv, 2.4);

    let dn = fwidth(n);
    let cavity = clamp(length(dn) * 0.55, 0.0, 0.22);
    var color = base_col;
    if (cam.cam_right.w > 0.5) {
        color = base_col * (0.36 + 0.64 * ndv) * (1.0 + cavity * 0.35);
    } else {
        let cam_right = cam.cam_right.xyz;
        let cam_up = cam.cam_up.xyz;


        let key_dir = normalize(v * 0.64 + cam_right * 0.45 + cam_up * 0.62);
        let fill_dir = normalize(v * 0.55 - cam_right * 0.78 - cam_up * 0.28);
        let back_dir = normalize(-v * 0.45 + cam_right * 0.35 + cam_up * 0.82);
        let head_dir = v;

        let roughness = 0.38;
        let f0 = vec3<f32>(0.045);
        let hemi = 0.5 + 0.5 * dot(n, cam_up);
        let ambient = base_col * mix(vec3<f32>(0.16, 0.18, 0.22), vec3<f32>(0.30, 0.33, 0.38), hemi);

        let lit = eval_ggx_light(n, v, key_dir, vec3<f32>(2.45, 2.42, 2.35), base_col, roughness, f0)
            + eval_ggx_light(n, v, fill_dir, vec3<f32>(0.78, 0.88, 1.02), base_col, 0.55, f0)
            + eval_ggx_light(n, v, back_dir, vec3<f32>(0.68, 0.76, 0.92), base_col, 0.45, f0)
            + eval_ggx_light(n, v, head_dir, vec3<f32>(0.35, 0.36, 0.38), base_col, 0.65, f0);

        color = (ambient + lit) * (1.0 + cavity * 0.45) + vec3<f32>(0.06, 0.08, 0.11) * fresnel;
    }

    let selected_id = u32(cam.section_pick.z);
    let hovered_id = u32(cam.section_pick.w);
    let is_selected = (pal.a > 1.5 && pal.a < 2.5) || (selected_id != 0u && in.face_id == selected_id);
    let is_hovered = (pal.a >= 2.5) || (hovered_id != 0u && in.face_id == hovered_id);

    if (is_selected) {
        let gold = vec3<f32>(0.98, 0.76, 0.22);
        color = mix(color, gold, 0.36 + 0.38 * fresnel);
    } else if (is_hovered) {
        let cyan = vec3<f32>(0.28, 0.82, 0.98);
        color = mix(color, cyan, 0.24 + 0.32 * fresnel);
    }
    return color;
}

@fragment
fn surface_fs(in: SurfaceOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    if (!is_unclipped_face(in.face_id) && is_clipped(in.world_pos)) {
        discard;
    }
    let idx = min(in.face_id, arrayLength(&palette) - 1u);
    let pal = palette[idx];
    if (pal.a < 0.01 || (pal.a > 0.01 && pal.a < 0.99)) {
        discard;
    }
    return vec4<f32>(shade_surface(in, front_facing, pal), 1.0);
}

@fragment
fn transparent_fs(in: SurfaceOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    if (is_clipped(in.world_pos)) {
        discard;
    }
    let idx = min(in.face_id, arrayLength(&palette) - 1u);
    let pal = palette[idx];
    if (pal.a <= 0.01 || pal.a >= 0.99) {
        discard;
    }
    return vec4<f32>(shade_surface(in, front_facing, pal), clamp(pal.a, 0.05, 0.95));
}



struct EdgeIn {
    @location(0) pos: vec3<f32>,
    @location(1) face_id_a: u32,
    @location(2) face_id_b: u32,
};

struct EdgeOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) @interpolate(flat) face_id_a: u32,
    @location(2) @interpolate(flat) face_id_b: u32,
};

@vertex
fn edge_vs(in: EdgeIn) -> EdgeOut {
    var out: EdgeOut;
    var p = cam.view_proj * vec4<f32>(in.pos, 1.0);
    p.z += 1.0e-6 * p.w;
    out.clip_pos = p;
    out.world_pos = in.pos;
    out.face_id_a = in.face_id_a;
    out.face_id_b = in.face_id_b;
    return out;
}

fn edge_face_state(fid: u32) -> f32 {
    if (fid == 0u) {
        return -1.0;
    }
    let idx = min(fid, arrayLength(&palette) - 1u);
    return palette[idx].a;
}

@fragment
fn edge_fs(in: EdgeOut) -> @location(0) vec4<f32> {
    let is_sketch_edge = (in.face_id_a == 0u) && (in.face_id_b == 0u);
    if (!is_sketch_edge && !is_unclipped_face(in.face_id_a) && !is_unclipped_face(in.face_id_b) && is_clipped(in.world_pos)) {
        discard;
    }
    let st_a = edge_face_state(in.face_id_a);
    let st_b = edge_face_state(in.face_id_b);
    let has_any = (in.face_id_a != 0u) || (in.face_id_b != 0u);
    let vis_a = (in.face_id_a != 0u) && (st_a >= 0.01);
    let vis_b = (in.face_id_b != 0u) && (st_b >= 0.01);
    if (has_any && !vis_a && !vis_b) {
        discard;
    }
    let selected_id = u32(cam.section_pick.z);
    let hovered_id = u32(cam.section_pick.w);
    let sel_a = (in.face_id_a != 0u) && ((st_a > 1.5 && st_a < 2.5) || (selected_id != 0u && in.face_id_a == selected_id));
    let sel_b = (in.face_id_b != 0u) && ((st_b > 1.5 && st_b < 2.5) || (selected_id != 0u && in.face_id_b == selected_id));
    if (sel_a || sel_b) {
        return vec4<f32>(1.0, 0.84, 0.32, 0.95);
    }
    let hov_a = (in.face_id_a != 0u) && ((st_a >= 2.5) || (hovered_id != 0u && in.face_id_a == hovered_id));
    let hov_b = (in.face_id_b != 0u) && ((st_b >= 2.5) || (hovered_id != 0u && in.face_id_b == hovered_id));
    if (hov_a || hov_b) {
        return vec4<f32>(0.28, 0.82, 0.98, 0.92);
    }
    let dark = cam.display_params.z > 0.5;
    if (!has_any) {
        let sk_col = select(vec3<f32>(0.05, 0.45, 0.85), vec3<f32>(0.22, 0.68, 0.98), dark);
        return vec4<f32>(sk_col, 0.98);
    }
    let col = select(vec3<f32>(0.12, 0.14, 0.18), vec3<f32>(0.08, 0.10, 0.13), dark);
    return vec4<f32>(col, cam.display_params.y);
}



@fragment
fn pick_fs(in: SurfaceOut) -> @location(0) u32 {
    if (!is_unclipped_face(in.face_id) && is_clipped(in.world_pos)) {
        discard;
    }
    let idx = min(in.face_id, arrayLength(&palette) - 1u);
    let a = palette[idx].a;
    if (a < 0.01) {
        discard;
    }
    if (cam.cam_up.w > 0.5 && a < 0.99) {
        discard;
    }
    return in.face_id;
}



struct OriginTriIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct OriginTriOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world_pos: vec3<f32>,
};

@vertex
fn origin_mesh_vs(in: OriginTriIn, @builtin(instance_index) inst: u32) -> OriginTriOut {
    var out: OriginTriOut;
    let base_scale = max(cam.display_params.w, 0.04) * 0.095;
    if (inst == 0u) {
        let lp = in.pos * base_scale;
        let world_p = cam.ucs_origin.xyz
            + cam.ucs_x.xyz * lp.x
            + cam.ucs_y.xyz * lp.y
            + cam.ucs_z.xyz * lp.z;
        let world_n = normalize(
            cam.ucs_x.xyz * in.normal.x
            + cam.ucs_y.xyz * in.normal.y
            + cam.ucs_z.xyz * in.normal.z
        );
        out.clip_pos = cam.view_proj * vec4<f32>(world_p, 1.0);
        out.normal = world_n;
        out.color = in.color;
        out.world_pos = world_p;
    } else {

        let world_p = in.pos * (base_scale * 0.62);
        out.clip_pos = cam.view_proj * vec4<f32>(world_p, 1.0);
        out.normal = in.normal;
        out.color = vec4<f32>(in.color.rgb * 0.65, in.color.a * 0.36);
        out.world_pos = world_p;
    }
    return out;
}

@fragment
fn origin_mesh_fs(in: OriginTriOut) -> @location(0) vec4<f32> {
    if (in.color.a < 0.5) {

        return in.color;
    }
    let v = normalize(cam.camera_pos.xyz - in.world_pos);
    let n_len = length(in.normal);
    let n = select(v, in.normal / n_len, n_len > 1e-5);
    let nd = max(dot(n, v), 0.0);
    let shade = 0.46 + 0.54 * nd;
    let spec = pow(nd, 24.0) * 0.18;
    return vec4<f32>(in.color.rgb * shade + vec3<f32>(spec), in.color.a);
}

struct AuxLineIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct AuxLineOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn aux_line_vs(in: AuxLineIn, @builtin(instance_index) inst: u32) -> AuxLineOut {
    var out: AuxLineOut;
    let base_scale = max(cam.display_params.w, 0.04) * 0.095;
    if (inst == 0u) {
        let lp = in.pos * base_scale;
        let world_p = cam.ucs_origin.xyz
            + cam.ucs_x.xyz * lp.x
            + cam.ucs_y.xyz * lp.y
            + cam.ucs_z.xyz * lp.z;
        out.clip_pos = cam.view_proj * vec4<f32>(world_p, 1.0);
        out.color = in.color;
    } else {
        let scaled_pos = in.pos * (base_scale * 0.62);
        out.clip_pos = cam.view_proj * vec4<f32>(scaled_pos, 1.0);
        out.color = vec4<f32>(in.color.rgb * 0.65, in.color.a * 0.35);
    }
    return out;
}

@fragment
fn aux_line_fs(in: AuxLineOut) -> @location(0) vec4<f32> {
    return in.color;
}



struct GridVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) near_pt: vec3<f32>,
    @location(1) far_pt: vec3<f32>,
    @location(2) focus_xy: vec2<f32>,
};

fn unproject_ndc(ndc: vec3<f32>) -> vec3<f32> {
    let p = cam.inv_view_proj * vec4<f32>(ndc, 1.0);
    return p.xyz / p.w;
}

@vertex
fn inf_grid_vs(@builtin(vertex_index) idx: u32) -> GridVsOut {
    var tri = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    let xy = tri[idx];
    var out: GridVsOut;
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    out.near_pt = unproject_ndc(vec3<f32>(xy, 1.0));
    out.far_pt  = unproject_ndc(vec3<f32>(xy, 0.0002));


    let u_orig = cam.ucs_origin.xyz;
    let u_x = cam.ucs_x.xyz;
    let u_y = cam.ucs_y.xyz;
    let u_z = cam.ucs_z.xyz;
    let cam_rel = cam.camera_pos.xyz - u_orig;
    let cam_uv = vec2<f32>(dot(cam_rel, u_x), dot(cam_rel, u_y));

    let c_near = unproject_ndc(vec3<f32>(0.0, 0.0, 1.0));
    let c_far  = unproject_ndc(vec3<f32>(0.0, 0.0, 0.0002));
    let c_dir = c_far - c_near;
    let c_den = dot(c_dir, u_z);
    var focus = cam_uv;
    if (abs(c_den) > 1e-5) {
        let ct = dot(u_orig - c_near, u_z) / c_den;
        if (ct > 0.0) {
            let hit = c_near + ct * c_dir;
            let hit_rel = hit - u_orig;
            let hit_uv = vec2<f32>(dot(hit_rel, u_x), dot(hit_rel, u_y));
            let max_shift = max(cam.display_params.w * 4.0, 10.0);
            let delta = hit_uv - cam_uv;
            let dlen = length(delta);
            focus = cam_uv + delta * min(1.0, max_shift / max(dlen, 1e-4));
        }
    }
    out.focus_xy = focus;
    return out;
}

struct GridFsOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

fn grid_line_factor(coord: vec2<f32>, scale: f32, width_px: f32) -> f32 {
    let c = coord / scale;
    let deriv = max(fwidth(c), vec2<f32>(1e-5));
    let g = abs(fract(c - 0.5) - 0.5) / (deriv * width_px);
    let line = min(g.x, g.y);

    let aa = 1.0 - min(line, 1.0);
    let nyquist = clamp(1.0 - max(deriv.x, deriv.y) * 1.6, 0.0, 1.0);
    return aa * nyquist;
}

@fragment
fn inf_grid_fs(in: GridVsOut) -> GridFsOut {
    let u_orig = cam.ucs_origin.xyz;
    let u_x = cam.ucs_x.xyz;
    let u_y = cam.ucs_y.xyz;
    let u_z = cam.ucs_z.xyz;

    let ray_dir = in.far_pt - in.near_pt;
    let denom = dot(ray_dir, u_z);
    if (abs(denom) < 1e-6) {
        discard;
    }
    let t = dot(u_orig - in.near_pt, u_z) / denom;
    if (t <= 0.0) {
        discard;
    }

    let world_p = in.near_pt + t * ray_dir;
    let clip_p = cam.view_proj * vec4<f32>(world_p, 1.0);
    if (clip_p.w <= 0.0) {
        discard;
    }
    let frag_z = clip_p.z / clip_p.w;
    if (frag_z <= 0.0 || frag_z >= 1.0) {
        discard;
    }

    let rel_p = world_p - u_orig;
    let uv = vec2<f32>(dot(rel_p, u_x), dot(rel_p, u_y));


    let cam_dist = max(cam.display_params.w, 0.05);
    let to_pt = world_p - cam.camera_pos.xyz;
    let ray_len = max(length(to_pt), 1e-5);
    let grazing = smoothstep(0.012, 0.18, abs(dot(to_pt, u_z)) / ray_len);

    let max_rad = max(cam_dist * 6.5, 4.0);
    let radial = 1.0 - smoothstep(max_rad * 0.15, max_rad, length(uv - in.focus_xy));
    let fade = radial * radial * grazing;
    if (fade < 0.004) {
        discard;
    }


    const INV_LOG2_10: f32 = 0.30103;
    let log_d = log2(cam_dist * 0.12) * INV_LOG2_10;
    let base_exp = floor(log_d);
    let frac = fract(log_d);

    let s0 = pow(10.0, base_exp);
    let s1 = s0 * 10.0;
    let s2 = s1 * 10.0;

    let w_fine   = 1.0 - smoothstep(0.0, 0.82, frac);
    let w_coarse = smoothstep(0.18, 1.0, frac);

    let g0 = grid_line_factor(uv, s0, 0.85) * w_fine;
    let g1 = grid_line_factor(uv, s1, 0.95 + 0.25 * frac);
    let g2 = grid_line_factor(uv, s2, 1.20) * w_coarse;

    let dark = cam.display_params.z > 0.5;
    let minor_rgb = select(vec3<f32>(0.58, 0.62, 0.68), vec3<f32>(0.42, 0.47, 0.54), dark);
    let major_rgb = select(vec3<f32>(0.36, 0.41, 0.48), vec3<f32>(0.58, 0.64, 0.72), dark);

    let minor_a = max(g0 * 0.16, g1 * (0.18 + 0.18 * frac));
    let major_a = max(g1 * 0.36 * frac, g2 * 0.38);
    let major_mix = clamp(major_a / max(minor_a + major_a, 1e-4), 0.0, 1.0);

    var alpha = max(minor_a, major_a) * fade;
    var rgb = mix(minor_rgb, major_rgb, major_mix);


    let px_deriv = max(fwidth(uv), vec2<f32>(1e-5));
    let x_axis = 1.0 - min(abs(uv.y) / (px_deriv.y * 1.25), 1.0);
    let y_axis = 1.0 - min(abs(uv.x) / (px_deriv.x * 1.25), 1.0);

    if (x_axis > 0.04) {
        rgb = mix(rgb, vec3<f32>(0.86, 0.30, 0.30), x_axis * 0.85);
        alpha = max(alpha, x_axis * 0.62 * fade);
    }
    if (y_axis > 0.04) {
        rgb = mix(rgb, vec3<f32>(0.26, 0.76, 0.44), y_axis * 0.85);
        alpha = max(alpha, y_axis * 0.62 * fade);
    }

    if (alpha < 0.006) {
        discard;
    }

    var out: GridFsOut;
    out.color = vec4<f32>(rgb, alpha);
    out.depth = frag_z;
    return out;
}



@group(0) @binding(0) var blit_tex: texture_2d<f32>;
@group(0) @binding(1) var blit_sampler: sampler;

@fragment
fn blit_fs(in: BgOut) -> @location(0) vec4<f32> {
    return textureSample(blit_tex, blit_sampler, in.uv);
}

@fragment
fn stencil_mask_fs(in: SurfaceOut) {
    if (is_clipped(in.world_pos)) {
        discard;
    }
    let idx = min(in.face_id, arrayLength(&palette) - 1u);
    let pal = palette[idx];
    if (pal.a < 0.99) {
        discard;
    }
}

struct CapOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) plane_idx: u32,
};

@vertex
fn stencil_cap_vs(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> CapOut {
    let p = cam.section_planes[inst];
    let n_len = length(p.xyz);
    let n = select(vec3<f32>(0.0, 0.0, 1.0), p.xyz / n_len, n_len > 1e-6);
    let ref_up = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.92);
    let t_u = normalize(cross(ref_up, n));
    let t_v = cross(n, t_u);

    let bbox_c = vec3<f32>(cam.ucs_x.w, cam.ucs_y.w, cam.ucs_z.w);
    let dist_to_plane = dot(bbox_c, n) - (p.w / max(n_len, 1e-6));
    let plane_center = bbox_c - n * dist_to_plane;
    let extent = max(cam.camera_pos.w * 2.4, 2.0);

    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = corners[vid] * extent;
    let wp = plane_center + t_u * c.x + t_v * c.y;

    var out: CapOut;
    out.clip_pos = cam.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.uv = c;
    out.plane_idx = inst;
    return out;
}

@fragment
fn stencil_cap_fs(in: CapOut) -> @location(0) vec4<f32> {
    let count = u32(cam.section_pick.x + 0.5);
    for (var i = 0u; i < count; i = i + 1u) {
        if (i == in.plane_idx) {
            continue;
        }
        let p = cam.section_planes[i];
        if (dot(in.world_pos, p.xyz) - p.w > 1e-5) {
            discard;
        }
    }
    let dark = cam.display_params.z > 0.5;
    let hatch_period = max(cam.display_params.w * 0.022, 1e-4);
    let diag = (in.uv.x + in.uv.y) / hatch_period;
    let fw = max(fwidth(diag), 1e-4);
    let line_dist = abs(fract(diag) - 0.5);
    let hatch = 1.0 - smoothstep(0.05, 0.05 + fw * 1.4, line_dist);
    let base_rgb = select(vec3<f32>(0.76, 0.80, 0.85), vec3<f32>(0.36, 0.43, 0.52), dark);
    let hatch_rgb = select(vec3<f32>(0.52, 0.58, 0.66), vec3<f32>(0.54, 0.64, 0.76), dark);
    let rgb = mix(base_rgb, hatch_rgb, hatch * 0.42);
    return vec4<f32>(rgb, 1.0);
}

