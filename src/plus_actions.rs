//! Desktop Migu Plus: self-contained parameters, animation curves, arm IK,
//! headpiece/collar deformation, yaw goals, and SFX/doodle triggers for the
//! 12 middle-click custom actions across all skins (Default, Santa, Sheep).
//!
//! Mirror of `migu-custom-pack/files/src/plus_actions.rs` — keep byte-for-byte
//! identical so future upstream migrations copy this file directly without
//! manual transcription of numeric parameters.

use crate::{
    acting::x,
    brain::{Action, Action::*, Brain, beat, ease},
    doodles::Mark as M,
    foley::Sound as S,
    rig::{Outfit, Part, Pose, Rig, TIE, Weight},
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::{f32::consts::TAU, ops::Range};

const HAT: usize = 9;
const CLASPS: [usize; 2] = [9, 10];

/// Middle-click action pool (12 custom actions, zero interference with upstream).
pub const TRICKS: &[Action] = &[
    Dance, Cheer, Shy, Salute, Peek, Stretch, Beckon, Twirl, Propeller, Blow, Wink, Hula,
];

pub fn is_trick(act: Action) -> bool {
    matches!(
        act,
        Dance
            | Cheer
            | Shy
            | Salute
            | Peek
            | Stretch
            | Beckon
            | Twirl
            | Propeller
            | Blow
            | Wink
            | Hula
    )
}

pub fn is_standing_trick(act: Action) -> bool {
    matches!(act, Dance | Cheer | Salute | Twirl | Shy | Peek | Hula)
}

pub fn duration(act: Action) -> Option<f32> {
    Some(match act {
        Dance => 3.2,
        Cheer => 2.5,
        Shy => 2.6,
        Salute => 2.4,
        Peek => 2.4,
        Stretch => 2.8,
        Beckon => 2.2,
        Twirl => 2.6,
        Propeller => 2.6,
        Blow => 2.8,
        Wink => 2.2,
        Hula => 4.2,
        _ => return None,
    })
}

/// Quadratic-weighted anti-repeat random draw from `TRICKS`.
pub fn pick_trick(ages: &mut [u8; TRICKS.len()], roll: f32) -> Action {
    let total: u32 = ages.iter().map(|&a| u32::from(a) * u32::from(a)).sum();
    let mut pick = ((roll * total as f32) as u32).min(total.saturating_sub(1));
    let mut idx = 0;
    for (i, &a) in ages.iter().enumerate() {
        let w = u32::from(a) * u32::from(a);
        if pick < w {
            idx = i;
            break;
        }
        pick -= w;
    }
    for (i, a) in ages.iter_mut().enumerate() {
        *a = if i == idx { 0 } else { a.saturating_add(1) };
    }
    TRICKS[idx]
}

/// Target yaw angle for each Plus action (used in `Brain::face`).
pub fn yaw_goal(b: &Brain) -> Option<f32> {
    Some(match b.act {
        Dance => 0.32 * (TAU * 1.05 * (b.t - 1.30)).sin(),
        Cheer => b.look.x * 0.35,
        Shy => -b.side * 0.22 + b.look.x * 0.14,
        Salute | Beckon => b.look.x * 0.65,
        Peek => {
            -b.side * 0.28 * ease(b.t, 0.08, 0.35) * (1. - ease(b.t, 1.15, 1.55))
                + b.look.x * 0.45
        }
        Stretch => b.look.x * 0.18,
        Twirl => {
            b.side * TAU * ease(b.t, 0.24, 1.48)
                + 0.18
                    * (TAU * 2.5 * (b.t - 1.50).max(0.)).sin()
                    * beat(b.t, 1.48, 1.78, 2.28)
        }
        Propeller | Blow => b.look.x * 0.30,
        Wink => b.look.x * 0.55,
        Hula => {
            let env = ease(b.t, 0.16, 0.48) * (1. - ease(b.t, 3.72, 4.15));
            let dir = b.side * (1. - 2. * ease(b.t, 1.85, 2.35));
            let twist = (TAU * 1.15 * b.t + 1.1).sin();
            (0.24 * dir + 0.18 * twist) * env + b.look.x * 0.16
        }
        _ => return None,
    })
}

/// Base clip sampling override for Plus actions that blend `Jump` or force `Idle`.
pub fn base_pose(r: &Rig, b: &Brain) -> Option<Pose> {
    let t = b.t;
    Some(match b.act {
        Salute => r.looping("Idle", t),
        Dance => {
            let mut pose = r.looping("Idle", t);
            pose.blend(&r.sample("Jump", 0.45), beat(t, 1.95, 2.20, 2.45) * 0.65);
            pose
        }
        Twirl => {
            let mut pose = r.looping("Idle", t);
            let spin = ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56));
            pose.blend(&r.sample("Jump", 0.35), spin * 0.45);
            pose
        }
        Cheer => r.looping("Jump", t * 1.45),
        _ => return None,
    })
}

