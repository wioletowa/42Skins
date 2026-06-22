//! Geometry of the standard Minecraft player model: a set of boxes with the
//! official skin UV layout, generated for either the classic (4px arms) or
//! slim/Alex (3px arms) variant, in both base and overlay (second) layers.
//!
//! Each vertex is interleaved as: position(3), normal(3), uv(2), joint(1) =
//! 9 floats. The joint index selects a per-joint matrix in the vertex shader,
//! so animation is applied on the GPU.

use crate::config::ModelType;

/// Number of animated joints; must match the uniform array size in the shader.
pub const JOINT_COUNT: usize = 6;
pub const FLOATS_PER_VERTEX: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    Head = 0,
    Body = 1,
    RightArm = 2,
    LeftArm = 3,
    RightLeg = 4,
    LeftLeg = 5,
}

/// Pivot point (in model/pixel space) of each joint — the point it rotates
/// around. Mirrors Minecraft's shoulder / hip / neck pivots.
pub const JOINT_PIVOTS: [[f32; 3]; JOINT_COUNT] = [
    [0.0, 24.0, 0.0], // Head — neck
    [0.0, 24.0, 0.0], // Body
    [-5.0, 22.0, 0.0], // Right arm — shoulder
    [5.0, 22.0, 0.0],  // Left arm — shoulder
    [-2.0, 12.0, 0.0], // Right leg — hip
    [2.0, 12.0, 0.0],  // Left leg — hip
];

/// Approximate vertical center of the model in pixel space, used to center it
/// in front of the camera.
pub const MODEL_CENTER_Y: f32 = 16.0;

struct BoxSpec {
    /// Minimum corner (x,y,z) in pixel space.
    min: [f32; 3],
    /// Size (w,h,d) in pixels.
    size: [f32; 3],
    /// Texture origin (u,v) in pixels for this box.
    uv: [f32; 2],
    joint: Joint,
    mirror: bool,
    /// Overlay inflation in pixels per side (0 for base boxes).
    inflate: f32,
}

pub struct ModelGeometry {
    pub base: Vec<f32>,
    pub overlay: Vec<f32>,
}

/// Build the full model geometry for the given variant.
pub fn build(model: ModelType, tex_w: f32, tex_h: f32) -> ModelGeometry {
    let slim = matches!(model, ModelType::Slim);
    let arm_w = if slim { 3.0 } else { 4.0 };
    // Right arm sits just left of the body's -x edge (-4). Slim arms keep the
    // outer edge aligned with the classic arm so the shoulder lines up.
    let r_arm_x = -4.0 - arm_w;
    let l_arm_x = 4.0;

    let legacy = tex_h < 48.0; // 64x32 has no second layer / no left-limb tiles

    let mut base: Vec<BoxSpec> = vec![
        BoxSpec { min: [-4.0, 24.0, -4.0], size: [8.0, 8.0, 8.0], uv: [0.0, 0.0], joint: Joint::Head, mirror: false, inflate: 0.0 },
        BoxSpec { min: [-4.0, 12.0, -2.0], size: [8.0, 12.0, 4.0], uv: [16.0, 16.0], joint: Joint::Body, mirror: false, inflate: 0.0 },
        BoxSpec { min: [r_arm_x, 12.0, -2.0], size: [arm_w, 12.0, 4.0], uv: [40.0, 16.0], joint: Joint::RightArm, mirror: false, inflate: 0.0 },
        BoxSpec { min: [-4.0, 0.0, -2.0], size: [4.0, 12.0, 4.0], uv: [0.0, 16.0], joint: Joint::RightLeg, mirror: false, inflate: 0.0 },
    ];

    if legacy {
        // Legacy: left limbs reuse the right-limb tiles, mirrored.
        base.push(BoxSpec { min: [l_arm_x, 12.0, -2.0], size: [arm_w, 12.0, 4.0], uv: [40.0, 16.0], joint: Joint::LeftArm, mirror: true, inflate: 0.0 });
        base.push(BoxSpec { min: [0.0, 0.0, -2.0], size: [4.0, 12.0, 4.0], uv: [0.0, 16.0], joint: Joint::LeftLeg, mirror: true, inflate: 0.0 });
    } else {
        base.push(BoxSpec { min: [l_arm_x, 12.0, -2.0], size: [arm_w, 12.0, 4.0], uv: [32.0, 48.0], joint: Joint::LeftArm, mirror: false, inflate: 0.0 });
        base.push(BoxSpec { min: [0.0, 0.0, -2.0], size: [4.0, 12.0, 4.0], uv: [16.0, 48.0], joint: Joint::LeftLeg, mirror: false, inflate: 0.0 });
    }

    let mut overlay: Vec<BoxSpec> = Vec::new();
    // Hat layer exists in both formats.
    overlay.push(BoxSpec { min: [-4.0, 24.0, -4.0], size: [8.0, 8.0, 8.0], uv: [32.0, 0.0], joint: Joint::Head, mirror: false, inflate: 0.5 });
    if !legacy {
        overlay.push(BoxSpec { min: [-4.0, 12.0, -2.0], size: [8.0, 12.0, 4.0], uv: [16.0, 32.0], joint: Joint::Body, mirror: false, inflate: 0.25 });
        overlay.push(BoxSpec { min: [r_arm_x, 12.0, -2.0], size: [arm_w, 12.0, 4.0], uv: [40.0, 32.0], joint: Joint::RightArm, mirror: false, inflate: 0.25 });
        overlay.push(BoxSpec { min: [l_arm_x, 12.0, -2.0], size: [arm_w, 12.0, 4.0], uv: [48.0, 48.0], joint: Joint::LeftArm, mirror: false, inflate: 0.25 });
        overlay.push(BoxSpec { min: [-4.0, 0.0, -2.0], size: [4.0, 12.0, 4.0], uv: [0.0, 32.0], joint: Joint::RightLeg, mirror: false, inflate: 0.25 });
        overlay.push(BoxSpec { min: [0.0, 0.0, -2.0], size: [4.0, 12.0, 4.0], uv: [0.0, 48.0], joint: Joint::LeftLeg, mirror: false, inflate: 0.25 });
    }

    let mut base_v = Vec::new();
    for b in &base {
        append_box(&mut base_v, b, tex_w, tex_h);
    }
    let mut overlay_v = Vec::new();
    for b in &overlay {
        append_box(&mut overlay_v, b, tex_w, tex_h);
    }

    ModelGeometry { base: base_v, overlay: overlay_v }
}

