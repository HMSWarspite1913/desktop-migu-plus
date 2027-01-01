//! Authored beats for the little plush. Sample clips in pose space and layer
//! gestures here. Facing corrections and the physics history live elsewhere.
use crate::{
    brain::{Action::*, BUMP_SEAT, Brain, CRY_TIME, DT, PRESS_TIME, beat, ease},
    rig::{BODY_SCALE, Outfit, Pose, Rig},
};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;
// Phase, in repeats, shared by the performance and the accompanying sounds.
pub const KICK_HZ: f32 = 2.48;
pub const STAMP_HZ: f32 = 3.4;
pub const DIZZY_FRAMES: usize = 28;
const PRONE_PITCH: f32 = 1.135;
pub fn dizzy_phase(b: &Brain) -> f32 {
    (b.clock * TAU / (DT * DIZZY_FRAMES as f32)).rem_euclid(TAU)
}
pub fn stride_cycles(b: &Brain) -> f32 {
    let time = if b.manual { b.t } else { b.stride };
    time * if b.act == Walk { 1. } else { 1.5 }
}
pub fn x(a: f32) -> Quat {
    Quat::from_rotation_x(a)
}
pub fn y(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}
pub fn z(a: f32) -> Quat {
    Quat::from_rotation_z(a)
}

#[derive(Clone)]
pub struct Acting {
    pub pose: Pose,
    pub face: [f32; 4],
    pub roll: f32,
    pub pitch: f32,
    pub squash: f32,
    pub height: f32,
    pub reach: f32,
    pub headpiece_spin: f32,
    pub headpiece_lift: f32,
}
impl Acting {
    pub(crate) fn blend_from(&mut self, old: &Self, t: f32) {
        self.pose.blend(&old.pose, t);
        if old.face[0] == 9. || self.face[0] == 9. {
            self.face[2] += (old.face[2] - self.face[2]) * t;
        }
        // Petting can cut short the usual drying blink.
        // Keep the wet print until the lids meet or the last glint is gone.
        if old.face[0] == 9. && old.face[3] > 0. && matches!(self.face[0], 0. | 1.) {
            if self.face[0] == 1. {
                self.pose.keys[..2].fill(1. - t);
            }
            self.face[0] = 9.;
            self.face[3] = old.face[3] * t;
        }
        for (v, a) in [
            (&mut self.roll, old.roll),
            (&mut self.pitch, old.pitch),
            (&mut self.squash, old.squash),
            (&mut self.height, old.height),
            (&mut self.reach, old.reach),
            (&mut self.headpiece_spin, old.headpiece_spin),
            (&mut self.headpiece_lift, old.headpiece_lift),
        ] {
            *v += t * (a - *v);
        }
    }
    pub fn rotation(&self, yaw: f32) -> Quat {
        z(self.roll) * y(yaw) * x(self.pitch)
    }

    pub fn wardrobe(&mut self, r: &Rig, progress: f32, turn: f32) {
        if progress == 1. && turn == 1. {
            return;
        }
        // The camera carries the jump between the floor and the panel.
        // Let the boots trail behind and open the sleeves for balance.
        let flight = beat(progress, 0.08, 0.43, 0.84);
        let push = beat(progress, 0., 0.085, 0.2);
        let settle = beat(progress, 0.78, 0.87, 1.);
        let inside = ease(progress, 0.38, 0.94);
        let bend = beat(turn, 0., 0.11, 0.18) * inside;
        let jump = ((turn - 0.135) / 0.43).clamp(0., 1.);
        let air = 4. * jump * (1. - jump) * inside;
        let land = beat(turn, 0.53, 0.60, 0.69) * inside;
        let bounce = beat(turn, 0.62, 0.70, 0.79) * inside;
        let show = ease(turn, 0.47, 0.66) * (1. - ease(turn, 0.84, 1.)) * inside;
        self.height += 0.255 * air + 0.045 * bounce;
        self.squash += 0.05 * push + 0.067 * settle + 0.11 * bend + 0.105 * land
            - 0.035 * (flight + bounce)
            - 0.044 * beat(turn, 0.13, 0.19, 0.30) * inside;
        self.roll += 0.072 * flight - 0.065 * bend + 0.058 * show;
        r.turn(
            &mut self.pose,
            r.id("Head"),
            y(-self.face[1] * 0.28 * show)
                * z(0.12 * show - 0.07 * air)
                * x(0.16 * (land + bend) - 0.07 * flight),
        );
        let open = 0.56 * flight + 0.91 * air;
        for (side, arm, thigh, shin) in [
            (1., "UpperArm.L", "Thigh.L", "Shin.L"),
            (-1., "UpperArm.R", "Thigh.R", "Shin.R"),
        ] {
            let lift = open + show * if side > 0. { 1.48 } else { 0.73 };
            r.turn(&mut self.pose, r.id(arm), z(side * lift) * x(-0.44 * lift));
            let kick = if side > 0. { flight + air } else { show };
            // Keep the thigh inside the hem. Finish the outward sweep below
            // the knee so the lifted boot still clears the supporting leg.
            let sweep = z(side * 0.26 * kick);
            r.turn(&mut self.pose, r.id(thigh), sweep * x(-0.18 * kick));
            r.turn(&mut self.pose, r.id(shin), x(1.15 * kick) * sweep);
        }
        let joy = (show + air + 0.7 * land).min(1.);
        if joy > 0.34 {
            self.face[0] = 1.;
            self.face[2] = joy;
            self.pose.keys[..2].fill(0.);
        }
    }
}
#[derive(Default)]
pub struct Animator {
    current: Option<Acting>,
    previous: Option<Acting>,
    serial: u64,
    loose_fringe: f32,
}
impl Animator {
    pub fn act(&mut self, r: &Rig, b: &Brain, suspension: f32) -> Acting {
        if b.serial != self.serial {
            self.serial = b.serial;
            self.previous = self.current.take();
        }
        let mut a = perform(r, b, suspension);
        if let Some(from) = &self.previous {
            let duration = match b.act {
                Pat | Stand | Delight if from.face[0] == 9. => 0.36,
                Hold | Press | Poke | Pat | Brush | Drop | Land | Hang => 0.14,
                Lie | Flop => 0.68,
                Trip | Bump => 0.115,
                _ if from.pitch.abs() > 0.65 => 0.56,
                Sulk | Pant => 0.39,
                // The sulk-to-cry change crosses from seated to standing.
                // Blend it slowly so the natural trigger never snaps upright.
                Cry if !b.seated => 0.58,
                Leap | Fix | Stand | Chase | Tiptoe | Cheer | Dance | Shy | Salute | Peek
                | Stretch | Beckon | Twirl | Propeller | Blow | Wink | Hula => 0.19,
                _ => 0.26,
            };
            let f = ease(b.t + DT * 0.35, 0., duration) * b.pickup;
            if f < 1. {
                a.blend_from(from, 1. - f);
            } else {
                self.previous = None;
            }
        }
        // Save the unposed targets so a transition never applies IK twice.
        self.current = Some(a.clone());
        // Gravity turns the loose fringe over its existing crease. Allow a
        // few drawings for it to catch up, including on release and landing.
        let roll = suspension + b.spin.angle - b.sway + a.roll;
        let loose = matches!(b.act, Hold | Hang | Drop)
            && !b.hold.is_some_and(|h| h.part == crate::rig::BANG);
        let target = if loose {
            ease(-roll.cos(), 0.04, 0.73)
        } else {
            0.
        };
        self.loose_fringe += (target - self.loose_fringe).clamp(-DT * 5., DT * 6.);
        if self.loose_fringe > 0. && !matches!(b.act, Brush | Fix | Blow) {
            // Equal brush weights leave the point centred between the temples.
            a.pose.keys[3..=4].fill(0.5 * crate::brain::smooth(self.loose_fringe));
        }
        if b.act == Hang {
            // The catch is a contact key. Both mitts must already meet on
            // this drawing even when the rest of the body is easing in.
            a.reach = 1.;
        }
        if a.reach > 0.001 {
            reach(r, &mut a.pose, a.reach, a.height, b);
        }
        r.elbows(&mut a.pose);
        a
    }
}
// Horizontal component of the pull across the doll. As the body trails
// the pointer the far shoulder takes the weight; it swaps on a backswing.
fn load_direction(b: &Brain) -> f32 {
    (b.sway * 1.62 + 0.62 * b.yaw.sin() + b.spin.angle.sin() * 0.66).clamp(-1., 1.)
}
// The doll can only reach as high as her shoulders and forearms allow.
// Measure from the floor under this pose, including the live jump arc.
// Once caught, the floor is the lower limit for the suspended doll's feet.
fn target_height(b: &Brain) -> f32 {
    b.pointer
        .map_or(1.6, |q| q.y - if b.act == Hang { 0. } else { b.y })
}
fn overhead(b: &Brain) -> f32 {
    ease(target_height(b), 0.52, 1.05)
}