/// Mutable per-frame scalar outputs populated by `perform`.
pub struct FrameOut<'a> {
    pub tilt: &'a mut f32,
    pub nod: &'a mut f32,
    pub turn: &'a mut f32,
    pub roll: &'a mut f32,
    pub squash: &'a mut f32,
    pub mode: &'a mut f32,
    pub blush: &'a mut f32,
    pub lift: &'a mut f32,
    pub blink: &'a mut f32,
    pub headpiece_spin: &'a mut f32,
    pub headpiece_lift: &'a mut f32,
}

/// Evaluates pose, expression, and headpiece motion for the 12 Plus actions.
/// Returns `true` if `b.act` was handled.
pub fn perform(r: &Rig, b: &Brain, p: &mut Pose, out: FrameOut<'_>) -> bool {
    let t = b.t;
    let (gx, gy) = (b.look.x, b.look.y);
    let oscillate = |hz: f32| (TAU * hz * t).sin();
    match b.act {
        Dance => {
            let spin = beat(t, 0.05, 0.65, 1.30);
            let sway_w = ease(t, 1.15, 1.45) * (1. - ease(t, 2.85, 3.18));
            let groove = (TAU * 2.1 * (t - 1.15)).sin();
            let mini_hop = beat(t, 1.95, 2.20, 2.48);
            *out.lift = 0.06 * spin + 0.19 * mini_hop;
            *out.roll = 0.085 * groove * sway_w + 0.04 * b.side * spin;
            *out.tilt = -0.11 * groove * sway_w + 0.09 * b.side * spin;
            *out.nod = -0.06 * (groove.abs() * sway_w + spin);
            *out.squash = -0.045 * spin
                + 0.055 * (groove * groove) * sway_w
                + 0.08 * beat(t, 2.42, 2.52, 2.66);
            *out.mode = if t < 2.85 { 1. } else { 0. };
            *out.blush = 0.85;
        }
        Cheer => {
            let u = t % 0.84;
            *out.lift = 0.34 * beat(u, 0.16, 0.42, 0.68);
            *out.squash = 0.09 * beat(u, 0.02, 0.14, 0.24)
                - 0.065 * beat(u, 0.18, 0.38, 0.54)
                + 0.095 * beat(u, 0.64, 0.73, 0.83);
            *out.tilt = 0.11 * oscillate(1.2);
            *out.roll = 0.045 * oscillate(1.2);
            *out.nod = -0.09 * beat(u, 0.16, 0.42, 0.68);
            *out.mode = 1.;
            *out.blush = 0.92;
        }
        Shy => {
            let hide = ease(t, 0.12, 0.42) * (1. - ease(t, 2.05, 2.52));
            let wiggle = oscillate(2.2);
            *out.roll = 0.038 * wiggle * hide;
            *out.tilt = 0.12 * oscillate(1.45) * hide;
            *out.nod = 0.08 * hide - 0.05 * ease(t, 1.85, 2.35);
            *out.turn = -0.18 * b.side * hide + 0.18 * gx * (1. - hide);
            *out.squash = if b.seated { 0. } else { 0.024 * hide };
            *out.blush = 1.0;
            *out.mode = if t < 1.82 { 7. } else { 1. };
        }
        Salute => {
            let salute = ease(t, 0.08, 0.30) * (1. - ease(t, 1.05, 1.32));
            let wave = ease(t, 1.15, 1.40) * (1. - ease(t, 2.05, 2.35));
            *out.turn = 0.34 * gx;
            *out.nod = -0.18 * gy - 0.04 * salute + 0.05 * beat(t, 0.10, 0.28, 0.55);
            *out.tilt = -b.side * 0.09 * salute + b.side * 0.09 * wave;
            *out.roll = b.side * 0.032 * (salute + wave);
            *out.squash = -0.032 * salute - 0.018 * beat(t, 1.25, 1.55, 1.90);
            *out.blush = 0.65;
            *out.mode = if t > 0.22 && t < 2.15 { 1. } else { 0. };
        }
        Peek => {
            let hide = ease(t, 0.08, 0.36) * (1. - ease(t, 1.12, 1.48));
            let pop = beat(t, 1.25, 1.58, 2.25);
            *out.turn = -0.22 * b.side * hide + 0.34 * gx * (1. - 0.5 * hide);
            *out.nod = 0.08 * hide - 0.14 * gy * (1. - hide) - 0.06 * pop;
            *out.tilt = -b.side * 0.14 * hide + b.side * 0.18 * pop;
            *out.roll = -b.side * 0.045 * hide + b.side * 0.035 * pop;
            *out.squash = 0.048 * hide - 0.032 * pop;
            *out.blush = 0.35 + 0.45 * pop;
            *out.mode = if t >= 1.45 && t < 2.15 { 1. } else { 0. };
            if t >= 1.38 && t < 1.88 {
                *out.blink = out.blink.max(beat(t, 1.40, 1.60, 1.85));
            }
        }
        Stretch => {
            let up = ease(t, 0.18, 0.82) * (1. - ease(t, 1.85, 2.48));
            let sway = oscillate(1.35) * up;
            *out.nod = -0.18 * up + 0.09 * beat(t, 1.95, 2.28, 2.65);
            *out.tilt = 0.11 * sway;
            *out.roll = 0.042 * sway;
            *out.squash = -0.055 * up + 0.038 * beat(t, 1.95, 2.30, 2.68);
            *out.blush = 0.25 * up;
            p.keys[2] = 0.45 * up;
            *out.mode = if t >= 0.45 && t < 1.95 {
                7.
            } else if t >= 2.15 {
                1.
            } else {
                0.
            };
        }
        Beckon => {
            let active = ease(t, 0.10, 0.34) * (1. - ease(t, 1.78, 2.12));
            let bob = (TAU * 2.4 * t).sin() * active;
            *out.turn = 0.36 * gx;
            *out.nod = -0.15 * gy + 0.08 * active + 0.035 * bob;
            *out.tilt = b.side * 0.16 * active + 0.05 * bob;
            *out.roll = b.side * 0.036 * active;
            *out.squash = 0.024 * active - 0.014 * bob.abs();
            *out.blush = 0.55 * active;
            *out.mode = if t > 0.16 && t < 2.02 { 1. } else { 0. };
        }
        Twirl => {
            let prep = beat(t, 0.02, 0.18, 0.34);
            let spin = ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56));
            let wobble = beat(t, 1.48, 1.82, 2.24);
            let sway = (TAU * 3.1 * t).sin() * wobble;
            *out.lift = 0.065 * spin;
            *out.squash = 0.055 * prep - 0.042 * spin + 0.025 * wobble;
            *out.roll = b.side * 0.075 * spin + 0.052 * sway;
            *out.tilt = -b.side * 0.10 * spin + 0.14 * sway;
            *out.nod = 0.06 * prep - 0.05 * spin + 0.04 * wobble;
            *out.turn = 0.22 * gx * (1. - spin);
            *out.blush = 0.45 + 0.35 * wobble;
            *out.mode = if t >= 1.52 && t < 1.98 {
                8.
            } else if t >= 0.24 {
                1.
            } else {
                0.
            };
        }
        Propeller => {
            let prep = beat(t, 0.02, 0.14, 0.28);
            let active = ease(t, 0.18, 0.42) * (1. - ease(t, 1.92, 2.28));
            let hover = ease(t, 0.22, 0.72) * (1. - ease(t, 1.50, 2.12));
            let land = beat(t, 2.06, 2.20, 2.38);
            let bob = (TAU * 2.6 * t).sin() * hover;
            let turns = if r.outfit == Outfit::Sheep { 4. } else { 6. };
            *out.headpiece_spin = b.side * turns * TAU * ease(t, 0.18, 2.18);
            *out.headpiece_lift = 0.40 * hover + 0.026 * bob + 0.035 * land;
            *out.lift = 0.034 * beat(t, 0.14, 0.30, 0.54);
            *out.squash = 0.048 * prep - 0.028 * beat(t, 0.20, 0.38, 0.62) + 0.036 * land;
            *out.nod = -0.17 * hover + 0.05 * prep + 0.06 * land;
            *out.tilt = b.side * 0.09 * active + 0.04 * bob;
            *out.roll = b.side * 0.032 * active;
            *out.turn = 0.28 * gx;
            *out.blush = 0.50 * active + 0.25 * land;
            *out.mode = if t >= 0.22 && t < 2.25 { 1. } else { 0. };
        }
        Blow => {
            let puff1 = ease(t, 0.16, 0.44) * (1. - ease(t, 0.68, 1.06));
            let mid_hold = ease(t, 0.62, 0.85) * (1. - ease(t, 1.25, 1.48));
            let puff2 = ease(t, 1.10, 1.40) * (1. - ease(t, 1.78, 2.30));
            let fringe_lift = (0.62 * puff1).max(0.28 * mid_hold).max(0.78 * puff2);
            let blow = (puff1 + puff2).min(1.);
            p.keys[3] = 0.5 * fringe_lift;
            p.keys[4] = 0.5 * fringe_lift;
            p.keys[2] = 0.32 * blow;
            *out.nod = -0.13 * blow + 0.04 * beat(t, 2.15, 2.38, 2.65);
            *out.tilt = b.side * 0.06 * puff1 - b.side * 0.07 * puff2;
            *out.roll = b.side * 0.022 * (puff1 - puff2);
            *out.turn = 0.24 * gx;
            *out.squash = -0.024 * blow + 0.02 * beat(t, 2.10, 2.32, 2.55);
            *out.blush = 0.35 + 0.35 * blow;
            *out.mode = if t >= 0.14 && t < 2.10 {
                11.
            } else if t >= 2.20 {
                1.
            } else {
                0.
            };
        }
        Wink => {
            let w = ease(t, 0.14, 0.36) * (1. - ease(t, 1.52, 1.92));
            let lid = ease(t, 0.16, 0.28) * (1. - ease(t, 1.48, 1.72));
            if b.side > 0. {
                p.keys[0] = lid;
                p.keys[1] = 0.;
            } else {
                p.keys[0] = 0.;
                p.keys[1] = lid;
            }
            *out.turn = 0.32 * gx;
            *out.nod = -0.14 * gy + 0.05 * beat(t, 0.14, 0.34, 0.65);
            *out.tilt = b.side * 0.17 * w;
            *out.roll = b.side * 0.036 * w;
            *out.squash = 0.025 * beat(t, 0.10, 0.28, 0.55) - 0.02 * w;
            *out.blush = 0.85 * w;
            *out.mode = 10.;
        }
        Hula => {
            let env = ease(t, 0.16, 0.48) * (1. - ease(t, 3.72, 4.15));
            let dir = b.side * (1. - 2. * ease(t, 1.85, 2.35));
            let hip = (TAU * 1.15 * t).sin();
            for (thigh, shin, side) in [("Thigh.L", "Shin.L", 1.), ("Thigh.R", "Shin.R", -1.)] {
                let bend = (0.5 - 0.5 * side * hip) * env;
                r.turn(p, r.id(thigh), x(-0.11 * bend));
                r.turn(p, r.id(shin), x(0.24 * bend));
            }
            *out.roll = 0.115 * hip * env;
            *out.tilt = -0.155 * hip * env + 0.095 * dir * env;
            *out.nod = -0.04 * (1. - hip * hip) * env;
            *out.turn = 0.24 * dir * env + 0.14 * gx;
            *out.squash = 0.068 * (hip * hip) * env;
            *out.lift = 0.018 * (1. - hip * hip) * env;
            *out.blush = 0.78 * env;
            *out.mode = if t >= 0.75 && t < 3.85 { 1. } else { 0. };
        }
        _ => return false,
    }
    true
}