fn append_box(out: &mut Vec<f32>, b: &BoxSpec, tw: f32, th: f32) {
    let i = b.inflate;
    let x0 = b.min[0] - i;
    let y0 = b.min[1] - i;
    let z0 = b.min[2] - i;
    let x1 = b.min[0] + b.size[0] + i;
    let y1 = b.min[1] + b.size[1] + i;
    let z1 = b.min[2] + b.size[2] + i;

    let (w, h, d) = (b.size[0], b.size[1], b.size[2]);
    let (u, v) = (b.uv[0], b.uv[1]);
    let j = b.joint as i32 as f32;

    // Each face: normal, then four (pos, uv-px) corners in image order TL,TR,BR,BL.
    // uv-px are in pixels-from-top-left of the texture.
    type C = ([f32; 3], [f32; 2]);
    let faces: [([f32; 3], [C; 4]); 6] = [
        // FRONT (+z)
        ([0.0, 0.0, 1.0], [
            ([x0, y1, z1], [u + d, v + d]),
            ([x1, y1, z1], [u + d + w, v + d]),
            ([x1, y0, z1], [u + d + w, v + d + h]),
            ([x0, y0, z1], [u + d, v + d + h]),
        ]),
        // BACK (-z)
        ([0.0, 0.0, -1.0], [
            ([x1, y1, z0], [u + 2.0 * d + w, v + d]),
            ([x0, y1, z0], [u + 2.0 * d + 2.0 * w, v + d]),
            ([x0, y0, z0], [u + 2.0 * d + 2.0 * w, v + d + h]),
            ([x1, y0, z0], [u + 2.0 * d + w, v + d + h]),
        ]),
        // RIGHT (-x)
        ([-1.0, 0.0, 0.0], [
            ([x0, y1, z0], [u, v + d]),
            ([x0, y1, z1], [u + d, v + d]),
            ([x0, y0, z1], [u + d, v + d + h]),
            ([x0, y0, z0], [u, v + d + h]),
        ]),
        // LEFT (+x)
        ([1.0, 0.0, 0.0], [
            ([x1, y1, z1], [u + d + w, v + d]),
            ([x1, y1, z0], [u + 2.0 * d + w, v + d]),
            ([x1, y0, z0], [u + 2.0 * d + w, v + d + h]),
            ([x1, y0, z1], [u + d + w, v + d + h]),
        ]),
        // TOP (+y)
        ([0.0, 1.0, 0.0], [
            ([x0, y1, z0], [u + d, v]),
            ([x1, y1, z0], [u + d + w, v]),
            ([x1, y1, z1], [u + d + w, v + d]),
            ([x0, y1, z1], [u + d, v + d]),
        ]),
        // BOTTOM (-y) — UV rotated 180° vs. the top face (matches Minecraft).
        ([0.0, -1.0, 0.0], [
            ([x0, y0, z1], [u + 2.0 * w + d, v + d]),
            ([x1, y0, z1], [u + d + w, v + d]),
            ([x1, y0, z0], [u + d + w, v]),
            ([x0, y0, z0], [u + 2.0 * w + d, v]),
        ]),
    ];

    for (normal, corners) in &faces {
        // Determine the u-extent of this face for mirroring.
        let (mut umin, mut umax) = (f32::MAX, f32::MIN);
        for c in corners {
            umin = umin.min(c.1[0]);
            umax = umax.max(c.1[0]);
        }

        let push = |out: &mut Vec<f32>, c: &C| {
            let mut px = c.1[0];
            if b.mirror {
                px = umin + umax - px;
            }
            out.extend_from_slice(&[
                c.0[0], c.0[1], c.0[2],
                normal[0], normal[1], normal[2],
                px / tw, c.1[1] / th,
                j,
            ]);
        };

        // Two triangles: TL,TR,BR and TL,BR,BL.
        push(out, &corners[0]);
        push(out, &corners[1]);
        push(out, &corners[2]);
        push(out, &corners[0]);
        push(out, &corners[2]);
        push(out, &corners[3]);
    }
}
