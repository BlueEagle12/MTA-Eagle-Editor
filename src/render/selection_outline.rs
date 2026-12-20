use super::super::*;
use std::cell::RefCell;

const MASK_VERT_SRC: &str = r#"#version 130
void main() {
    gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex;
}
"#;

const MASK_FRAG_SRC: &str = r#"#version 130
uniform vec4 u_outline_color;
out vec4 o_color;
void main() {
    o_color = u_outline_color;
}
"#;

const COMPOSITE_VERT_SRC: &str = r#"#version 130
void main() {
    gl_Position = vec4(gl_Vertex.xy, 0.0, 1.0);
}
"#;

// Ported from Clawframe's selection_outline_composite_fragment_shader.inl:
// 9x9 distance-field silhouette border with anti-aliased edge falloff and
// complementary visible (LEQUAL) / occluded-dashed (GREATER) depth testing.
const COMPOSITE_FRAG_SRC: &str = r#"#version 130
uniform sampler2D u_selection_mask;
uniform sampler2D u_selection_depth;
uniform ivec2 u_viewport_origin;
uniform int u_occluded;
out vec4 o_color;

void main() {
    ivec2 size = textureSize(u_selection_mask, 0);
    ivec2 pixel = ivec2(gl_FragCoord.xy) - u_viewport_origin;
    if (any(lessThan(pixel, ivec2(0))) || any(greaterThanEqual(pixel, size))) {
        discard;
    }
    if (texelFetch(u_selection_mask, pixel, 0).a > 0.0) {
        discard;
    }
    float nearest = 5.0;
    float depth = 1.0;
    vec4 color = vec4(0.0);
    ivec2 edge_offset = ivec2(0);
    for (int y = -4; y <= 4; ++y) {
        for (int x = -4; x <= 4; ++x) {
            float dist = length(vec2(x, y));
            ivec2 tap = pixel + ivec2(x, y);
            if (dist > 4.5 || any(lessThan(tap, ivec2(0))) || any(greaterThanEqual(tap, size))) {
                continue;
            }
            vec4 sample_color = texelFetch(u_selection_mask, tap, 0);
            if (sample_color.a > 0.0 && dist <= nearest) {
                float sample_depth = texelFetch(u_selection_depth, tap, 0).r;
                if (dist < nearest || sample_depth < depth) {
                    nearest = dist;
                    color = sample_color;
                    depth = sample_depth;
                    edge_offset = ivec2(x, y);
                }
            }
        }
    }
    if (color.a <= 0.0) {
        discard;
    }
    color.a *= 1.0 - smoothstep(3.2, 4.5, nearest);
    if (u_occluded != 0) {
        // Follow the dominant edge tangent so horizontal, vertical and diagonal
        // borders all retain gaps. Screen-space dashes stay still between frames.
        int along_edge = abs(edge_offset.y) > abs(edge_offset.x) ? pixel.x : pixel.y;
        if ((along_edge % 12) >= 5) {
            discard;
        }
        color.a *= 0.78;
    }
    o_color = color;
    // Test the selected surface's depth against the scene, without writing scene depth.
    gl_FragDepth = max(0.0, depth - 0.000001);
}
"#;

pub(crate) struct OutlineEntry<'a> {
    pub(crate) mesh: &'a RenderMesh,
    pub(crate) model: Mat4,
    pub(crate) color: [f32; 4],
}

struct OutlinePrograms {
    mask_program: u32,
    u_outline_color: i32,
    composite_program: u32,
    u_selection_mask: i32,
    u_selection_depth: i32,
    u_viewport_origin: i32,
    u_occluded: i32,
    fullscreen_vbo: u32,
}

enum OutlinePipelineSlot {
    Uninitialized,
    Ready(OutlinePrograms),
    Unavailable,
}

struct OutlineTarget {
    fbo: u32,
    mask_tex: u32,
    depth_tex: u32,
    width: i32,
    height: i32,
}

impl Default for OutlineTarget {
    fn default() -> Self {
        Self {
            fbo: 0,
            mask_tex: 0,
            depth_tex: 0,
            width: 0,
            height: 0,
        }
    }
}

struct SelectionOutlineState {
    pipeline: OutlinePipelineSlot,
    target: OutlineTarget,
}

