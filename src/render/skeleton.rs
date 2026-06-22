//! Joint hierarchy and per-joint matrix assembly.
//!
//! The body is the root; head, arms and legs hang off it. Each joint rotates
//! around its pivot (see `model::JOINT_PIVOTS`). The resulting six matrices are
//! uploaded as a uniform array consumed by the vertex shader.

use glam::{Mat4, Vec3};

use super::model::{Joint, JOINT_COUNT, JOINT_PIVOTS};

/// A skeletal pose: a local Euler rotation (radians, XYZ) per joint plus a
/// root transform applied to the whole model (used by crawl/sneak).
#[derive(Clone)]
pub struct Pose {
    pub rot: [Vec3; JOINT_COUNT],
    pub root: Mat4,
}

impl Default for Pose {
    fn default() -> Self {
        Pose { rot: [Vec3::ZERO; JOINT_COUNT], root: Mat4::IDENTITY }
    }
}

fn pivot(j: usize) -> Vec3 {
    Vec3::from_array(JOINT_PIVOTS[j])
}

fn local(j: usize, rot: Vec3) -> Mat4 {
    let p = pivot(j);
    Mat4::from_translation(p)
        * Mat4::from_euler(glam::EulerRot::XYZ, rot.x, rot.y, rot.z)
        * Mat4::from_translation(-p)
}

impl Pose {
    /// Assemble the six world-space joint matrices as column-major arrays for GL.
    pub fn matrices(&self) -> [[f32; 16]; JOINT_COUNT] {
        let body = self.root * local(Joint::Body as usize, self.rot[Joint::Body as usize]);

        let mut m = [[0.0f32; 16]; JOINT_COUNT];
        let assign = |out: &mut [f32; 16], mat: Mat4| {
            out.copy_from_slice(&mat.to_cols_array());
        };

        assign(&mut m[Joint::Body as usize], body);
        for &j in &[Joint::Head, Joint::RightArm, Joint::LeftArm, Joint::RightLeg, Joint::LeftLeg] {
            let idx = j as usize;
            assign(&mut m[idx], body * local(idx, self.rot[idx]));
        }
        m
    }
}
