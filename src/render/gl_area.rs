//! Low-level OpenGL renderer built on `glow`, shared by the live preview, the
//! offscreen thumbnail pass and the PNG export pass.

use std::rc::Rc;

use anyhow::{anyhow, Result};
use glow::HasContext;
use glam::{Mat4, Vec3};
use image::RgbaImage;

use crate::config::ModelType;
use super::model::{self, FLOATS_PER_VERTEX, JOINT_COUNT};
use super::skin::SkinImage;

/// Orbital camera / framing parameters for a single draw.
#[derive(Clone, Copy)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { yaw: 0.5, pitch: -0.15, distance: 60.0 }
    }
}

impl Camera {
    pub fn view(&self) -> Mat4 {
        Mat4::from_translation(Vec3::new(0.0, 0.0, -self.distance))
            * Mat4::from_rotation_x(self.pitch)
            * Mat4::from_rotation_y(self.yaw)
            * Mat4::from_translation(Vec3::new(0.0, -model::MODEL_CENTER_Y, 0.0))
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(35f32.to_radians(), aspect.max(0.01), 1.0, 1000.0)
    }
}

const VERT_SRC: &str = r#"#version 330 core
layout(location=0) in vec3 a_pos;
layout(location=1) in vec3 a_normal;
layout(location=2) in vec2 a_uv;
layout(location=3) in float a_joint;
uniform mat4 u_proj;
uniform mat4 u_view;
uniform mat4 u_joints[6];
out vec2 v_uv;
out vec3 v_normal;
void main() {
    mat4 jm = u_joints[int(a_joint + 0.5)];
    vec4 world = jm * vec4(a_pos, 1.0);
    gl_Position = u_proj * u_view * world;
    v_uv = a_uv;
    v_normal = mat3(jm) * a_normal;
}
"#;

const FRAG_SRC: &str = r#"#version 330 core
in vec2 v_uv;
in vec3 v_normal;
uniform sampler2D u_tex;
uniform bool u_is_overlay;
out vec4 frag;
void main() {
    vec4 c = texture(u_tex, v_uv);
    if (u_is_overlay) {
        if (c.a < 0.05) discard;
    } else {
        if (c.a < 0.5) discard;
        c.a = 1.0;
    }
    vec3 n = normalize(v_normal);
    vec3 ldir = normalize(vec3(0.4, 0.8, 0.6));
    float diff = max(dot(n, ldir), 0.0);
    float light = 0.45 + 0.55 * diff;
    frag = vec4(c.rgb * light, c.a);
}
"#;

pub struct Renderer {
    gl: Rc<glow::Context>,
    program: glow::Program,
    base_vao: glow::VertexArray,
    base_vbo: glow::Buffer,
    base_count: i32,
    overlay_vao: glow::VertexArray,
    overlay_vbo: glow::Buffer,
    overlay_count: i32,
    texture: Option<glow::Texture>,
    u_proj: Option<glow::UniformLocation>,
    u_view: Option<glow::UniformLocation>,
    u_joints: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_overlay: Option<glow::UniformLocation>,
}

impl Renderer {
    pub fn new(gl: Rc<glow::Context>) -> Result<Renderer> {
        unsafe {
            let program = link_program(&gl)?;
            let u_proj = gl.get_uniform_location(program, "u_proj");
            let u_view = gl.get_uniform_location(program, "u_view");
            let u_joints = gl.get_uniform_location(program, "u_joints");
            let u_tex = gl.get_uniform_location(program, "u_tex");
            let u_overlay = gl.get_uniform_location(program, "u_is_overlay");

            let base_vao = gl.create_vertex_array().map_err(|e| anyhow!(e))?;
            let base_vbo = gl.create_buffer().map_err(|e| anyhow!(e))?;
            let overlay_vao = gl.create_vertex_array().map_err(|e| anyhow!(e))?;
            let overlay_vbo = gl.create_buffer().map_err(|e| anyhow!(e))?;

            Ok(Renderer {
                gl,
                program,
                base_vao,
                base_vbo,
                base_count: 0,
                overlay_vao,
                overlay_vbo,
                overlay_count: 0,
                texture: None,
                u_proj,
                u_view,
                u_joints,
                u_tex,
                u_overlay,
            })
        }
    }