/// Plus arm IK parameters for `acting::relaxed_arms`.
#[derive(Default)]
pub struct ArmParams {
    pub spread: f32,
    pub raise: f32,
    pub flick: f32,
    pub shy: f32,
    pub hula: f32,
    pub hula_same: f32,
    pub hula_w1: f32,
    pub hula_w2: f32,
    pub air: f32,
}

pub fn arm_params(b: &Brain, side: f32) -> Option<ArmParams> {
    if !is_trick(b.act) {
        return None;
    }
    let t = b.t;
    let waving = matches!(b.act, Salute | Beckon) && side == b.side;
    let spread = match b.act {
        Dance | Cheer | Twirl | Hula => 0.089,
        Salute | Beckon | Propeller => 0.028,
        _ => 0.,
    };
    let (raise, flick) = match b.act {
        Salute if waving => {
            let salute = ease(t, 0.08, 0.30) * (1. - ease(t, 1.05, 1.32));
            let wave = ease(t, 1.15, 1.40) * (1. - ease(t, 2.05, 2.35));
            let f = if t < 1.18 {
                -0.72
            } else {
                ((t - 1.20) * TAU * 1.85).sin()
            };
            ((salute + wave).min(1.), f)
        }
        Beckon if waving => (
            ease(t, 0.10, 0.34) * (1. - ease(t, 1.78, 2.12)) * 0.88,
            ((t - 0.18) * TAU * 2.4).sin() * 0.72,
        ),
        Stretch => (
            ease(t, 0.18, 0.82) * (1. - ease(t, 1.85, 2.48)) * 0.92,
            -0.35,
        ),
        Twirl => (
            ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56)) * 0.55,
            0.25,
        ),
        Dance => {
            let sway_w = ease(t, 1.15, 1.45) * (1. - ease(t, 2.85, 3.18));
            let phase = TAU * 2.1 * (t - 1.15);
            (
                sway_w * (0.45 + 0.35 * (phase * side).sin().max(0.)),
                phase.sin() * 0.5,
            )
        }
        Cheer => {
            let u = t % 0.84;
            (
                0.55 + 0.45 * beat(u, 0.12, 0.42, 0.72),
                (TAU * 2.4 * t).sin() * 0.4,
            )
        }
        Propeller => (
            ease(t, 0.22, 0.48) * (1. - ease(t, 1.85, 2.20)) * 0.35,
            (TAU * 2.6 * t).sin() * 0.3,
        ),
        Wink if side == b.side => (
            ease(t, 0.14, 0.36) * (1. - ease(t, 1.52, 1.92)) * 0.42,
            0.25,
        ),
        _ => (0., 0.),
    };
    let shy = match b.act {
        Shy => ease(t, 0.12, 0.42) * (1. - ease(t, 2.05, 2.52)),
        Peek if side == b.side => ease(t, 0.08, 0.36) * (1. - ease(t, 1.12, 1.48)),
        _ => 0.,
    };
    let hula = if b.act == Hula {
        ease(t, 0.16, 0.48) * (1. - ease(t, 3.72, 4.15))
    } else {
        0.
    };
    let hula_dir = b.side * (1. - 2. * ease(t, 1.85, 2.35));
    let hula_same = (side * hula_dir + 1.) * 0.5;
    let hula_w1 = (TAU * 1.15 * t + 0.35 * hula_same).sin();
    let hula_w2 = (TAU * 1.15 * t + 0.35 * hula_same - 0.95).sin();
    let air = match b.act {
        Cheer => beat(t % 0.84, 0.14, 0.42, 0.70) * 0.85,
        Dance => beat(t, 1.95, 2.20, 2.48) * 0.75 + beat(t, 0.05, 0.65, 1.30) * 0.35,
        Stretch => ease(t, 0.18, 0.82) * (1. - ease(t, 1.85, 2.48)) * 0.65,
        Twirl => ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56)) * 0.70,
        _ => 0.,
    };
    Some(ArmParams {
        spread,
        raise,
        flick,
        shy,
        hula,
        hula_same,
        hula_w1,
        hula_w2,
        air,
    })
}