impl Default for SelectionOutlineState {
    fn default() -> Self {
        Self {
            pipeline: OutlinePipelineSlot::Uninitialized,
            target: OutlineTarget::default(),
        }
    }
}

thread_local! {
    static SELECTION_OUTLINE: RefCell<SelectionOutlineState> =
        RefCell::new(SelectionOutlineState::default());
}

unsafe fn compile_stage(stage: gl::types::GLenum, source: &str) -> Option<u32> {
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

unsafe fn link_program(vert_src: &str, frag_src: &str) -> Option<u32> {
    unsafe {
        let vs = compile_stage(gl::VERTEX_SHADER, vert_src)?;
        let Some(fs) = compile_stage(gl::FRAGMENT_SHADER, frag_src) else {
            gl::DeleteShader(vs);
            return None;
        };
        let program = gl::CreateProgram();
        if program == 0 {
            gl::DeleteShader(vs);
            gl::DeleteShader(fs);
            return None;
        }
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::LinkProgram(program);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut status = 0;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut status);
        if status == 0 {
            gl::DeleteProgram(program);
            return None;
        }
        Some(program)
    }
}

unsafe fn uniform_loc(program: u32, name: &str) -> i32 {
    let Ok(cstr) = CString::new(name) else {
        return -1;
    };
    unsafe { gl::GetUniformLocation(program, cstr.as_ptr()) }
}

unsafe fn init_programs() -> Option<OutlinePrograms> {
    unsafe {
        let mask_program = link_program(MASK_VERT_SRC, MASK_FRAG_SRC)?;
        let Some(composite_program) = link_program(COMPOSITE_VERT_SRC, COMPOSITE_FRAG_SRC) else {
            gl::DeleteProgram(mask_program);
            return None;
        };
        let mut fullscreen_vbo = 0u32;
        gl::GenBuffers(1, &mut fullscreen_vbo);
        if fullscreen_vbo == 0 {
            gl::DeleteProgram(mask_program);
            gl::DeleteProgram(composite_program);
            return None;
        }
        let tri: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
        gl::BindBuffer(gl::ARRAY_BUFFER, fullscreen_vbo);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            std::mem::size_of_val(&tri) as isize,
            tri.as_ptr() as *const c_void,
            gl::STATIC_DRAW,
        );
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);

        Some(OutlinePrograms {
            mask_program,
            u_outline_color: uniform_loc(mask_program, "u_outline_color"),
            composite_program,
            u_selection_mask: uniform_loc(composite_program, "u_selection_mask"),
            u_selection_depth: uniform_loc(composite_program, "u_selection_depth"),
            u_viewport_origin: uniform_loc(composite_program, "u_viewport_origin"),
            u_occluded: uniform_loc(composite_program, "u_occluded"),
            fullscreen_vbo,
        })
    }
}

unsafe fn destroy_target(target: &mut OutlineTarget) {
    unsafe {
        if target.fbo != 0 {
            gl::DeleteFramebuffers(1, &target.fbo);
        }
        if target.mask_tex != 0 {
            gl::DeleteTextures(1, &target.mask_tex);
        }
        if target.depth_tex != 0 {
            gl::DeleteTextures(1, &target.depth_tex);
        }
    }
    *target = OutlineTarget::default();
}

unsafe fn ensure_target(
    target: &mut OutlineTarget,
    width: i32,
    height: i32,
    previous_fbo: u32,
) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    if target.fbo != 0 && target.width == width && target.height == height {
        return true;
    }
    unsafe {
        if target.fbo == 0 {
            gl::GenFramebuffers(1, &mut target.fbo);
            gl::GenTextures(1, &mut target.mask_tex);
            gl::GenTextures(1, &mut target.depth_tex);
            if target.fbo == 0 || target.mask_tex == 0 || target.depth_tex == 0 {
                destroy_target(target);
                return false;
            }
        }

        gl::BindTexture(gl::TEXTURE_2D, target.mask_tex);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::RGBA8 as i32,
            width,
            height,
            0,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            std::ptr::null(),
        );

        gl::BindTexture(gl::TEXTURE_2D, target.depth_tex);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_COMPARE_MODE, gl::NONE as i32);
        gl::TexImage2D(
            gl::TEXTURE_2D,
            0,
            gl::DEPTH_COMPONENT24 as i32,
            width,
            height,
            0,
            gl::DEPTH_COMPONENT,
            gl::UNSIGNED_INT,
            std::ptr::null(),
        );
        gl::BindTexture(gl::TEXTURE_2D, 0);

        gl::BindFramebuffer(gl::FRAMEBUFFER, target.fbo);
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            target.mask_tex,
            0,
        );
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::DEPTH_ATTACHMENT,
            gl::TEXTURE_2D,
            target.depth_tex,
            0,
        );
        let complete = gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE;
        gl::BindFramebuffer(gl::FRAMEBUFFER, previous_fbo);
        if !complete {
            destroy_target(target);
            return false;
        }
        target.width = width;
        target.height = height;
        true
    }
}

