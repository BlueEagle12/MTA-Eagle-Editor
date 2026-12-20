use super::super::*;
use std::cell::RefCell;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct BatchVertex {
    pub(crate) pos: [f32; 3],
    pub(crate) color: [f32; 4],
}

struct DynamicBatchState {
    vbo: u32,
    capacity_bytes: usize,
    vertices: Vec<BatchVertex>,
}

impl Default for DynamicBatchState {
    fn default() -> Self {
        Self {
            vbo: 0,
            capacity_bytes: 0,
            vertices: Vec::with_capacity(4096),
        }
    }
}

thread_local! {
    static DYNAMIC_BATCH: RefCell<DynamicBatchState> = RefCell::new(DynamicBatchState::default());
}

pub(crate) struct BatchBuilder<'a> {
    vertices: &'a mut Vec<BatchVertex>,
}

impl BatchBuilder<'_> {
    #[inline]
    pub(crate) fn push_vertex(&mut self, pos: Vec3, color: [f32; 4]) {
        self.vertices.push(BatchVertex {
            pos: [pos.x, pos.y, pos.z],
            color,
        });
    }

    #[inline]
    pub(crate) fn push_line(&mut self, a: Vec3, b: Vec3, color: [f32; 4]) {
        self.push_vertex(a, color);
        self.push_vertex(b, color);
    }

    #[inline]
    pub(crate) fn push_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4]) {
        self.push_vertex(a, color);
        self.push_vertex(b, color);
        self.push_vertex(c, color);
    }
}