    /// Upload a skin texture and (re)build geometry for the resolved variant.
    pub fn set_skin(&mut self, skin: &SkinImage, requested: ModelType) {
        let resolved = skin.resolve_model(requested);
        let geo = model::build(resolved, skin.width as f32, skin.height as f32);
        self.base_count = (geo.base.len() / FLOATS_PER_VERTEX) as i32;
        self.overlay_count = (geo.overlay.len() / FLOATS_PER_VERTEX) as i32;

        unsafe {
            self.upload_vao(self.base_vao, self.base_vbo, &geo.base);
            self.upload_vao(self.overlay_vao, self.overlay_vbo, &geo.overlay);

            let gl = &self.gl;
            if let Some(t) = self.texture.take() {
                gl.delete_texture(t);
            }
            let tex = gl.create_texture().ok();
            if let Some(tex) = tex {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA as i32,
                    skin.width as i32,
                    skin.height as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    Some(skin.bytes()),
                );
            }
            self.texture = tex;
        }
    }

    unsafe fn upload_vao(&self, vao: glow::VertexArray, vbo: glow::Buffer, data: &[f32]) {
        let gl = &self.gl;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck(data), glow::STATIC_DRAW);
        let stride = (FLOATS_PER_VERTEX * 4) as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 1, glow::FLOAT, false, stride, 32);
        gl.bind_vertex_array(None);
    }

    /// Draw into the currently bound framebuffer of size `w`×`h`.
    /// `bg` of `None` clears to transparent.
    pub fn draw(
        &self,
        w: i32,
        h: i32,
        cam: &Camera,
        joints: &[[f32; 16]; JOINT_COUNT],
        bg: Option<(f32, f32, f32, f32)>,
        show_overlay: bool,
    ) {
        if self.texture.is_none() || self.base_count == 0 {
            // Still clear so stale frames don't linger.
            unsafe {
                let gl = &self.gl;
                let (r, g, b, a) = bg.unwrap_or((0.0, 0.0, 0.0, 0.0));
                gl.viewport(0, 0, w.max(1), h.max(1));
                gl.clear_color(r, g, b, a);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            }
            return;
        }

        let aspect = w as f32 / h.max(1) as f32;
        let proj = cam.projection(aspect).to_cols_array();
        let view = cam.view().to_cols_array();
        // Flatten joint matrices into a stack buffer (no per-frame heap alloc).
        let mut joints_flat = [0.0f32; JOINT_COUNT * 16];
        for (i, m) in joints.iter().enumerate() {
            joints_flat[i * 16..i * 16 + 16].copy_from_slice(m);
        }

        unsafe {
            let gl = &self.gl;
            gl.viewport(0, 0, w.max(1), h.max(1));
            let (r, g, b, a) = bg.unwrap_or((0.0, 0.0, 0.0, 0.0));
            gl.clear_color(r, g, b, a);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.disable(glow::CULL_FACE);

            gl.use_program(Some(self.program));
            gl.uniform_matrix_4_f32_slice(self.u_proj.as_ref(), false, &proj);
            gl.uniform_matrix_4_f32_slice(self.u_view.as_ref(), false, &view);
            gl.uniform_matrix_4_f32_slice(self.u_joints.as_ref(), false, &joints_flat);

            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.texture);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);

            // Base layer (opaque, depth write on).
            gl.depth_mask(true);
            gl.uniform_1_i32(self.u_overlay.as_ref(), 0);
            gl.bind_vertex_array(Some(self.base_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, self.base_count);

            // Overlay layer (transparent, no depth write).
            if show_overlay && self.overlay_count > 0 {
                gl.depth_mask(false);
                gl.uniform_1_i32(self.u_overlay.as_ref(), 1);
                gl.bind_vertex_array(Some(self.overlay_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, self.overlay_count);
                gl.depth_mask(true);
            }

            gl.bind_vertex_array(None);
        }
    }

    /// Render off-screen at `w`×`h` into a fresh FBO and read it back as a
    /// top-down RGBA image. `bg = None` produces a transparent background.
    pub fn render_to_image(
        &self,
        w: i32,
        h: i32,
        cam: &Camera,
        joints: &[[f32; 16]; JOINT_COUNT],
        bg: Option<(f32, f32, f32, f32)>,
        show_overlay: bool,
    ) -> Result<RgbaImage> {
        unsafe {
            let gl = &self.gl;
            let fbo = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            let color = gl.create_texture().map_err(|e| anyhow!(e))?;
            let depth = gl.create_renderbuffer().map_err(|e| anyhow!(e))?;

            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.bind_texture(glow::TEXTURE_2D, Some(color));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(color), 0);

            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));

            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if status != glow::FRAMEBUFFER_COMPLETE {
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                gl.delete_framebuffer(fbo);
                gl.delete_texture(color);
                gl.delete_renderbuffer(depth);
                return Err(anyhow!("incomplete FBO: {status:#x}"));
            }

            self.draw(w, h, cam, joints, bg, show_overlay);

            let mut buf = vec![0u8; (w * h * 4) as usize];
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut buf));

            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fbo);
            gl.delete_texture(color);
            gl.delete_renderbuffer(depth);

            // glReadPixels returns bottom-to-top rows; flip to top-down.
            let mut img = RgbaImage::from_raw(w as u32, h as u32, buf)
                .ok_or_else(|| anyhow!("failed to wrap pixel buffer"))?;
            image::imageops::flip_vertical_in_place(&mut img);
            Ok(img)
        }
    }
}

unsafe fn link_program(gl: &glow::Context) -> Result<glow::Program> {
    let program = gl.create_program().map_err(|e| anyhow!(e))?;
    let shaders = [
        (glow::VERTEX_SHADER, VERT_SRC),
        (glow::FRAGMENT_SHADER, FRAG_SRC),
    ];
    let mut handles = Vec::new();
    for (kind, src) in shaders {
        let s = gl.create_shader(kind).map_err(|e| anyhow!(e))?;
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            let log = gl.get_shader_info_log(s);
            return Err(anyhow!("shader compile error: {log}"));
        }
        gl.attach_shader(program, s);
        handles.push(s);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        return Err(anyhow!("program link error: {}", gl.get_program_info_log(program)));
    }
    for s in handles {
        gl.detach_shader(program, s);
        gl.delete_shader(s);
    }
    Ok(program)
}

/// Reinterpret a `&[f32]` as bytes for buffer upload.
fn bytemuck(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}