pub fn apply_upper_arm(to: Vec3, side: f32, p: &ArmParams) -> Vec3 {
    let to = to
        .lerp(Vec3::new(side * 0.62, -0.22, 0.75), p.shy)
        .normalize();
    let hula_upper = Vec3::new(side * 0.22, -0.20 + 0.11 * p.hula_w1, 0.95)
        .lerp(Vec3::new(side * 0.90, -0.10 + 0.13 * p.hula_w1, 0.42), p.hula_same);
    to.lerp(hula_upper, p.hula).normalize()
}

pub fn apply_forearm(to: Vec3, side: f32, p: &ArmParams) -> Vec3 {
    let to = to
        .lerp(Vec3::new(side * 0.18, 0.18, 0.96), p.shy)
        .normalize();
    let hula_fore = Vec3::new(-side * 0.76, -0.02 + 0.22 * p.hula_w2, 0.64)
        .lerp(Vec3::new(side * 0.92, 0.02 + 0.24 * p.hula_w2, 0.36), p.hula_same);
    to.lerp(hula_fore, p.hula).normalize()
}

pub fn shoulder_pad_extra(p: &ArmParams) -> (f32, f32) {
    (
        0.085 * p.shy + 0.065 * p.hula,
        0.145 * p.shy + (0.105 + 0.075 * (1. - p.hula_same)) * p.hula,
    )
}