/// Streams vertices built by `fill` through a persistent VBO (with buffer
/// orphaning) in a single `gl::DrawArrays` call, replacing immediate-mode
/// `gl::Begin`/`gl::End` loops.
pub(crate) unsafe fn draw_dynamic_batch(
    mode: gl::types::GLenum,
    fill: impl FnOnce(&mut BatchBuilder<'_>),
) {
    DYNAMIC_BATCH.with(|cell| {
        let mut state = cell.borrow_mut();
        state.vertices.clear();
        {
            let mut builder = BatchBuilder {
                vertices: &mut state.vertices,
            };
            fill(&mut builder);
        }
        let count = state.vertices.len();
        if count == 0 {
            return;
        }
        let byte_len = count * std::mem::size_of::<BatchVertex>();
        unsafe {
            if state.vbo == 0 {
                gl::GenBuffers(1, &mut state.vbo);
            }
            gl::BindBuffer(gl::ARRAY_BUFFER, state.vbo);
            if byte_len > state.capacity_bytes {
                state.capacity_bytes = byte_len.next_power_of_two().max(64 * 1024);
                gl::BufferData(
                    gl::ARRAY_BUFFER,
                    state.capacity_bytes as isize,
                    std::ptr::null(),
                    gl::STREAM_DRAW,
                );
            } else {
                // Orphan the previous buffer store so the driver never stalls
                // waiting for the prior draw call to finish reading it.
                gl::BufferData(
                    gl::ARRAY_BUFFER,
                    state.capacity_bytes as isize,
                    std::ptr::null(),
                    gl::STREAM_DRAW,
                );
            }
            gl::BufferSubData(
                gl::ARRAY_BUFFER,
                0,
                byte_len as isize,
                state.vertices.as_ptr() as *const c_void,
            );
            let stride = std::mem::size_of::<BatchVertex>() as i32;
            gl::EnableClientState(gl::VERTEX_ARRAY);
            gl::EnableClientState(gl::COLOR_ARRAY);
            gl::VertexPointer(
                3,
                gl::FLOAT,
                stride,
                std::mem::offset_of!(BatchVertex, pos) as *const c_void,
            );
            gl::ColorPointer(
                4,
                gl::FLOAT,
                stride,
                std::mem::offset_of!(BatchVertex, color) as *const c_void,
            );
            gl::DrawArrays(mode, 0, count.min(i32::MAX as usize) as i32);
            gl::DisableClientState(gl::COLOR_ARRAY);
            gl::DisableClientState(gl::VERTEX_ARRAY);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
        state.vertices.clear();
    });
}

// ============================================================================
// Built-in GLSL 130 World Shader (replaces fixed-function world state churn)
// ============================================================================

const WORLD_VERT_SRC: &str = r#"#version 130
uniform int u_use_lighting;
uniform int u_double_sided;
out vec2 v_uv0;
out vec2 v_uv1;
out vec4 v_color;
out float v_fog_dist;

void main() {
    vec4 eye_pos = gl_ModelViewMatrix * gl_Vertex;
    gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex;
    v_uv0 = gl_MultiTexCoord0.xy;
    v_uv1 = gl_MultiTexCoord1.xy;
    v_fog_dist = length(eye_pos.xyz);

    if (u_use_lighting == 0) {
        v_color = gl_Color;
        return;
    }

    vec3 n = normalize(gl_NormalMatrix * gl_Normal);
    vec3 l_dir;
    float atten = 1.0;
    if (gl_LightSource[0].position.w == 0.0) {
        l_dir = normalize(gl_LightSource[0].position.xyz);
    } else {
        vec3 to_light = gl_LightSource[0].position.xyz - eye_pos.xyz;
        float dist = length(to_light);
        l_dir = dist > 0.0001 ? (to_light / dist) : vec3(0.0, 0.0, 1.0);
        atten = 1.0 / max(
            gl_LightSource[0].constantAttenuation
                + gl_LightSource[0].linearAttenuation * dist
                + gl_LightSource[0].quadraticAttenuation * dist * dist,
            0.0001
        );
        if (gl_LightSource[0].spotCutoff < 180.0) {
            float spot_dot = dot(-l_dir, normalize(gl_LightSource[0].spotDirection));
            if (spot_dot < gl_LightSource[0].spotCosCutoff) {
                atten = 0.0;
            } else {
                atten *= pow(max(spot_dot, 0.0), gl_LightSource[0].spotExponent);
            }
        }
    }

    float ndotl = dot(n, l_dir);
    if (u_double_sided != 0) {
        ndotl = abs(ndotl);
    } else {
        ndotl = max(ndotl, 0.0);
    }

    vec3 ambient = gl_LightModel.ambient.rgb + gl_LightSource[0].ambient.rgb * atten;
    vec3 diffuse = gl_LightSource[0].diffuse.rgb * (ndotl * atten);
    vec3 lit = gl_FrontMaterial.emission.rgb + gl_Color.rgb * (ambient + diffuse);
    v_color = vec4(clamp(lit, 0.0, 1.0), gl_Color.a);
}
"#;

const WORLD_FRAG_SRC: &str = r#"#version 130
uniform sampler2D u_diffuse;
uniform sampler2D u_lightmap;
uniform int u_has_diffuse;
uniform int u_has_lightmap;
uniform float u_alpha_cutoff;
uniform int u_fog_enabled;
uniform float u_fog_start;
uniform float u_fog_end;
uniform vec3 u_fog_color;

in vec2 v_uv0;
in vec2 v_uv1;
in vec4 v_color;
in float v_fog_dist;

void main() {
    vec4 base = u_has_diffuse != 0
        ? texture2D(u_diffuse, v_uv0) * v_color
        : vec4(0.78, 0.78, 0.74, 1.0) * v_color;

    if (u_alpha_cutoff > 0.0 && base.a <= u_alpha_cutoff) {
        discard;
    }

    if (u_has_lightmap != 0) {
        base.rgb *= texture2D(u_lightmap, v_uv1).rgb;
    }

    if (u_fog_enabled != 0) {
        float fog_factor = clamp(
            (u_fog_end - v_fog_dist) / max(u_fog_end - u_fog_start, 0.001),
            0.0,
            1.0
        );
        base.rgb = mix(u_fog_color, base.rgb, fog_factor);
    }

    gl_FragColor = base;
}
"#;

#[derive(Clone, Copy)]
pub(crate) struct WorldShaderProgram {
    pub(crate) id: u32,
    pub(crate) u_use_lighting: i32,
    pub(crate) u_double_sided: i32,
    pub(crate) u_diffuse: i32,
    pub(crate) u_lightmap: i32,
    pub(crate) u_has_diffuse: i32,
    pub(crate) u_has_lightmap: i32,
    pub(crate) u_alpha_cutoff: i32,
    pub(crate) u_fog_enabled: i32,
    pub(crate) u_fog_start: i32,
    pub(crate) u_fog_end: i32,
    pub(crate) u_fog_color: i32,
}

enum WorldShaderSlot {
    Uninitialized,
    Ready(WorldShaderProgram),
    Unavailable,
}

#[derive(Clone, Copy)]
pub(crate) struct WorldFogParams {
    pub(crate) enabled: bool,
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) color: [f32; 3],
}

impl Default for WorldFogParams {
    fn default() -> Self {
        Self {
            enabled: false,
            start: 0.0,
            end: 1000.0,
            color: [0.5, 0.5, 0.5],
        }
    }
}

struct WorldShaderState {
    slot: WorldShaderSlot,
    fog: WorldFogParams,
    bound: bool,
}

impl Default for WorldShaderState {
    fn default() -> Self {
        Self {
            slot: WorldShaderSlot::Uninitialized,
            fog: WorldFogParams::default(),
            bound: false,
        }
    }
}

thread_local! {
    static WORLD_SHADER: RefCell<WorldShaderState> = RefCell::new(WorldShaderState::default());
}

unsafe fn compile_world_shader_stage(stage: gl::types::GLenum, source: &str) -> Option<u32> {
    unsafe {
        let shader = gl::CreateShader(stage);
        if shader == 0 {
            return None;
        }
        let ptr = source.as_ptr() as *const gl::types::GLchar;
        let len = source.len() as gl::types::GLint;
        gl::ShaderSource(shader, 1, &ptr, &len);
        gl::CompileShader(shader);
        let mut status = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut status);
        if status == 0 {
            gl::DeleteShader(shader);
            return None;
        }
        Some(shader)
    }
}