// Two-link IK. Fan the paws out for a high target; for a close or low
// target, direct both wrists forward, down or sideways toward the pointer.
fn reach(r: &Rig, p: &mut Pose, w: f32, lift: f32, b: &Brain) {
    let reaching = matches!(b.act, Tiptoe | Leap);
    let high = overhead(b);
    let wave = if reaching {
        (b.clock * TAU * 2.8).sin() * high
    } else {
        0.
    };
    let lean = load_direction(b);
    // The fleece is sewn into the chest. Lift the paws by turning the arm
    // instead of pulling the whole shoulder seam up to the cheek.
    let fleece = r.outfit == Outfit::Sheep;
    let (shrug, stagger) = if fleece {
        (0.005 * high, -0.007 * wave)
    } else if reaching {
        (0.073 * high, -0.026 * wave)
    } else {
        (0.055 * high, -0.014 * lean)
    };
    // Roll the head back on its seam while the shoulders come forward.
    let base = r.globals(p);
    // The launch crouch in the source clip pitches the chin ahead of
    // the shoulders. Preserve the clearance as the torso folds forward.
    let shoulders = (base[r.id("UpperArm.L")].w_axis.z + base[r.id("UpperArm.R")].w_axis.z) * 0.5;
    let chin = (base[r.id("Head")].w_axis.z - shoulders).max(0.);
    let cheek = 0.41 * (crate::rig::HEAD_SCALE - BODY_SCALE);
    let clearance = (0.19 * BODY_SCALE + cheek + chin) * ease(w, 0., 0.81) * (0.46 + 0.54 * high);
    let head = r.id("Head");
    let tuck = if fleece { 0.018 * w } else { 0. };
    p.nodes[head].p -= base[r.parent[head].unwrap()]
        .inverse()
        .transform_vector3(Vec3::new(0., tuck, clearance));
    // At toe-off the leading cuff swings past the fullest part of the
    // cheek. Bring the shoulders through just before the feet leave.
    let forward = (if fleece { 0.049 } else { 0.103 })
        + if b.act == Leap {
            0.035 * beat(b.t % 0.95, 0.04, 0.165, 0.31)
        } else {
            0.
        };
    for (name, dy) in [
        ("UpperArm.L", shrug + stagger),
        ("UpperArm.R", shrug - stagger),
    ] {
        let id = r.id(name);
        p.nodes[id].p += base[r.parent[id].unwrap()]
            .inverse()
            .transform_vector3(Vec3::new(0., dy, forward) * w);
    }
    let g = r.globals(p);
    // Solve the shared grip inside the intersection of both reach spheres.
    // The loaded elbow straightens; the other elbow folds while the paws
    // stay at the same height. The arm lengths come from the animated rig.
    let joint = |name: &str| g[r.id(name)].w_axis.truncate();
    let center = (joint("UpperArm.L") + joint("UpperArm.R")) * 0.5;
    let grip = center + Vec3::new(0.065 * lean, 0., 0.192 + 0.064 * (1. - high)) * BODY_SCALE;
    let wrist_offset = 0.048 * BODY_SCALE;
    let mut catch_y = center.y + (target_height(b) - 0.60).clamp(-0.26, 0.33);
    for (side, u, f, h) in [
        (1., "UpperArm.L", "Forearm.L", "Hand.L"),
        (-1., "UpperArm.R", "Forearm.R", "Hand.R"),
    ] {
        let (a, elbow, wrist) = (joint(u), joint(f), joint(h));
        let span = a.distance(elbow) + elbow.distance(wrist) - 0.002;
        let ix = grip.x + wrist_offset * side - a.x;
        let iz = grip.z - a.z;
        let dy = (span * span - ix * ix - iz * iz).max(0.).sqrt();
        // The wrist offset translates both reach limits together, even
        // when the arm is fully extended and the interval is a single point.
        let shared_y = a.y + 0.006 * side * lean;
        catch_y = catch_y.clamp(shared_y - dy, shared_y + dy);
    }
    for (suffix, side) in [("L", 1.), ("R", -1.)] {
        let upper = r.id(&format!("UpperArm.{suffix}"));
        let lower = r.id(&format!("Forearm.{suffix}"));
        let hand = r.id(&format!("Hand.{suffix}"));
        let a = g[upper].w_axis.truncate();
        let joint = g[lower].w_axis.truncate();
        let c = g[hand].w_axis.truncate();
        let len = a.distance(joint);
        let len2 = joint.distance(c);
        let pull = side * lean;
        let goal = if reaching {
            let delta = b.pointer.map_or(0., |q| q.x - b.x);
            let height = target_height(b) - lift - 0.55 - shrug;
            let up = ease(height, 0.12, 0.52);
            let wave_x = 0.093 * wave * up;
            // Counteract the turn of the body. A near cursor gets both
            // paws; for a high one the wrists take turns leading the reach.
            let lateral = (delta - b.yaw.sin() * 0.31).clamp(-0.56, 0.56);
            let span = (0.119 + 0.165 * up) * BODY_SCALE;
            let x = center.x + side * (span + side * (wave_x + lateral)).max(0.110);
            Vec3::new(
                x,
                a.y + height.clamp(-0.34, 0.344) - 0.077 * side * wave * up,
                a.z + (0.27 - 0.07 * up) * BODY_SCALE,
            )
        } else {
            Vec3::new(grip.x + wrist_offset * side, catch_y - 0.006 * pull, grip.z)
        };
        let axis = (goal - a).normalize();
        let dist = (goal - a).length().min(len + len2 - 0.002);
        let along = (len * len - len2 * len2 + dist * dist) / (2. * dist);
        let pole = Vec3::new(side * (1. + 0.72 * pull), -1.35, 0.82);
        let elbow = a
            + axis * along
            + (pole - axis * axis.dot(pole)).normalize()
                * (len * len - along * along).max(0.).sqrt();
        let up = Quat::from_rotation_arc((joint - a).normalize(), (elbow - a).normalize());
        let fore = Quat::from_rotation_arc(
            up * (c - joint).normalize(),
            (a + axis * dist - elbow).normalize(),
        );
        r.turn(p, upper, Quat::IDENTITY.slerp(up, w));
        r.turn(p, lower, Quat::IDENTITY.slerp(fore, w));
    }
}