/// Computes default-outfit left/right hairpin clasp centers & minimum-variance wheel axles.
pub fn compute_clasp_axles(
    outfit: Outfit,
    parts: &[Part],
    skin: &[Weight],
) -> [(Vec3, Vec3); 2] {
    if outfit != Outfit::Default {
        return [(Vec3::ZERO, Vec3::X); 2];
    }
    std::array::from_fn(|idx| {
        let range = parts[CLASPS[idx]].vertices.clone();
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for v in &skin[range.clone()] {
            lo = lo.min(v.bind);
            hi = hi.max(v.bind);
        }
        let center = (lo + hi) * 0.5;
        let mut c = [Vec3::ZERO; 3];
        for v in &skin[range] {
            let d = v.bind - center;
            c[0] += d * d.x;
            c[1] += d * d.y;
            c[2] += d * d.z;
        }
        let cov = Mat3::from_cols(c[0], c[1], c[2]);
        let sign = if idx == 0 { 1. } else { -1. };
        let mut axis = Vec3::new(sign, 0.2, 0.).normalize();
        if cov.determinant().abs() > 1e-12 {
            let inv = cov.inverse();
            for _ in 0..20 {
                axis = (inv * axis).normalize();
            }
        }
        if axis.x * sign < 0. {
            axis = -axis;
        }
        (center, axis)
    })
}