unsafe fn uniform_loc(program: u32, name: &str) -> i32 {
    let Ok(cstr) = CString::new(name) else {
        return -1;
    };
    unsafe { gl::GetUniformLocation(program, cstr.as_ptr()) }
}

unsafe fn compile_world_shader() -> Option<WorldShaderProgram> {
    unsafe {
        let vs = compile_world_shader_stage(gl::VERTEX_SHADER, WORLD_VERT_SRC)?;
        let Some(fs) = compile_world_shader_stage(gl::FRAGMENT_SHADER, WORLD_FRAG_SRC) else {
            gl::DeleteShader(vs);
            return None;
        };
        let id = gl::CreateProgram();
        if id == 0 {
            gl::DeleteShader(vs);
            gl::DeleteShader(fs);
            return None;
        }
        gl::AttachShader(id, vs);
        gl::AttachShader(id, fs);
        gl::LinkProgram(id);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut status = 0;
        gl::GetProgramiv(id, gl::LINK_STATUS, &mut status);
        if status == 0 {
            gl::DeleteProgram(id);
            return None;
        }
        Some(WorldShaderProgram {
            id,
            u_use_lighting: uniform_loc(id, "u_use_lighting"),
            u_double_sided: uniform_loc(id, "u_double_sided"),
            u_diffuse: uniform_loc(id, "u_diffuse"),
            u_lightmap: uniform_loc(id, "u_lightmap"),
            u_has_diffuse: uniform_loc(id, "u_has_diffuse"),
            u_has_lightmap: uniform_loc(id, "u_has_lightmap"),
            u_alpha_cutoff: uniform_loc(id, "u_alpha_cutoff"),
            u_fog_enabled: uniform_loc(id, "u_fog_enabled"),
            u_fog_start: uniform_loc(id, "u_fog_start"),
            u_fog_end: uniform_loc(id, "u_fog_end"),
            u_fog_color: uniform_loc(id, "u_fog_color"),
        })
    }
}