/// Projects each outlined object's local bounding box into viewport pixels and
/// returns the tight scissor rectangle `(x, y, w, h)` in window coordinates
/// (padded by 5 px for the 9x9 filter kernel). Falls back to the full viewport
/// when any corner intersects or lies behind the near plane.
fn compute_outline_scissor_rect(
    entries: &[OutlineEntry<'_>],
    vp: Mat4,
    viewport: [i32; 4],
) -> Option<[i32; 4]> {
    let [vx, vy, vw, vh] = viewport;
    if vw <= 0 || vh <= 0 || entries.is_empty() {
        return None;
    }
    let mut min_x = vw as f32;
    let mut min_y = vh as f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    let mut any_corner = false;

    for entry in entries {
        let bmin = entry.mesh.bounds.min;
        let bmax = entry.mesh.bounds.max;
        if !bmin.is_finite() || !bmax.is_finite() {
            return Some(viewport);
        }
        let mvp = vp * entry.model;
        for corner in 0..8 {
            let x = if (corner & 1) != 0 { bmax.x } else { bmin.x };
            let y = if (corner & 2) != 0 { bmax.y } else { bmin.y };
            let z = if (corner & 4) != 0 { bmax.z } else { bmin.z };
            let clip = mvp * Vec4::new(x, y, z, 1.0);
            if !clip.w.is_finite() || clip.w <= 0.00001 || !clip.z.is_finite() || clip.z < -clip.w {
                return Some(viewport);
            }
            let px = (clip.x / clip.w * 0.5 + 0.5) * vw as f32;
            let py = (clip.y / clip.w * 0.5 + 0.5) * vh as f32;
            if !px.is_finite() || !py.is_finite() {
                return Some(viewport);
            }
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
            any_corner = true;
        }
    }

    if !any_corner {
        return None;
    }
    let left = (min_x - 5.0).floor().clamp(0.0, vw as f32) as i32;
    let bottom = (min_y - 5.0).floor().clamp(0.0, vh as f32) as i32;
    let right = (max_x + 5.0).ceil().clamp(left as f32, vw as f32) as i32;
    let top = (max_y + 5.0).ceil().clamp(bottom as f32, vh as f32) as i32;
    let sw = right - left;
    let sh = top - bottom;
    if sw <= 0 || sh <= 0 {
        return None;
    }
    Some([vx + left, vy + bottom, sw, sh])
}

unsafe fn draw_mesh_silhouette(mesh: &RenderMesh) {
    let stride = (14 * std::mem::size_of::<f32>()) as i32;
    let pos_offset = (9 * std::mem::size_of::<f32>()) as *const c_void;
    unsafe {
        for part in &mesh.parts {
            if part.vertices == 0 {
                continue;
            }
            if part.vbo != 0 {
                gl::BindBuffer(gl::ARRAY_BUFFER, part.vbo);
                gl::EnableClientState(gl::VERTEX_ARRAY);
                gl::VertexPointer(3, gl::FLOAT, stride, pos_offset);
                gl::DrawArrays(gl::TRIANGLES, 0, part.vertices as i32);
                gl::DisableClientState(gl::VERTEX_ARRAY);
                gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            } else if !part.cpu_vertices.is_empty() {
                draw_dynamic_batch(gl::TRIANGLES, |batch| {
                    for vertex in &part.cpu_vertices {
                        batch.push_vertex(to_mq(vertex.pos), [1.0, 1.0, 1.0, 1.0]);
                    }
                });
            }
        }
    }
}

/// Renders screen-space selection/hover outlines matching Clawframe's 2-pass
/// mask + composite pipeline (solid anti-aliased border where visible, dotted
/// border where occluded by scene geometry).
///
/// Returns `true` if the screen-space outline system rendered (or had nothing
/// visible to draw), or `false` if OpenGL shader/FBO setup is unavailable and
/// the caller should fall back to wireframe outlines.
pub(crate) fn draw_screen_space_selection_outlines(entries: &[OutlineEntry<'_>]) -> bool {
    if entries.is_empty() {
        return true;
    }
    SELECTION_OUTLINE.with(|cell| {
        let mut state = cell.borrow_mut();
        if matches!(state.pipeline, OutlinePipelineSlot::Uninitialized) {
            state.pipeline = match unsafe { init_programs() } {
                Some(programs) => OutlinePipelineSlot::Ready(programs),
                None => OutlinePipelineSlot::Unavailable,
            };
        }
        let OutlinePipelineSlot::Ready(programs) = &state.pipeline else {
            return false;
        };
        let mask_program = programs.mask_program;
        let u_outline_color = programs.u_outline_color;
        let composite_program = programs.composite_program;
        let u_selection_mask = programs.u_selection_mask;
        let u_selection_depth = programs.u_selection_depth;
        let u_viewport_origin = programs.u_viewport_origin;
        let u_occluded = programs.u_occluded;
        let fullscreen_vbo = programs.fullscreen_vbo;

        unsafe {
            let mut viewport = [0i32; 4];
            let mut previous_fbo = 0i32;
            let mut previous_program = 0i32;
            let mut previous_active_tex = gl::TEXTURE0 as i32;
            let mut proj_cols = [0.0_f32; 16];
            let mut view_cols = [0.0_f32; 16];
            gl::GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut previous_fbo);
            gl::GetIntegerv(gl::CURRENT_PROGRAM, &mut previous_program);
            gl::GetIntegerv(gl::ACTIVE_TEXTURE, &mut previous_active_tex);
            gl::GetFloatv(gl::PROJECTION_MATRIX, proj_cols.as_mut_ptr());
            gl::GetFloatv(gl::MODELVIEW_MATRIX, view_cols.as_mut_ptr());

            let [vx, vy, vw, vh] = viewport;
            if vw <= 0 || vh <= 0 {
                return true;
            }
            if !ensure_target(&mut state.target, vw, vh, previous_fbo as u32) {
                return false;
            }
            let vp = Mat4::from_cols_array(&proj_cols) * Mat4::from_cols_array(&view_cols);
            let Some(scissor) = compute_outline_scissor_rect(entries, vp, viewport) else {
                return true;
            };

            unbind_world_shader();
            unbind_world_vao();

            gl::PushAttrib(
                gl::ENABLE_BIT
                    | gl::COLOR_BUFFER_BIT
                    | gl::DEPTH_BUFFER_BIT
                    | gl::POLYGON_BIT
                    | gl::VIEWPORT_BIT
                    | gl::SCISSOR_BIT,
            );

            // --- Pass 1: Render selected/hovered silhouettes into offscreen mask + depth ---
            gl::BindFramebuffer(gl::FRAMEBUFFER, state.target.fbo);
            gl::Viewport(0, 0, vw, vh);
            gl::Disable(gl::SCISSOR_TEST);
            gl::Disable(gl::MULTISAMPLE);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::ALPHA_TEST);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::FOG);
            gl::Disable(gl::LIGHTING);
            gl::Disable(gl::TEXTURE_2D);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthFunc(gl::LEQUAL);
            gl::DepthMask(gl::TRUE);
            gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::TRUE);
            gl::ClearColor(0.0, 0.0, 0.0, 0.0);
            gl::ClearDepth(1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);

            gl::UseProgram(mask_program);
            gl::MatrixMode(gl::MODELVIEW);
            for entry in entries {
                if entry.color[3] <= 0.001 {
                    continue;
                }
                gl::Uniform4f(
                    u_outline_color,
                    entry.color[0],
                    entry.color[1],
                    entry.color[2],
                    entry.color[3],
                );
                gl::PushMatrix();
                gl::MultMatrixf(entry.model.to_cols_array().as_ptr());
                draw_mesh_silhouette(entry.mesh);
                gl::PopMatrix();
            }

            // --- Pass 2: Composite visible (solid) & occluded (dotted) outlines onto scene ---
            gl::BindFramebuffer(gl::FRAMEBUFFER, previous_fbo as u32);
            gl::Viewport(vx, vy, vw, vh);
            gl::Enable(gl::SCISSOR_TEST);
            gl::Scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::ALPHA_TEST);
            gl::Enable(gl::BLEND);
            gl::BlendFuncSeparate(
                gl::SRC_ALPHA,
                gl::ONE_MINUS_SRC_ALPHA,
                gl::ONE,
                gl::ONE_MINUS_SRC_ALPHA,
            );
            gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::FALSE);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthMask(gl::FALSE);

            gl::UseProgram(composite_program);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, state.target.mask_tex);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, state.target.depth_tex);
            gl::Uniform1i(u_selection_mask, 0);
            gl::Uniform1i(u_selection_depth, 1);
            gl::Uniform2i(u_viewport_origin, vx, vy);

            gl::BindBuffer(gl::ARRAY_BUFFER, fullscreen_vbo);
            gl::EnableClientState(gl::VERTEX_ARRAY);
            gl::VertexPointer(2, gl::FLOAT, 0, std::ptr::null());

            // Visible outline edges (in front of or flush with scene geometry)
            gl::DepthFunc(gl::LEQUAL);
            gl::Uniform1i(u_occluded, 0);
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            // Occluded outline edges (behind scene geometry, rendered dotted)
            gl::DepthFunc(gl::GREATER);
            gl::Uniform1i(u_occluded, 1);
            gl::DrawArrays(gl::TRIANGLES, 0, 3);

            gl::DisableClientState(gl::VERTEX_ARRAY);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(previous_active_tex as u32);
            gl::UseProgram(previous_program as u32);
            gl::PopAttrib();
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_mesh(min: Vec3, max: Vec3) -> RenderMesh {
        RenderMesh {
            parts: Vec::new(),
            bounds: Bounds { min, max },
            material_animations: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            component_pivots: Vec::new(),
        }
    }

    #[test]
    fn scissor_rect_clamps_and_pads_centered_object() {
        let proj = Mat4::perspective_rh_gl(60.0_f32.to_radians(), 16.0 / 9.0, 0.5, 500.0);
        let view = Mat4::look_at_rh(Vec3::new(0.0, -20.0, 0.0), Vec3::ZERO, Vec3::Z);
        let mesh = dummy_mesh(Vec3::splat(-1.0), Vec3::splat(1.0));
        let entry = OutlineEntry {
            mesh: &mesh,
            model: Mat4::IDENTITY,
            color: [1.0, 0.82, 0.18, 1.0],
        };
        let viewport = [100, 50, 1280, 720];
        let rect = compute_outline_scissor_rect(&[entry], proj * view, viewport)
            .expect("centered box should produce a scissor rect");
        assert!(rect[0] > viewport[0]);
        assert!(rect[1] > viewport[1]);
        assert!(rect[2] < viewport[2]);
        assert!(rect[3] < viewport[3]);
        assert!(rect[0] + rect[2] <= viewport[0] + viewport[2]);
        assert!(rect[1] + rect[3] <= viewport[1] + viewport[3]);
    }

    #[test]
    fn scissor_rect_falls_back_to_full_viewport_across_near_plane() {
        let proj = Mat4::perspective_rh_gl(60.0_f32.to_radians(), 16.0 / 9.0, 1.0, 500.0);
        let view = Mat4::look_at_rh(Vec3::new(0.0, -1.5, 0.0), Vec3::ZERO, Vec3::Z);
        let mesh = dummy_mesh(Vec3::splat(-2.0), Vec3::splat(2.0));
        let entry = OutlineEntry {
            mesh: &mesh,
            model: Mat4::IDENTITY,
            color: [1.0, 0.82, 0.18, 1.0],
        };
        let viewport = [20, 30, 800, 600];
        let rect = compute_outline_scissor_rect(&[entry], proj * view, viewport);
        assert_eq!(rect, Some(viewport));
    }
}
