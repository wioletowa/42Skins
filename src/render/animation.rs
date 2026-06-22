//! The five built-in animations. Locomotion is generated procedurally from the
//! cycle phase (a clean, declarative formulation of the underlying keyframes),
//! while T-pose is a single static frame.

use glam::{Mat4, Vec3};

use super::model::{Joint, MODEL_CENTER_Y};
use super::skeleton::Pose;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    TPose,
    Run,
    Walk,
    Sneak,
    Crawl,
}

impl Animation {
    pub fn from_id(id: &str) -> Animation {
        match id {
            "run" => Animation::Run,
            "walk" => Animation::Walk,
            "sneak" => Animation::Sneak,
            "crawl" => Animation::Crawl,
            _ => Animation::TPose,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Animation::TPose => "t-pose",
            Animation::Run => "run",
            Animation::Walk => "walk",
            Animation::Sneak => "sneak",
            Animation::Crawl => "crawl",
        }
    }

    /// Whether this animation needs continuous redraws.
    pub fn is_dynamic(self) -> bool {
        !matches!(self, Animation::TPose)
    }
}

/// Ordered list shown in the dropdown: (id, human label).
pub const ANIMATION_LIST: &[(&str, &str)] = &[
    ("t-pose", "T-pose"),
    ("run", "Бег"),
    ("walk", "Ходьба"),
    ("sneak", "Приседание"),
    ("crawl", "Ползание"),
];

const RA: usize = Joint::RightArm as usize;
const LA: usize = Joint::LeftArm as usize;
const RL: usize = Joint::RightLeg as usize;
const LL: usize = Joint::LeftLeg as usize;
const HEAD: usize = Joint::Head as usize;
const BODY: usize = Joint::Body as usize;

/// Evaluate a pose for the given animation at time `t` (seconds).
pub fn evaluate(anim: Animation, t: f32) -> Pose {
    let mut p = Pose::default();
    match anim {
        Animation::TPose => {}
        Animation::Walk => locomotion(&mut p, t, 6.0, 0.5, 0.6, 0.0),
        Animation::Run => {
            locomotion(&mut p, t, 9.0, 0.95, 1.1, 0.25);
            p.rot[HEAD].x = -0.15;
        }
        Animation::Sneak => sneak(&mut p, t),
        Animation::Crawl => crawl(&mut p, t),
    }
    p
}

/// Standard arm/leg swing. `arm_amp`/`leg_amp` in radians, `lean` tips the body.
fn locomotion(p: &mut Pose, t: f32, speed: f32, arm_amp: f32, leg_amp: f32, lean: f32) {
    let s = (t * speed).sin();
    let c = (t * speed * 2.0).cos();
    // Diagonal coupling: right arm with left leg.
    p.rot[RA].x = s * arm_amp;
    p.rot[LA].x = -s * arm_amp;
    p.rot[RL].x = -s * leg_amp;
    p.rot[LL].x = s * leg_amp;
    // Slight outward arm sway so they don't clip the body.
    p.rot[RA].z = -0.05 - 0.05 * c.abs();
    p.rot[LA].z = 0.05 + 0.05 * c.abs();
    p.rot[BODY].x = lean;
}

fn sneak(p: &mut Pose, t: f32) {
    // Crouched: body leaned forward, lowered; legs bent; gentle arm sway.
    let s = (t * 3.0).sin();
    p.root = Mat4::from_translation(Vec3::new(0.0, -2.0, 0.0));
    p.rot[BODY].x = 0.45;
    p.rot[HEAD].x = -0.25;
    p.rot[RL].x = -0.35;
    p.rot[LL].x = -0.35;
    p.rot[RA].x = 0.2 + s * 0.1;
    p.rot[LA].x = 0.2 - s * 0.1;
    p.rot[RA].z = -0.1;
    p.rot[LA].z = 0.1;
}

fn crawl(p: &mut Pose, t: f32) {
    // Lie face-down (rotate the whole model 90° about its center), then run a
    // pulling cycle with the limbs.
    let center = Vec3::new(0.0, MODEL_CENTER_Y, 0.0);
    p.root = Mat4::from_translation(center)
        * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)
        * Mat4::from_translation(-center);

    let s = (t * 5.0).sin();
    p.rot[RA].x = -1.2 + s * 0.6;
    p.rot[LA].x = -1.2 - s * 0.6;
    p.rot[RL].x = 0.3 - s * 0.4;
    p.rot[LL].x = 0.3 + s * 0.4;
    p.rot[HEAD].x = -0.4;
}