pub(crate) fn set_world_shader_fog(fog: WorldFogParams) {
    WORLD_SHADER.with(|cell| {
        cell.borrow_mut().fog = fog;
    });
}

pub(crate) unsafe fn ensure_world_shader_program() -> Option<(WorldShaderProgram, WorldFogParams)> {
    WORLD_SHADER.with(|cell| {
        let mut state = cell.borrow_mut();
        if matches!(state.slot, WorldShaderSlot::Uninitialized) {
            state.slot = match unsafe { compile_world_shader() } {
                Some(program) => WorldShaderSlot::Ready(program),
                None => WorldShaderSlot::Unavailable,
            };
        }
        match state.slot {
            WorldShaderSlot::Ready(program) => Some((program, state.fog)),
            _ => None,
        }
    })
}

pub(crate) unsafe fn unbind_world_shader() {
    WORLD_SHADER.with(|cell| {
        let mut state = cell.borrow_mut();
        state.bound = false;
    });
    unsafe {
        gl::UseProgram(0);
    }
}

pub(crate) fn mark_world_shader_unbound() {
    WORLD_SHADER.with(|cell| {
        cell.borrow_mut().bound = false;
    });
}

// ============================================================================
// WorldCell VAO cache (turns 9 gl::*Pointer calls per cell into 1 BindVertexArray)
// ============================================================================

thread_local! {
    static WORLD_VAOS: RefCell<HashMap<(u32, u8), u32>> = RefCell::new(HashMap::new());
}

fn world_color_mode_key(color_mode: WorldVertexColorMode) -> u8 {
    match color_mode {
        WorldVertexColorMode::Shaded => 0,
        WorldVertexColorMode::Unshaded => 1,
    }
}

pub(crate) unsafe fn bind_world_vbo_vao(
    vbo: u32,
    color_mode: WorldVertexColorMode,
    setup: impl FnOnce(),
) {
    let key = (vbo, world_color_mode_key(color_mode));
    let cached = WORLD_VAOS.with(|map| map.borrow().get(&key).copied());
    if let Some(vao) = cached {
        unsafe {
            gl::BindVertexArray(vao);
        }
        return;
    }
    let mut vao = 0u32;
    unsafe {
        gl::GenVertexArrays(1, &mut vao);
        if vao != 0 {
            gl::BindVertexArray(vao);
            setup();
            WORLD_VAOS.with(|map| {
                map.borrow_mut().insert(key, vao);
            });
        } else {
            setup();
        }
    }
}

pub(crate) unsafe fn unbind_world_vao() {
    unsafe {
        gl::BindVertexArray(0);
    }
}

pub(crate) unsafe fn evict_world_vbo_vaos(vbo: u32) {
    if vbo == 0 {
        return;
    }
    WORLD_VAOS.with(|map| {
        let mut map = map.borrow_mut();
        for mode in [0u8, 1u8] {
            if let Some(vao) = map.remove(&(vbo, mode))
                && vao != 0
            {
                unsafe {
                    gl::DeleteVertexArrays(1, &vao);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_builder_emits_expected_vertex_counts() {
        let mut vertices = Vec::new();
        let mut builder = BatchBuilder {
            vertices: &mut vertices,
        };
        let white = [1.0, 1.0, 1.0, 1.0];
        builder.push_line(Vec3::ZERO, Vec3::X, white);
        builder.push_triangle(Vec3::ZERO, Vec3::X, Vec3::Y, white);
        assert_eq!(vertices.len(), 2 + 3);
        assert_eq!(
            std::mem::size_of::<BatchVertex>(),
            7 * std::mem::size_of::<f32>()
        );
    }
}