fn perform(r: &Rig, b: &Brain, suspension: f32) -> Acting {
    let (t, act) = (b.t, b.act);
    let mut tilt = 0.;
    let mut pitch = 0.;
    let mut nod = 0.;
    let mut turn = 0.;
    let mut roll = 0.;
    let mut squash = 0.;
    let mut mode = 0.;
    let mut blush = 0.;
    let mut lift = 0.;
    let mut reach = 0.;
    let mut headpiece_spin = 0.;
    let mut headpiece_lift = 0.;
    let (gx, gy) = (b.look.x, b.look.y);
    let cycle = if b.manual { b.t } else { b.stride };
    let mut blink = b.blink;
    let mut tears = 0.;
    let mut p = match act {
        Rise => r.sample("StandUp", t * if b.rising_fast() { 2.27 } else { 1.2 }),
        Sit => r.sample("SitDown", t * 1.2),
        Walk => r.looping("Walk", cycle),
        Run | Chase | Skip => r.looping("Run", cycle),
        Wave | Stamp | Fix if b.seated => r.looping("Sit", t),
        Wave | Salute => r.looping("Idle", t),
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
        Hop => r.looping("Jump", t),
        Leap => r.sample("Jump", t * 1.32),
        Tiptoe => r.sample("Idle", 0.),
        Stamp => r.sample("Jump", 0.09 + (t * TAU * 3.15).sin().abs() * 0.125),
        // The standing cycle shifts the weight from foot to foot. Keep the
        // sleeping pose still and let the breathing below move the fabric.
        Lie => r.sample("Idle", 0.),
        Flop => r.looping("Idle", t),
        Bump => {
            let mut pose = r.sample("Idle", 0.);
            pose.blend(&r.looping("Sit", t), ease(t, 0.24, BUMP_SEAT));
            pose
        }
        Trip => {
            let mut run = r.looping("Run", b.stride);
            run.blend(&r.looping("Idle", t), ease(t, 0.055, 0.445));
            run
        }
        Fix => r.sample("Jump", ((t - 0.62) * 1.52).clamp(0., 1.25)),
        Drop | Hold | Hang => r.sample("Jump", 0.58),
        _ => r.looping(if b.seated { "Sit" } else { "Idle" }, t),
    };
    let oscillate = |hz: f32| (TAU * hz * t).sin();
    match act {
        Stand | Rest | Watch => {
            let curious = if act == Watch { 1. } else { 0.5 };
            tilt = 0.07 * oscillate(0.34) * curious
                + 0.14 * b.side * beat(t, 0.44, 0.88, 1.62) * curious;
            turn = 0.28 * gx;
            nod = -0.14 * gy;
            if let Some(grab) = b.tail_grip {
                let tug = b.pointer.unwrap_or(grab.pos.truncate()) - grab.pos.truncate();
                let taut = ease(tug.length(), 0.29, 0.91);
                tilt -= 0.063 * taut * (grab.pos.x - b.x).signum();
                if taut > 0.55 {
                    mode = 6.;
                    blush = 0.5;
                }
            }
            if act == Watch {
                nod -= 0.06 * beat(t, 1.6, 1.86, 2.3);
            }
            if let Some(ms) = b.countdown {
                // A small nod on each syllable and a little more spring
                // in the last three. Leave the seated feet on their ledge.
                let phase = ms.rem_euclid(1000) as f32 * 0.001;
                let side = if ms.div_euclid(1000) % 2 == 0 {
                    1.
                } else {
                    -1.
                };
                let emphasis = if ms >= -3000 { 1.3 } else { 1. };
                let accent = beat(phase, 0., 0.12, 0.42) * emphasis;
                tilt += side * 0.095 * beat(phase, 0., 0.19, 0.64);
                nod += 0.14 * accent;
                squash = 0.039 * accent - 0.019 * beat(phase, 0.14, 0.31, 0.53);
                blush = 0.42;
            }
        }
        Rise => {
            nod = 0.08 * beat(t, 0., 0.24, 0.48);
            squash = 0.037 * beat(t, 0., 0.15, 0.44);
        }
        Sit => {
            squash = 0.04 * beat(t, 0.92, 1.12, 1.25);
        }
        Walk | Run | Chase | Skip => {
            let fast = act != Walk;
            let phase = stride_cycles(b) * TAU;
            let bounce = (phase.sin()).abs();
            roll = phase.cos() * if fast { 0.051 } else { 0.058 };
            tilt = -0.045 * (phase - 0.57).cos();
            nod = if act == Chase { -0.15 * gy } else { -0.045 };
            if act == Chase {
                turn = -b.yaw * 0.17;
            }
            if fast {
                // Keep a planted phase on each stride. A turn in place can
                // freeze the stride clock, so fade flight with forward speed.
                let flight = if act == Skip {
                    0.149 * ease(bounce, 0.36, 1.)
                } else {
                    0.033 * ease(bounce, 0.74, 1.)
                };
                lift = if b.manual {
                    flight
                } else {
                    flight * ease(b.speed * b.yaw.sin(), 0.15, 0.85)
                };
                squash = 0.029 * (phase * 2.).cos();
            }
            if act == Skip {
                squash -= 0.036 * bounce;
                mode = if phase.cos() > 0.24 { 1. } else { 0. };
                blush = 0.69;
                for (name, side) in [("UpperArm.L", 1.), ("UpperArm.R", -1.)] {
                    r.turn(&mut p, r.id(name), z(side * (0.09 + 0.075 * bounce)));
                }
            }
        }
        Hop => {
            let u = t % 1.25;
            lift = crate::brain::hop_height(t);
            squash = 0.073 * beat(u, 0.05, 0.2, 0.32) - 0.062 * beat(u, 0.24, 0.39, 0.57)
                + 0.086 * beat(u, 0.89, 1., 1.17);
            if u > 0.28 && u < 0.87 {
                mode = 1.;
            }
        }
        Wave => {
            turn = 0.34 * gx;
            tilt = b.side * 0.09 * beat(t, 0.2, 1.15, 2.35);
            roll = b.side * 0.036 * beat(t, 0.11, 0.47, 2.32);
            squash = -0.018 * beat(t, 0.23, 0.55, 0.88) - 0.013 * beat(t, 1., 1.29, 1.69);
            nod = -0.24 * gy + 0.07 * beat(t, 0., 0.22, 0.54);
            blush = 0.55;
            if (0.8..1.48).contains(&t) {
                mode = 1.;
            }
        }
        Lie | Flop => {
            let back = act == Lie;
            pitch = if back { -1.238 } else { PRONE_PITCH };
            nod = if back { 0.04 } else { -0.21 };
            turn = if back { -b.side * 0.26 } else { b.side * 0.39 };
            if back {
                // Compress the stuffing in depth at the head joint, with the
                // fringe, headphones and clasps following the same transform.
                p.nodes[r.id("Head")].s.z *= 0.86;
                for thigh in ["Thigh.L", "Thigh.R"] {
                    r.turn(&mut p, r.id(thigh), x(0.17));
                }
            } else {
                roll = 0.03 * oscillate(0.29);
            }
            squash = 0.014 * oscillate(0.4) + 0.08 * beat(t, 0.53, 0.68, 0.88);
            if back && t > 1.24 {
                mode = 5.;
            }
        }
        Notice => {
            nod = -0.14 * beat(t, 0., 0.14, 0.54);
            turn = 0.32 * gx;
            tilt = 0.12 * b.side;
            mode = 6.;
            squash = -0.041 * beat(t, 0.03, 0.16, 0.48);
        }
        Trip => {
            // Catch a toe, tip over the planted shoe, rebound once, then
            // stay sprawled for a beat before pushing off the floor.
            let fall = ease(t, 0.018, 0.356) * (1. - ease(t, 1.08, 1.62));
            pitch = PRONE_PITCH * fall + 0.075 * beat(t, 0.27, 0.36, 0.45)
                - 0.068 * beat(t, 0.36, 0.46, 0.62);
            lift = 0.054 * beat(t, 0.09, 0.222, 0.35) + 0.036 * beat(t, 0.35, 0.46, 0.57);
            turn = -b.side * 0.35 * fall;
            roll = 0.12 * b.side * beat(t, 0.03, 0.21, 0.37);
            squash = -0.042 * beat(t, 0.09, 0.23, 0.31) + 0.114 * beat(t, 0.28, 0.36, 0.49);
            mode = if t < 0.27 {
                6.
            } else if t < 0.7 {
                7.
            } else {
                2.
            };
            nod = -0.15 * beat(t, 0.53, 0.84, 1.25);
        }
        Bump => {
            // A short stop against the glass, then a single backwards arc.
            // The feet come forward before the seat takes the impact.
            let recoil = beat(t, 0.06, 0.24, 0.50);
            let air = ((t - 0.09) / (BUMP_SEAT - 0.09)).clamp(0., 1.);
            lift = 0.114 * 4. * air * (1. - air);
            roll = b.side * (0.26 * recoil - 0.07 * (1. - ease(t, 0.04, 0.14)));
            for (arm, side) in [("UpperArm.L", 1.), ("UpperArm.R", -1.)] {
                r.turn(&mut p, r.id(arm), z(side * 0.43 * recoil));
            }
            let land = beat(t, 0.39, 0.51, 0.66);
            squash = 0.128 * land - 0.028 * beat(t, 0.55, 0.67, 0.83);
            nod = 0.16 * recoil + 0.15 * land - 0.08 * beat(t, 0.53, 0.74, 1.03);
            tilt = b.side * (0.095 * beat(t, 0.53, 0.92, 1.37) - 0.10 * beat(t, 1.25, 1.65, 2.16));
            turn = b.side * 0.21 * beat(t, 1., 1.54, 2.15);
            blush = 0.65 * (1. - ease(t, 1.55, 2.22));
            mode = if t < 0.56 {
                7.
            } else if t < 1.04 {
                6.
            } else {
                0.
            };
            // The sitting clip has its own blink. Keep this double take distinct.
            if t < crate::brain::BUMP_TIME {
                p.keys[..2].fill(0.);
                blink = beat(t, 1.04, 1.15, 1.25).max(beat(t, 1.37, 1.47, 1.60));
            }
        }
        Tiptoe => {
            nod = 0.20 - 0.51 * overhead(b);
            pitch = 0.11 - 0.32 * overhead(b);
            squash = -0.03 - 0.026 * beat(t, 0., 0.20, 0.38) - 0.023 * beat(t, 0.28, 0.43, 0.58);
            reach = 0.99;
        }
        Leap => {
            let u = t % 0.95;
            // Bend the knees for takeoff without first dropping both hands.
            reach = (1. - 0.125 * beat(u, 0., 0.12, 0.24)) * (1. - ease(u, 0.71, 0.94));
            nod = 0.20 - 0.51 * overhead(b);
            pitch = (0.11 - 0.32 * overhead(b)) * reach;
            squash = 0.09 * beat(u, 0., 0.12, 0.21) - 0.055 * beat(u, 0.16, 0.32, 0.54)
                + 0.093 * beat(u, 0.82, 0.89, 0.95);
            if b.manual {
                lift = 0.78 * beat(u, 0.16, 0.525, 0.89);
            }
            if b.efforts > 1 {
                mode = 7.;
            }
        }
        Hold | Hang | Drop => {
            reach = if act == Hang { 1. } else { 0. };
            roll = 0.024 * oscillate(1.29) * (1. - ease(b.spin.velocity.length(), 0.5, 2.));
            tilt = -0.12 * roll;
            nod = if act == Hang {
                0.14 - 0.45 * overhead(b)
            } else {
                -0.16
            };
            pitch = (0.11 - 0.36 * overhead(b)) * reach;
            mode = if b.mood.irritation > 0.65 {
                3.
            } else if act == Hang {
                1.
            } else {
                6.
            };
            squash = -0.025 - 0.023 * b.sway.abs();
            if b.manual {
                lift = 0.89;
            }
            // Alternate knee bends leave the skirt attachment ring undisturbed.
            for (joint, side) in [("Shin.L", 1.), ("Shin.R", -1.)] {
                let index = usize::from(side < 0.);
                if b.hold.is_some_and(|h| {
                    h.part == crate::rig::BOOTS[index] || h.part == crate::rig::LEGS[index]
                }) {
                    continue;
                }
                r.turn(
                    &mut p,
                    r.id(joint),
                    x(0.19 + 0.22 * side * oscillate(KICK_HZ)),
                );
            }
            if act != Hang {
                for (joint, side) in [("UpperArm.L", 1.), ("UpperArm.R", -1.)] {
                    r.turn(
                        &mut p,
                        r.id(joint),
                        z(-side * (0.24 + 0.12 * side * oscillate(1.9))),
                    );
                }
            }
            if act == Drop && !b.manual {
                if let Some(hit) = b.rebound {
                    let age = t - hit.at;
                    if (0. ..0.12).contains(&age) {
                        mode = 7.;
                    }
                    roll += hit.side * 0.095 * (1. - ease(age, 0., 0.23));
                }
                // Bring the boots forward on descent, before floor contact.
                let tuck = 1. - ease(b.time_to_floor(), 0.03, 0.26);
                p.blend(&r.sample("Sit", 0.), 0.94 * tuck);
                pitch -= 0.12 * tuck;
                nod += 0.09 * tuck;
            }
        }
        Pant => {
            let breath = oscillate(1.6);
            nod = 0.037 * breath;
            tilt = 0.12 * b.side;
            mode = 6.;
            blush = 0.94;
            squash = 0.031 * (1. + breath);
            p.keys[2] = 0.45 + 0.33 * breath;
        }
        Poke => {
            let a = beat(t, 0., 0.12, 0.47);
            tilt = 0.12 * b.side * a;
            roll = 0.059 * b.side * a;
            mode = if t < 0.22 {
                7.
            } else if b.mood.irritation > 0.31 {
                2.
            } else {
                6.
            };
            squash = 0.041 * a;
        }
        Pat => {
            tilt = 0.09 * b.side + 0.055 * oscillate(1.18);
            nod = -0.079;
            mode = 1.;
            blush = 1.;
            squash = 0.021 * (1. + oscillate(1.18));
        }
        Delight => {
            let u = t % 1.22;
            mode = if u < 0.85 { 1. } else { 0. };
            blush = 0.91;
            tilt = 0.11 * oscillate(0.82);
            squash = 0.06 * beat(u, 0., 0.09, 0.29) - 0.05 * beat(u, 0.14, 0.3, 0.54)
                + 0.026 * beat(u, 0.46, 0.61, 0.82);
            if !b.seated {
                lift = 0.067 * beat(u, 0.18, 0.35, 0.55);
            }
        }
        Press => {
            let w = b.compression();
            squash = 0.128 * w;
            mode = if !b.seated || w > 0.72 { 7. } else { 1. };
            blush = 0.62;
            if !b.seated {
                p.blend(&r.sample("Jump", 0.207), w * 0.68);
                nod = 0.10 * w;
                let buckle = ease(t, PRESS_TIME - 0.16, PRESS_TIME + 0.04);
                p.blend(&r.sample("Sit", 0.), buckle);
                pitch = -0.12 * buckle;
            }
        }
        Brush | Fix => {
            let up = if act == Brush {
                if b.manual { 1. } else { b.fringe }
            } else {
                let dir = if b.fringe < 0. { -1. } else { 1. };
                dir * (0.98 + 0.02 * oscillate(2.6)) * (1. - ease(t, 1.04, 1.26))
            };
            p.brush(up);
            nod = -0.067 * up.abs();
            mode = if act == Brush && t < 0.47 { 6. } else { 3. };
            blush = 0.8;
            if act == Fix {
                // One unsuccessful swat, a held look, then a bounce that flips the bang down.
                let swat = beat(t, 0.04, 0.29, 0.56);
                tilt = 0.12 * swat;
                let bounce = if b.seated { 0.05 } else { 0.38 };
                lift = bounce * beat(t, 0.80, 1.03, 1.26);
                squash = 0.067 * beat(t, 0.61, 0.76, 0.84) + 0.087 * beat(t, 1.22, 1.31, 1.47);
                if (0.81..1.31).contains(&t) {
                    mode = 7.;
                }
            }
        }
        Land => {
            let impact = if b.hard_landing { 1.18 } else { 1. };
            let hit = beat(t, -0.07, 0.11, 0.26);
            let bounce = beat(t, 0.15, 0.28, 0.42);
            let settle = beat(t, 0.34, 0.44, 0.64);
            squash = impact * (0.15 * hit - 0.036 * bounce + 0.032 * settle);
            lift = 0.037 * impact * bounce;
            pitch = -0.14 * hit + 0.045 * bounce;
            nod = 0.16 * beat(t, 0.04, 0.19, 0.37) - 0.052 * settle;
            blush = 0.55 * (1. - ease(t, 0.23, 0.78));
            mode = if t < 0.27 {
                7.
            } else if b.hard_landing && !b.dizzy_drop {
                blush = 0.92;
                3.
            } else if b.hard_landing {
                2.
            } else {
                0.
            };
        }
        Stamp => {
            mode = 3.;
            blush = 1.;
            let v = oscillate(STAMP_HZ);
            roll = 0.091 * v;
            tilt = -0.10 * v;
            squash = 0.053 * (v * v);
        }
        Sulk => {
            let recovery = b.fringe_recovery();
            mode = if recovery > 0.72 {
                blink = blink.max(beat(recovery, 0.73, 0.85, 0.97));
                0.
            } else if recovery > 0.32 || t >= 1.5 {
                4.
            } else {
                2.
            };
            tilt = -0.104 * b.side * (1. - 0.62 * recovery);
            turn = -0.53 * b.side * beat(t, 1.32, 1.95, 2.66) * (1. - recovery);
            blush = 0.82 - 0.22 * recovery;
            squash = 0.06 * beat(t, 0.06, 0.38, 0.75) * (1. - recovery);
            nod = -0.035 * recovery;
        }
        Cry => {
            let tremble = oscillate(2.15);
            let left = if b.manual {
                f32::INFINITY
            } else {
                CRY_TIME - t
            };
            let feeling = ease(t, 0., 0.54) * ease(left, DT, 0.62);
            // Blink on the turn back to the viewer. The blush precedes the
            // pooled tears and lingers through a second, slower blink.
            blink = beat(t, 0.29, 0.45, 0.62).max(beat(left, 0.02, 0.25, 0.44));
            tears = ease(t, 0.35, 0.98) * ease(left, 0.19, 0.61) * (0.91 + 0.09 * tremble);
            mode = 9.;
            tilt = 0.026 * tremble * feeling;
            nod = (-0.068 - 0.012 * tremble) * feeling;
            turn = 0.08 * b.look.x;
            blush = 0.70 * feeling;
            squash = 0.011 * (1. + tremble) * feeling;
        }
        Dance => {
            let spin = beat(t, 0.05, 0.65, 1.30);
            let sway_w = ease(t, 1.15, 1.45) * (1. - ease(t, 2.85, 3.18));
            let groove = (TAU * 2.1 * (t - 1.15)).sin();
            let mini_hop = beat(t, 1.95, 2.20, 2.48);
            lift = 0.06 * spin + 0.19 * mini_hop;
            roll = 0.085 * groove * sway_w + 0.04 * b.side * spin;
            tilt = -0.11 * groove * sway_w + 0.09 * b.side * spin;
            nod = -0.06 * (groove.abs() * sway_w + spin);
            squash = -0.045 * spin + 0.055 * (groove * groove) * sway_w
                + 0.08 * beat(t, 2.42, 2.52, 2.66);
            mode = if t < 2.85 { 1. } else { 0. };
            blush = 0.85;
        }
        Cheer => {
            let u = t % 0.84;
            lift = 0.34 * beat(u, 0.16, 0.42, 0.68);
            squash = 0.09 * beat(u, 0.02, 0.14, 0.24) - 0.065 * beat(u, 0.18, 0.38, 0.54)
                + 0.095 * beat(u, 0.64, 0.73, 0.83);
            tilt = 0.11 * oscillate(1.2);
            roll = 0.045 * oscillate(1.2);
            nod = -0.09 * beat(u, 0.16, 0.42, 0.68);
            mode = 1.;
            blush = 0.92;
        }
        Shy => {
            let hide = ease(t, 0.12, 0.42) * (1. - ease(t, 2.05, 2.52));
            let wiggle = oscillate(2.2);
            roll = 0.038 * wiggle * hide;
            tilt = 0.12 * oscillate(1.45) * hide;
            nod = 0.08 * hide - 0.05 * ease(t, 1.85, 2.35);
            turn = -0.18 * b.side * hide + 0.18 * gx * (1. - hide);
            squash = if b.seated { 0. } else { 0.024 * hide };
            blush = 1.0;
            mode = if t < 1.82 { 7. } else { 1. };
        }
        Salute => {
            let salute = ease(t, 0.08, 0.30) * (1. - ease(t, 1.05, 1.32));
            let wave = ease(t, 1.15, 1.40) * (1. - ease(t, 2.05, 2.35));
            turn = 0.34 * gx;
            nod = -0.18 * gy - 0.04 * salute + 0.05 * beat(t, 0.10, 0.28, 0.55);
            tilt = -b.side * 0.09 * salute + b.side * 0.09 * wave;
            roll = b.side * 0.032 * (salute + wave);
            squash = -0.032 * salute - 0.018 * beat(t, 1.25, 1.55, 1.90);
            blush = 0.65;
            mode = if t > 0.22 && t < 2.15 { 1. } else { 0. };
        }
        Peek => {
            let hide = ease(t, 0.08, 0.36) * (1. - ease(t, 1.12, 1.48));
            let pop = beat(t, 1.25, 1.58, 2.25);
            turn = -0.22 * b.side * hide + 0.34 * gx * (1. - 0.5 * hide);
            nod = 0.08 * hide - 0.14 * gy * (1. - hide) - 0.06 * pop;
            tilt = -b.side * 0.14 * hide + b.side * 0.18 * pop;
            roll = -b.side * 0.045 * hide + b.side * 0.035 * pop;
            squash = 0.048 * hide - 0.032 * pop;
            blush = 0.35 + 0.45 * pop;
            mode = if t >= 1.45 && t < 2.15 { 1. } else { 0. };
            if t >= 1.38 && t < 1.88 {
                blink = blink.max(beat(t, 1.40, 1.60, 1.85));
            }
        }
        Stretch => {
            let up = ease(t, 0.18, 0.82) * (1. - ease(t, 1.85, 2.48));
            let sway = oscillate(1.35) * up;
            nod = -0.18 * up + 0.09 * beat(t, 1.95, 2.28, 2.65);
            tilt = 0.11 * sway;
            roll = 0.042 * sway;
            squash = -0.055 * up + 0.038 * beat(t, 1.95, 2.30, 2.68);
            blush = 0.25 * up;
            p.keys[2] = 0.45 * up;
            mode = if t >= 0.45 && t < 1.95 {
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
            turn = 0.36 * gx;
            nod = -0.15 * gy + 0.08 * active + 0.035 * bob;
            tilt = b.side * 0.16 * active + 0.05 * bob;
            roll = b.side * 0.036 * active;
            squash = 0.024 * active - 0.014 * bob.abs();
            blush = 0.55 * active;
            mode = if t > 0.16 && t < 2.02 { 1. } else { 0. };
        }
        Twirl => {
            let prep = beat(t, 0.02, 0.18, 0.34);
            let spin = ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56));
            let wobble = beat(t, 1.48, 1.82, 2.24);
            let sway = (TAU * 3.1 * t).sin() * wobble;
            lift = 0.065 * spin;
            squash = 0.055 * prep - 0.042 * spin + 0.025 * wobble;
            roll = b.side * 0.075 * spin + 0.052 * sway;
            tilt = -b.side * 0.10 * spin + 0.14 * sway;
            nod = 0.06 * prep - 0.05 * spin + 0.04 * wobble;
            turn = 0.22 * gx * (1. - spin);
            blush = 0.45 + 0.35 * wobble;
            mode = if t >= 1.52 && t < 1.98 {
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
            headpiece_spin = b.side * turns * TAU * ease(t, 0.18, 2.18);
            headpiece_lift = 0.40 * hover + 0.026 * bob + 0.035 * land;
            lift = 0.034 * beat(t, 0.14, 0.30, 0.54);
            squash = 0.048 * prep - 0.028 * beat(t, 0.20, 0.38, 0.62) + 0.036 * land;
            nod = -0.17 * hover + 0.05 * prep + 0.06 * land;
            tilt = b.side * 0.09 * active + 0.04 * bob;
            roll = b.side * 0.032 * active;
            turn = 0.28 * gx;
            blush = 0.50 * active + 0.25 * land;
            mode = if t >= 0.22 && t < 2.25 { 1. } else { 0. };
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
            nod = -0.13 * blow + 0.04 * beat(t, 2.15, 2.38, 2.65);
            tilt = b.side * 0.06 * puff1 - b.side * 0.07 * puff2;
            roll = b.side * 0.022 * (puff1 - puff2);
            turn = 0.24 * gx;
            squash = -0.024 * blow + 0.02 * beat(t, 2.10, 2.32, 2.55);
            blush = 0.35 + 0.35 * blow;
            mode = if t >= 0.14 && t < 2.10 {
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
            turn = 0.32 * gx;
            nod = -0.14 * gy + 0.05 * beat(t, 0.14, 0.34, 0.65);
            tilt = b.side * 0.17 * w;
            roll = b.side * 0.036 * w;
            squash = 0.025 * beat(t, 0.10, 0.28, 0.55) - 0.02 * w;
            blush = 0.85 * w;
            mode = 10.;
        }
        Hula => {
            let env = ease(t, 0.16, 0.48) * (1. - ease(t, 3.72, 4.15));
            let dir = b.side * (1. - 2. * ease(t, 1.85, 2.35));
            let hip = (TAU * 1.15 * t).sin();
            for (thigh, shin, side) in [("Thigh.L", "Shin.L", 1.), ("Thigh.R", "Shin.R", -1.)] {
                let bend = (0.5 - 0.5 * side * hip) * env;
                r.turn(&mut p, r.id(thigh), x(-0.11 * bend));
                r.turn(&mut p, r.id(shin), x(0.24 * bend));
            }
            roll = 0.115 * hip * env;
            tilt = -0.155 * hip * env + 0.095 * dir * env;
            nod = -0.04 * (1. - hip * hip) * env;
            turn = 0.24 * dir * env + 0.14 * gx;
            squash = 0.068 * (hip * hip) * env;
            lift = 0.018 * (1. - hip * hip) * env;
            blush = 0.78 * env;
            mode = if t >= 0.75 && t < 3.85 { 1. } else { 0. };
        }
    }
    if b.dizzy() {
        let mut wobble = ease(b.spin.dizzy, 0., 0.77) * (dizzy_phase(b) * 2.).sin();
        if act == Land {
            // Let the body settle with the last bounce while the eyes still spin.
            wobble *= 1. - ease(t, 0.15, 0.64);
        }
        tilt += 0.12 * wobble;
        roll += 0.044 * wobble;
        mode = 8.;
        blush = 0.78;
    }
    if mode == 0. || mode == 9. || mode == 11. {
        for w in &mut p.keys[..2] {
            *w = w.max(blink);
        }
    } else if mode != 10. {
        p.keys[0] = 0.;
        p.keys[1] = 0.;
    }
    // Let the thighs unfold toward the floor as she tips face down.
    if pitch > 0.5 {
        for leg in ["Thigh.L", "Thigh.R"] {
            r.turn(&mut p, r.id(leg), x(-0.155 * ease(pitch, 0.5, PRONE_PITCH)));
        }
    }
    relaxed_arms(r, &mut p, b, suspension + b.spin.angle - b.sway + roll);
    r.turn(&mut p, r.id("Head"), y(turn) * z(tilt) * x(nod));
    if pitch.abs() > 0.55 {
        recline_hair(r, &mut p, pitch);
    }
    // The dizzy print turns once in about 28 drawings. Its phase is
    // sampled with the pose, independently of fast turns of the whole doll.
    let eye = if mode == 8. { dizzy_phase(b) } else { gx };
    let expression = if act == Cry { tears } else { p.keys[2] };
    Acting {
        face: [mode, eye, blush, expression],
        pose: p,
        roll,
        pitch,
        squash,
        height: lift,
        reach,
        headpiece_spin,
        headpiece_lift,
    }
}

// Spread the tails beside the head as the plush rolls onto the floor. Each
// link retains its length, leaving a spring residual for the tips to settle.
fn recline_hair(r: &Rig, p: &mut Pose, pitch: f32) {
    let base = r.globals(p);
    let weight = ease(pitch.abs(), 0.55, 1.26);
    let prone = pitch > 0.;
    for (suffix, side) in [("L", 1.), ("R", -1.)] {
        let mut parent = Quat::IDENTITY;
        for (j, span) in [0.72, 0.93, 1.0, 0.95].into_iter().enumerate() {
            let id = r.id(&format!("Tail.0{}.{suffix}", j + 1));
            let direction = parent * base[id].transform_vector3(Vec3::Y).normalize();
            let down = if prone {
                [0.04, 0.46, 0.47, 0.22]
            } else {
                [-0.13, -0.04, 0.17, 0.25]
            };
            let out = if prone {
                span
            } else {
                [0.78, 0.59, 0.40, 0.22][j]
            };
            let goal = Vec3::new(out * side, -0.59, down[j]).normalize();
            let delta = Quat::IDENTITY.slerp(Quat::from_rotation_arc(direction, goal), weight);
            r.turn(p, id, delta);
            parent = delta * parent;
        }
    }
}

// The imported cycles all hold both hands together. Aim each segment in
// character space, with a swept elbow and a delayed wrist for a padded sleeve.
fn relaxed_arms(r: &Rig, p: &mut Pose, b: &Brain, roll: f32) {
    let run = matches!(b.act, Chase | Run | Skip);
    let seated = p.keys[5];
    let a = TAU * stride_cycles(b);
    let g = r.globals(p);
    for (suffix, side) in [("L", 1.), ("R", -1.)] {
        let (u, f, h) = (
            r.id(&format!("UpperArm.{suffix}")),
            r.id(&format!("Forearm.{suffix}")),
            r.id(&format!("Hand.{suffix}")),
        );
        let swing = if b.act.travels() {
            -side * (a - 0.08).cos() * if run { 0.134 } else { 0.075 }
        } else {
            0.012 * (b.clock * 3.1 + side).sin()
        };
        let spread = match b.act {
            Skip | Dance | Cheer | Twirl | Hula => 0.089,
            Stamp => 0.035,
            Hold => 0.02,
            Pat | Delight | Salute | Beckon | Propeller => 0.028,
            _ => 0.,
        };
        // Raise one sleeve from the side. The wrist lags the shoulder
        // on the way up, waves twice, then trails it on the way down.
        let t = b.t;
        let waving = matches!(b.act, Wave | Salute | Beckon) && side == b.side;
        let (raise, flick) = match b.act {
            Wave if waving => (
                ease(t, 0.14, 0.54) * (1. - ease(t, 1.88, 2.38)),
                ((t - 0.47) * TAU * 1.67).sin(),
            ),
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
            Fix if side > 0. => (beat(t, 0.04, 0.29, 0.56), -0.88),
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
        let wrist = if b.act == Wave && waving {
            ease(t, 0.215, 0.59) * (1. - ease(t, 1.95, 2.32))
        } else {
            raise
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
            Hop => beat(t % 1.25, 0.2, 0.56, 1.0),
            Trip => beat(t, 0., 0.31, 0.69),
            Cheer => beat(t % 0.84, 0.14, 0.42, 0.70) * 0.85,
            Dance => beat(t, 1.95, 2.20, 2.48) * 0.75 + beat(t, 0.05, 0.65, 1.30) * 0.35,
            Stretch => ease(t, 0.18, 0.82) * (1. - ease(t, 1.85, 2.48)) * 0.65,
            Twirl => ease(t, 0.24, 0.52) * (1. - ease(t, 1.28, 1.56)) * 0.70,
            _ => 0.,
        };
        // Pull the captured sleeve away from the dress. Leave the other
        // shoulder loose and keep the elbow slightly bent.
        let held = b.hold.is_some_and(|hit| {
            hit.part == crate::rig::SLEEVES[usize::from(side < 0.)]
                || (hit.part == crate::rig::SKIN && hit.bind_position(r).x * side > 0.10)
        });
        // During a manual pickup the unpinned sleeve falls to the low
        // side. An upside-down doll spreads both arms along its cheeks.
        let drape = if matches!(b.act, Hold | Drop) && !held {
            let falling = (-roll.sin() * side).max(0.);
            (falling * 0.78 + (-roll.cos()).max(0.) * 0.84).min(1.)
        } else {
            0.
        };
        let old_upper = (g[f].w_axis - g[u].w_axis).truncate().normalize();
        let old_fore = (g[h].w_axis - g[f].w_axis).truncate().normalize();
        let to = Vec3::new(
            side * (0.083 + spread),
            -0.164 + 0.081 * seated + spread * 0.77,
            0.083 + swing * 1.1 + 0.059 * seated,
        )
        .normalize();
        let to = if held {
            Vec3::new(0.16 * side, -0.047, 0.075).normalize()
        } else {
            to.lerp(Vec3::new(0.92 * side, -0.11, 0.38), drape)
                .normalize()
        };
        let to = to
            .lerp(Vec3::new(0.90 * side, -0.036, 0.43), air)
            .normalize();
        let to = to
            .lerp(Vec3::new(side * 0.83, -0.22 + 0.09 * flick, 0.53), raise)
            .normalize();
        let to = to
            .lerp(Vec3::new(side * 0.62, -0.22, 0.75), shy)
            .normalize();
        let hula_upper = Vec3::new(side * 0.22, -0.20 + 0.11 * hula_w1, 0.95)
            .lerp(Vec3::new(side * 0.90, -0.10 + 0.13 * hula_w1, 0.42), hula_same);
        let to = to.lerp(hula_upper, hula).normalize();
        let elbow = Quat::from_rotation_arc(old_upper, to);
        let to = Vec3::new(
            side * (0.041 - 0.055 * seated + spread),
            -0.126 + 0.124 * seated + spread * 0.5,
            0.051
                + swing * 0.92
                + 0.092 * seated
                + if run {
                    0.031
                } else if b.act == Lie {
                    0.036
                } else {
                    0.
                },
        )
        .normalize();
        let to = if held {
            Vec3::new(0.17 * side, 0.015, 0.077).normalize()
        } else {
            to.lerp(Vec3::new(0.87 * side, -0.35 * roll.cos(), 0.46), drape)
                .normalize()
        };
        let to = to.lerp(Vec3::new(0.85 * side, 0.25, 0.42), air).normalize();
        let goal = Vec3::new(side * (0.58 + 0.47 * flick), 0.81 - 0.20 * flick, 0.34);
        let to = if r.outfit == Outfit::Sheep && wrist > 0. && wrist < 1. {
            // A nearly opposite pair of directions snaps through the middle
            // of a linear blend. Swing the wrist along the arc instead.
            Quat::IDENTITY.slerp(Quat::from_rotation_arc(to, goal.normalize()), wrist) * to
        } else {
            to.lerp(goal, wrist).normalize()
        };
        let to = to
            .lerp(Vec3::new(side * 0.18, 0.18, 0.96), shy)
            .normalize();
        let hula_fore = Vec3::new(-side * 0.76, -0.02 + 0.22 * hula_w2, 0.64)
            .lerp(Vec3::new(side * 0.92, 0.02 + 0.24 * hula_w2, 0.36), hula_same);
        let to = to.lerp(hula_fore, hula).normalize();
        let fore = Quat::from_rotation_arc(elbow * old_fore, to);
        // Give the inner seam of the padded sleeve clearance at the waist.
        // As the chin turns across a raised cuff, roll the neck back a
        // little and keep the elbow wide of the turning hair.
        let clearance = if waving { b.look.x.abs() * raise } else { 0. };
        if clearance > 0. {
            let head = r.id("Head");
            p.nodes[head].p -= g[r.parent[head].unwrap()]
                .inverse()
                .transform_vector3(Vec3::Z * (0.082 * clearance));
        }
        // The short wool sleeves need less clearance than the flared cuffs.
        let (lift, clearance) = if r.outfit == Outfit::Sheep {
            (0.22 * raise, 0.15 * clearance)
        } else {
            (raise, clearance)
        };
        let pad = 0.006
            + 0.019 * seated
            + 0.007 * swing.abs() / 0.13
            + 0.062 * lift
            + 0.046 * clearance
            + 0.085 * shy
            + 0.065 * hula;
        p.nodes[u].p += g[r.parent[u].unwrap()]
            .inverse()
            .transform_vector3(Vec3::new(
                pad * side,
                0.017 * lift,
                0.097 * lift
                    + 0.031 * clearance
                    + 0.145 * shy
                    + (0.105 + 0.075 * (1. - hula_same)) * hula,
            ));
        r.turn(p, u, elbow);
        r.turn(p, f, fore);
    }
}