/// Deforms hairpins (Default), Santa hat (Santa), or elliptical neck collar + brass bell (Sheep).
#[allow(clippy::too_many_arguments)]
pub fn spin_headpiece(
    outfit: Outfit,
    parts: &[Part],
    skin: &[Weight],
    joints: &[(usize, Mat4)],
    bell_pin: Option<Vec3>,
    sheep_collar: &Option<(Range<usize>, Vec3, Vec2)>,
    clasp_axles: &[(Vec3, Vec3); 2],
    head_id: usize,
    g: &[Mat4],
    points: &mut [Vec3],
    spin: f32,
    lift: f32,
) {
    if outfit == Outfit::Sheep {
        let Some((range, center, radii)) = sheep_collar.clone() else {
            return;
        };
        let bell = parts[TIE].vertices.clone();
        let (node, inv) = joints[skin[bell.start].joints[0] as usize];
        let chest = g[node] * inv;
        let chest_inv = chest.inverse();
        let rot = Quat::from_rotation_y(spin);
        let (rx, rz) = (radii.x, radii.y);
        for p in &mut points[range] {
            let d = chest_inv.transform_point3(*p) - center;
            let r = rot * Vec3::new(d.x / rx, d.y, d.z / rz);
            *p = chest.transform_point3(center + Vec3::new(r.x * rx, r.y, r.z * rz));
        }
        if let Some(anchor) = bell_pin {
            let pd = anchor - center;
            let pr = rot * Vec3::new(pd.x / rx, pd.y, pd.z / rz);
            let new_pin = center + Vec3::new(pr.x * rx, pr.y, pr.z * rz);
            for p in &mut points[bell] {
                let v = chest_inv.transform_point3(*p);
                *p = chest.transform_point3(new_pin + rot * (v - anchor));
            }
        }
        return;
    }
    let head = g[head_id];
    let up = head.y_axis.truncate().normalize();
    if outfit == Outfit::Santa {
        let cap = parts[HAT].vertices.clone();
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &pt in &points[cap] {
            lo = lo.min(pt);
            hi = hi.max(pt);
        }
        let center = (lo + hi) * 0.5;
        let rot = Quat::from_axis_angle(up, spin);
        let offset = up * lift;
        for id in CLASPS {
            for pt in &mut points[parts[id].vertices.clone()] {
                *pt = center + rot * (*pt - center) + offset;
            }
        }
    } else {
        for (idx, id) in CLASPS.into_iter().enumerate() {
            let range = parts[id].vertices.clone();
            let (node, inv) = joints[skin[range.start].joints[0] as usize];
            let xform = g[node] * inv;
            let (bind_center, bind_axis) = clasp_axles[idx];
            let center = xform.transform_point3(bind_center);
            let axis = xform.transform_vector3(bind_axis).normalize();
            let dir = if idx == 0 { 1. } else { -1. };
            let rot = Quat::from_axis_angle(axis, spin * dir);
            for pt in &mut points[range] {
                *pt = center + rot * (*pt - center);
            }
        }
    }
}

fn alternating(i: i32) -> f32 {
    if i & 1 == 0 { 1. } else { -1. }
}

fn crossed(old: f32, now: f32, offset: f32, period: f32) -> Option<i32> {
    let index = |t: f32| ((t - offset) / period + 0.0001).floor() as i32;
    let n = index(now);
    (n >= 0 && n > index(old)).then_some(n)
}

/// SFX and doodle triggers for the 12 Plus actions (called from `Effects::tick`).
pub fn effects_tick(
    b: &Brain,
    last: f32,
    new: bool,
    side: f32,
    mut sound: impl FnMut(S, f32, f32),
    mut pop: impl FnMut(M, f32, u8),
) {
    let t = b.t;
    let at = |s: f32| last < s && t >= s;
    let every = |offset, period| crossed(last, t, offset, period);
    match b.act {
        Dance => {
            if new {
                sound(S::Twinkle, 0.85, 1.08);
                pop(M::Glints, side, 14);
            }
            if let Some(n) = every(0.45, 0.62) {
                sound(S::Skip, 0.85, [1., 1.125, 1.25, 1.5][n as usize % 4]);
                pop(M::Note, side * alternating(n), 15);
            }
        }
        Cheer => {
            if let Some(n) = every(0.16, 0.84) {
                sound(S::Boing, 0.92, 1.06 + 0.05 * alternating(n));
                pop(M::Launch, side, 9);
                pop(M::Love, -side * alternating(n), 16);
            } else if every(0.68, 0.84).is_some() {
                sound(S::Plop, 0.86, 1.04);
                pop(M::Dust, side, 10);
            }
        }
        Shy => {
            if at(0.15) {
                sound(S::Heart, 0.84, 1.08);
                pop(M::Love, side, 18);
            }
            if at(1.05) {
                sound(S::Flutter, 0.66, 1.12);
                pop(M::WiggleHead, -side, 10);
            }
        }
        Salute => {
            if at(0.16) {
                sound(S::Twinkle, 0.82, 1.14);
                pop(M::Glints, side, 13);
            }
            if at(1.30) {
                sound(S::Flutter, 0.74, 1.06);
                pop(M::Glints, -side, 13);
            }
        }
        Peek => {
            if at(0.18) {
                sound(S::Rustle, 0.66, 1.08);
            }
            if at(1.38) {
                sound(S::Twinkle, 0.84, 1.16);
                pop(M::Glints, side, 14);
            }
        }
        Stretch => {
            if at(0.35) {
                sound(S::Rustle, 0.70, 0.95);
            }
            if at(1.95) {
                sound(S::Jingle, 0.68, 1.04);
                pop(M::Sleep, side, 20);
            }
        }
        Beckon => {
            if at(0.28) {
                sound(S::Flutter, 0.76, 1.12);
                pop(M::Love, side, 16);
            }
            if at(1.05) {
                sound(S::Flutter, 0.72, 1.16);
            }
        }
        Twirl => {
            if at(0.36) {
                sound(S::Jingle, 0.82, 1.12);
                pop(M::Glints, side, 14);
            }
            if at(1.10) {
                sound(S::Flutter, 0.72, 1.06);
            }
            if at(1.65) {
                sound(S::Twinkle, 0.82, 1.18);
                pop(M::Glints, -side, 14);
            }
        }
        Propeller => {
            if at(0.22) {
                sound(S::Flutter, 0.84, 1.24);
                pop(M::Glints, side, 16);
            }
            if at(0.68) {
                sound(S::Jingle, 0.78, 1.18);
            }
            if at(2.12) {
                sound(S::Twinkle, 0.80, 1.14);
                pop(M::Glints, -side, 14);
            }
        }
        Blow => {
            if at(0.18) {
                sound(S::Huff, 0.88, 1.18);
            }
            if at(0.45) {
                sound(S::Flutter, 0.65, 1.15);
            }
            if at(1.12) {
                sound(S::Huff, 0.94, 1.24);
                pop(M::Glints, -side, 12);
            }
            if at(1.42) {
                sound(S::Flutter, 0.72, 1.22);
            }
            if at(2.25) {
                sound(S::Twinkle, 0.72, 1.12);
            }
        }
        Wink => {
            if at(0.22) {
                sound(S::Twinkle, 0.88, 1.24);
                pop(M::Glints, side, 16);
            }
            if at(0.75) {
                sound(S::Heart, 0.80, 1.12);
                pop(M::Love, -side, 18);
            }
        }
        Hula => {
            let note_kind = |salt: u32, slot: u8| -> u8 {
                let h = b
                    .clock
                    .to_bits()
                    .wrapping_add(salt.wrapping_mul(0x9E37_79B9))
                    .wrapping_mul(0x85EB_CA6B);
                ((h >> 16) as u8 & 1) | ((slot % 3) << 1)
            };
            if at(0.24) {
                sound(S::Flutter, 0.82, 1.14);
                pop(M::HulaNote(note_kind(1, 0)), side, 22);
            }
            if at(0.95) {
                sound(S::Twinkle, 0.78, 1.12);
                pop(M::HulaNote(note_kind(2, 2)), -side, 22);
            }
            if at(1.75) {
                pop(M::HulaNote(note_kind(3, 1)), side, 22);
            }
            if at(2.05) {
                sound(S::Flutter, 0.86, 1.18);
            }
            if at(2.60) {
                sound(S::Twinkle, 0.82, 1.16);
                pop(M::HulaNote(note_kind(4, 0)), -side, 22);
            }
            if at(3.25) {
                pop(M::HulaNote(note_kind(5, 2)), side, 18);
            }
            if at(3.65) {
                sound(S::Flutter, 0.72, 1.08);
            }
        }
        _ => {}
    }
}
