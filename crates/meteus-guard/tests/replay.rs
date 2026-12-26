//! Replays of a small client model against the guard.
//!
//! `Client` is a second, independent implementation of the vanilla player tick, written for
//! these tests and sharing no code with the predictor. `Net` connects several of them to one
//! guard the way an instance does: server ticks with a ping at the end, packets that arrive
//! late but in order, clients that freeze and catch up. Everything is seeded.

use mc_data::blocks::{BlockState, BlockTable};
use mc_proto::ProtocolVersion as V;
use mc_types::{BlockPos, mth};
use mc_world::chunk::{Dimension, World};
use meteus_guard::MeteusGuard;
use meteus_sim::guard::{AttackContext, Guard, GuardAlert, MoveContext, Verdict};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::OnceLock;
use uuid::Uuid;

type P3 = [f64; 3];
type Bx = [f64; 6];

fn table() -> &'static BlockTable {
    static TABLE: OnceLock<BlockTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        BlockTable::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")).expect("block table")
    })
}

/// xorshift64*.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.f() * (hi - lo)
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Effects {
    speed: Option<u8>,
    slowness: Option<u8>,
    jump: Option<u8>,
    slow_fall: bool,
    levitation: Option<u8>,
    /// `ticksFrozen` in steps of 28.
    frost: i32,
}

impl Effects {
    fn move_speed(&self) -> f64 {
        (0.1 + f64::from(-0.05_f32 * (self.frost as f32 / 140.0)))
            * (1.0 + self.speed.map_or(0.0, |a| 0.2 * (a as f64 + 1.0)))
            * (1.0 - self.slowness.map_or(0.0, |a| 0.15 * (a as f64 + 1.0)))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Keys {
    f: i32,
    s: i32,
    jump: bool,
    shift: bool,
    sprint: bool,
}

impl Keys {
    fn flags(&self) -> u8 {
        u8::from(self.f > 0)
            | u8::from(self.f < 0) << 1
            | u8::from(self.s > 0) << 2
            | u8::from(self.s < 0) << 3
            | u8::from(self.jump) << 4
            | u8::from(self.shift) << 5
            | u8::from(self.sprint) << 6
    }
}

#[derive(Clone, Debug)]
enum ToClient {
    Motion(P3),
    Impulse(P3),
    Ping(i32),
    Teleport(i32, P3),
    Effects(Effects),
    Block(BlockPos, BlockState),
    Others(Vec<(usize, P3)>),
    Rocket(bool),
}

#[derive(Clone, Debug)]
enum ToServer {
    Pong(i32),
    Confirm(i32),
    Input(u8),
    Shift(bool),
    Sprint(bool),
    Use(bool),
    Glide,
    Attack(usize, P3),
    Move {
        pos: Option<P3>,
        yaw: f32,
        pitch: f32,
        ground: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Cheat {
    #[default]
    None,
    /// Horizontal input speed multiplier.
    Speed(f64),
    Fly,
    AirJump,
    NoKnockback,
    NoSlow,
    Phase,
    Step,
    NoFall,
    Jesus,
    /// Freezes without getting slower.
    Warm,
}

struct Client {
    v: V,
    world: World,
    pos: P3,
    vel: P3,
    yaw: f32,
    pitch: f32,
    ground: bool,
    hcoll: bool,
    fall: f64,
    keys: Keys,
    prev_shift: bool,
    height: f64,
    sprinting: bool,
    /// `getSpeed()`: copied from the attribute after each tick.
    speed: f64,
    delay: i32,
    using: bool,
    effects: Effects,
    stuck: Option<P3>,
    gliding: bool,
    rocket: bool,
    sent: (Keys, bool, P3, f32, f32, bool, i32),
    /// Other players as shown: (index, shown, target, steps).
    others: Vec<(usize, P3, P3, i32)>,
    push: bool,
    cheat: Cheat,
}

fn boxes(world: &World, area: Bx) -> Vec<(Bx, [i32; 3])> {
    let t = table();
    let mut out = Vec::new();
    for x in area[0].floor() as i32 - 1..=area[3].floor() as i32 + 1 {
        for y in area[1].floor() as i32 - 2..=area[4].floor() as i32 + 1 {
            for z in area[2].floor() as i32 - 1..=area[5].floor() as i32 + 1 {
                let s = world.block(x, y, z);
                let [sx, sz] = t.shape_shift(s, x, z);
                for b in &t.shapes[t.info(s).collision as usize] {
                    let o = [x as f64 + sx, y as f64, z as f64 + sz];
                    out.push((std::array::from_fn(|k| b[k] + o[k % 3]), [x, y, z]));
                }
            }
        }
    }
    out
}

fn bb(p: P3, h: f64) -> Bx {
    let w = 0.6_f32 as f64 / 2.0;
    [p[0] - w, p[1], p[2] - w, p[0] + w, p[1] + h, p[2] + w]
}

fn shift(b: Bx, d: P3) -> Bx {
    std::array::from_fn(|k| b[k] + d[k % 3])
}

fn grow(b: Bx, d: P3) -> Bx {
    std::array::from_fn(|k| b[k] + if k < 3 { d[k].min(0.0) } else { d[k - 3].max(0.0) })
}

fn overlap(a: &Bx, b: &Bx) -> bool {
    (0..3).all(|k| a[k] < b[k + 3] - 1e-7 && a[k + 3] > b[k] + 1e-7)
}

fn collide(list: &[(Bx, [i32; 3])], mut b: Bx, mv: P3) -> P3 {
    let mut out = [0.0; 3];
    let order = if mv[0].abs() < mv[2].abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    for k in order {
        let mut d: f64 = mv[k];
        let others = [(k + 1) % 3, (k + 2) % 3];
        for (s, _) in list {
            if others
                .iter()
                .any(|&o| b[o] >= s[o + 3] - 1e-7 || b[o + 3] <= s[o] + 1e-7)
            {
                continue;
            }
            if d > 0.0 && s[k] >= b[k + 3] - 1e-7 {
                d = d.min(s[k] - b[k + 3]);
            }
            if d < 0.0 && s[k + 3] <= b[k] + 1e-7 {
                d = d.max(s[k + 3] - b[k]);
            }
        }
        if d.abs() < 1e-7 {
            d = 0.0;
        }
        out[k] = d;
        b[k] += d;
        b[k + 3] += d;
    }
    out
}

impl Client {
    fn new(v: V, world: World, pos: P3) -> Self {
        Self {
            v,
            world,
            pos,
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            ground: false,
            hcoll: false,
            fall: 0.0,
            keys: Keys::default(),
            prev_shift: false,
            height: 1.8,
            sprinting: false,
            speed: 0.1,
            delay: 0,
            using: false,
            effects: Effects::default(),
            stuck: None,
            gliding: false,
            rocket: false,
            sent: (Keys::default(), false, pos, 0.0, 0.0, false, 0),
            others: Vec::new(),
            push: true,
            cheat: Cheat::None,
        }
    }

    fn block(&self, x: f64, y: f64, z: f64) -> &'static str {
        let t = table();
        t.block_of(
            self.world
                .block(x.floor() as i32, y.floor() as i32, z.floor() as i32),
        )
        .name
        .as_str()
    }

    /// `getOnPos(offset)` with the supporting block.
    fn below(&self, offset: f64) -> &'static mc_data::blocks::BlockInfo {
        let (mut x, mut z) = (self.pos[0].floor() as i32, self.pos[2].floor() as i32);
        if self.ground {
            let b = bb(self.pos, 0.0);
            let under = [b[0], b[1] - 1e-6, b[2], b[3], b[1], b[5]];
            let mut near = f64::MAX;
            for (s, c) in boxes(&self.world, under) {
                if (0..3).all(|k| under[k] < s[k + 3] && under[k + 3] > s[k]) {
                    let d: f64 = (0..3).map(|k| (c[k] as f64 + 0.5 - self.pos[k]).powi(2)).sum();
                    if d < near {
                        near = d;
                        (x, z) = (c[0], c[2]);
                    }
                }
            }
        }
        let t = table();
        t.block_of(self.world.block(x, (self.pos[1] - offset).floor() as i32, z))
    }

    fn water(&self) -> Option<f64> {
        let t = table();
        let b = bb(self.pos, self.height);
        let mut best: Option<f64> = None;
        for x in (b[0] + 0.001).floor() as i32..=(b[3] - 0.001).floor() as i32 {
            for y in (b[1] + 0.001).floor() as i32..=(b[4] - 0.001).floor() as i32 {
                for z in (b[2] + 0.001).floor() as i32..=(b[5] - 0.001).floor() as i32 {
                    if let Some(f) = t.info(self.world.block(x, y, z)).fluid {
                        let full = t.info(self.world.block(x, y + 1, z)).fluid.is_some();
                        let top = y as f64 + if full { 1.0 } else { f.height as f64 };
                        if top >= b[1] + 0.001 {
                            best = Some(best.unwrap_or(0.0).max(top - b[1] - 0.001));
                        }
                    }
                }
            }
        }
        best
    }

    fn free(&self, b: Bx) -> bool {
        !boxes(&self.world, b).iter().any(|(s, _)| overlap(&b, s))
    }

    fn receive(&mut self, m: ToClient, out: &mut Vec<ToServer>) {
        match m {
            ToClient::Motion(v) if self.cheat != Cheat::NoKnockback => {
                // Packet precision before 1.21.9.
                self.vel = v.map(|c| (c * 8000.0).trunc() / 8000.0);
            }
            ToClient::Impulse(v) if self.cheat != Cheat::NoKnockback => {
                for (own, add) in self.vel.iter_mut().zip(v) {
                    *own += add as f32 as f64;
                }
            }
            ToClient::Motion(_) | ToClient::Impulse(_) => {}
            ToClient::Ping(id) => out.push(ToServer::Pong(id)),
            ToClient::Teleport(id, p) => {
                self.pos = p;
                self.vel = [0.0; 3];
                out.push(ToServer::Confirm(id));
                out.push(ToServer::Move {
                    pos: Some(p),
                    yaw: self.yaw,
                    pitch: self.pitch,
                    ground: false,
                });
            }
            ToClient::Effects(e) => self.effects = e,
            ToClient::Block(p, s) => {
                self.world.set_block(p.x, p.y, p.z, s, table());
            }
            ToClient::Others(list) => {
                for (i, p) in list {
                    match self.others.iter_mut().find(|o| o.0 == i) {
                        Some(o) => {
                            o.2 = p;
                            o.3 = 3;
                        }
                        None => self.others.push((i, p, p, 0)),
                    }
                }
            }
            ToClient::Rocket(r) => self.rocket = r,
        }
    }

    /// `LocalPlayer.tick` with `keys` held.
    fn tick(&mut self, keys: Keys, use_item: bool, attack: bool, out: &mut Vec<ToServer>) {
        let new = self.v >= V::V768;
        // Minecraft.handleKeybinds
        if attack && let Some((i, shown)) = self.aim() {
            out.push(ToServer::Attack(i, shown));
            if self.sprinting {
                self.vel[0] *= 0.6;
                self.vel[2] *= 0.6;
                self.sprinting = false;
            }
        }
        if use_item != self.using {
            self.using = use_item;
            out.push(ToServer::Use(use_item));
        }

        // LocalPlayer.aiStep
        let stands = self.free(bb(self.pos, 1.8));
        let slow = self.prev_shift || (!stands && self.free(bb(self.pos, 1.5)));
        self.keys = keys;
        let slowed_use = self.using && self.cheat != Cheat::NoSlow;
        if !self.sprinting && keys.sprint && keys.f > 0 && !self.using && !slow {
            self.sprinting = true;
        }
        if self.sprinting && (keys.f <= 0 || self.hcoll) {
            self.sprinting = false;
        }
        // moveTowardsClosestSpace
        for (dx, dz) in [(-0.21, 0.21), (-0.21, -0.21), (0.21, -0.21), (0.21, 0.21)] {
            self.unstick(self.pos[0] + dx, self.pos[2] + dz);
        }
        let water = self.water();
        if water.is_some() && keys.shift {
            self.vel[1] -= 0.04_f32 as f64;
        }

        // LivingEntity.aiStep
        if self.v >= V::V770 {
            if self.vel[0].powi(2) + self.vel[2].powi(2) < 9.0e-6 {
                self.vel[0] = 0.0;
                self.vel[2] = 0.0;
            }
        } else {
            for k in [0, 2] {
                if self.vel[k].abs() < 0.003 {
                    self.vel[k] = 0.0;
                }
            }
        }
        if self.vel[1].abs() < 0.003 {
            self.vel[1] = 0.0;
        }
        let (mut s, mut f) = (keys.s as f32 * 0.98, keys.f as f32 * 0.98);
        let mut factor = 1.0_f32;
        if slowed_use {
            factor *= 0.2;
        }
        if slow {
            factor *= 0.3;
        }
        s *= factor;
        f *= factor;
        if self.v >= V::V770 && s != 0.0 && f != 0.0 {
            // modifyInputSpeedForSquareMovement for a diagonal
            let len = (s * s + f * f).sqrt();
            let len2 = (len * 2.0_f32.sqrt()).min(1.0);
            s *= len2 / len;
            f *= len2 / len;
        }
        let yaw = (self.yaw * mth::DEG_TO_RAD) as f64;
        self.delay = (self.delay - 1).max(0);
        if keys.jump {
            let deep = water.unwrap_or(0.0);
            if deep > 0.0 && !(self.ground && deep <= 0.4) {
                self.vel[1] += 0.04_f32 as f64;
            } else if (self.ground || self.cheat == Cheat::AirJump || deep > 0.0 && deep <= 0.4)
                && self.delay == 0
            {
                let feet = table()
                    .block_of(self.world.block(
                        self.pos[0].floor() as i32,
                        self.pos[1].floor() as i32,
                        self.pos[2].floor() as i32,
                    ))
                    .jump_factor;
                let jf = if feet == 1.0 {
                    self.below(0.500001).jump_factor
                } else {
                    feet
                };
                let power = 0.42_f32 * jf + self.effects.jump.map_or(0.0, |a| 0.1 * (a as f32 + 1.0));
                self.vel[1] = if self.v >= V::V767 {
                    self.vel[1].max(power as f64)
                } else {
                    power as f64
                };
                if self.sprinting {
                    self.vel[0] -= (mth::sin(yaw) * 0.2) as f64;
                    self.vel[2] += (mth::cos(yaw) * 0.2) as f64;
                }
                self.delay = 10;
            }
        } else {
            self.delay = 0;
        }
        self.travel(s, f, yaw, water.is_some());
        if self.push {
            self.push_others();
        }
        // Player.aiStep, after the movement
        // `tryAddFrost`: only above a block.
        let mut effects = self.effects;
        if self.block(self.pos[0], self.pos[1] - 0.2, self.pos[2]) == "minecraft:air"
            || self.cheat == Cheat::Warm
        {
            effects.frost = 0;
        }
        self.speed = effects.move_speed() * if self.sprinting { 1.0 + 0.3_f32 as f64 } else { 1.0 };
        for o in &mut self.others {
            if o.3 > 0 {
                for k in 0..3 {
                    o.1[k] += (o.2[k] - o.1[k]) / o.3 as f64;
                }
                o.3 -= 1;
            }
        }
        if self.rocket && self.gliding {
            let look = mth::view_vector(self.yaw, self.pitch);
            for (own, look) in self.vel.iter_mut().zip(look) {
                *own += look * 0.1 + (look * 1.5 - *own) * 0.5;
            }
        }
        self.height = if self.gliding {
            0.6
        } else if keys.shift || !self.free(bb(self.pos, 1.8)) {
            1.5
        } else {
            1.8
        };
        self.prev_shift = keys.shift;

        // Packets
        if new {
            if keys != self.sent.0 {
                out.push(ToServer::Input(keys.flags()));
            }
        } else if keys.shift != self.sent.0.shift {
            out.push(ToServer::Shift(keys.shift));
        }
        self.sent.0 = keys;
        if self.sprinting != self.sent.1 {
            self.sent.1 = self.sprinting;
            out.push(ToServer::Sprint(self.sprinting));
        }
        self.sent.6 += 1;
        let d2: f64 = (0..3).map(|k| (self.pos[k] - self.sent.2[k]).powi(2)).sum();
        let moved = d2 > 2.0e-4_f64.powi(2) || self.sent.6 >= 20;
        let turned = self.yaw != self.sent.3 || self.pitch != self.sent.4;
        let ground = self.ground || self.cheat == Cheat::NoFall;
        if moved || turned || ground != self.sent.5 {
            out.push(ToServer::Move {
                pos: moved.then_some(self.pos),
                yaw: self.yaw,
                pitch: self.pitch,
                ground,
            });
        }
        if moved {
            self.sent.2 = self.pos;
            self.sent.6 = 0;
        }
        (self.sent.3, self.sent.4, self.sent.5) = (self.yaw, self.pitch, ground);
    }

    /// The closest other player within 3 blocks of the eye, where this client shows it.
    fn aim(&self) -> Option<(usize, P3)> {
        let eye = [
            self.pos[0],
            self.pos[1] + if self.height == 1.5 { 1.27 } else { 1.62 },
            self.pos[2],
        ];
        self.others
            .iter()
            .map(|o| (o.0, o.1, bb(o.1, 1.5)))
            .filter(|(_, _, b)| {
                let d: f64 = (0..3)
                    .map(|k| (b[k] - eye[k]).max(0.0).max(eye[k] - b[k + 3]).powi(2))
                    .sum();
                d.sqrt() <= 3.0
            })
            .map(|(i, p, _)| (i, p))
            .next()
    }

    fn unstick(&mut self, x: f64, z: f64) {
        let b = bb(self.pos, self.height);
        let column = |dx: i32, dz: i32| {
            let (cx, cz) = (x.floor() + dx as f64, z.floor() + dz as f64);
            let c = [
                cx + 1e-7,
                b[1] + 1e-7,
                cz + 1e-7,
                cx + 1.0 - 1e-7,
                b[4] - 1e-7,
                cz + 1.0 - 1e-7,
            ];
            boxes(&self.world, c).iter().any(|(s, _)| {
                overlap(s, &c) && s[4] - s[1] == 1.0 && s[3] - s[0] == 1.0 && s[5] - s[2] == 1.0
            })
        };
        if !column(0, 0) {
            return;
        }
        let (fx, fz) = (x - x.floor(), z - z.floor());
        let mut best = (f64::MAX, 0, 0);
        for (dx, dz, d) in [(-1, 0, fx), (1, 0, 1.0 - fx), (0, -1, fz), (0, 1, 1.0 - fz)] {
            if d < best.0 && !column(dx, dz) {
                best = (d, dx, dz);
            }
        }
        if best.1 != 0 {
            self.vel[0] = 0.1 * best.1 as f64;
        } else if best.2 != 0 {
            self.vel[2] = 0.1 * best.2 as f64;
        }
    }

    fn accelerate(&mut self, s: f32, f: f32, yaw: f64, speed: f64) {
        let (mut s, mut f) = (s as f64, f as f64);
        let len = s * s + f * f;
        if len < 1e-7 {
            return;
        }
        if len > 1.0 {
            s /= len.sqrt();
            f /= len.sqrt();
        }
        let mult = if let Cheat::Speed(m) = self.cheat { m } else { 1.0 };
        let (sin, cos) = (mth::sin(yaw) as f64, mth::cos(yaw) as f64);
        self.vel[0] += (s * cos - f * sin) * speed * mult;
        self.vel[2] += (f * cos + s * sin) * speed * mult;
    }

    fn climbing(&self) -> bool {
        self.block(self.pos[0], self.pos[1], self.pos[2]) == "minecraft:ladder"
    }

    fn travel(&mut self, s: f32, f: f32, yaw: f64, water: bool) {
        let gravity = if self.vel[1] <= 0.0 && self.effects.slow_fall {
            0.01
        } else {
            0.08
        };
        if water && self.cheat == Cheat::Jesus {
            self.vel[1] = self.vel[1].max(0.0);
        }
        if water {
            let falling = self.vel[1] <= 0.0;
            let y0 = self.pos[1];
            self.accelerate(s, f, yaw, 0.02_f32 as f64);
            self.do_move();
            if self.hcoll && self.climbing() {
                self.vel[1] = 0.2;
            }
            let drag = if self.sprinting { 0.9_f32 } else { 0.8_f32 } as f64;
            self.vel = [
                self.vel[0] * drag,
                self.vel[1] * 0.8_f32 as f64,
                self.vel[2] * drag,
            ];
            if !self.sprinting {
                let sunk = self.vel[1] - gravity / 16.0;
                self.vel[1] = if falling && (self.vel[1] - 0.005).abs() >= 0.003 && sunk.abs() < 0.003 {
                    -0.003
                } else {
                    sunk
                };
            }
            let ahead = shift(
                bb(self.pos, self.height),
                [
                    self.vel[0],
                    self.vel[1] + 0.6_f32 as f64 - self.pos[1] + y0,
                    self.vel[2],
                ],
            );
            if self.hcoll && self.free(ahead) && !self.wet(ahead) {
                self.vel[1] = 0.3_f32 as f64;
            }
            return self.after_move();
        }
        if self.gliding {
            let (pitch, look) = (
                (self.pitch * mth::DEG_TO_RAD) as f64,
                mth::view_vector(self.yaw, self.pitch),
            );
            let flat = (look[0] * look[0] + look[2] * look[2]).sqrt();
            let speed = (self.vel[0].powi(2) + self.vel[2].powi(2)).sqrt();
            let lift = pitch.cos().powi(2);
            self.vel[1] += gravity * (-1.0 + lift * 0.75);
            if self.vel[1] < 0.0 && flat > 0.0 {
                let d = self.vel[1] * -0.1 * lift;
                self.vel = [
                    self.vel[0] + look[0] * d / flat,
                    self.vel[1] + d,
                    self.vel[2] + look[2] * d / flat,
                ];
            }
            if pitch < 0.0 && flat > 0.0 {
                let d = speed * -(mth::sin(pitch) as f64) * 0.04;
                self.vel = [
                    self.vel[0] - look[0] * d / flat,
                    self.vel[1] + d * 3.2,
                    self.vel[2] - look[2] * d / flat,
                ];
            }
            if flat > 0.0 {
                self.vel[0] += (look[0] / flat * speed - self.vel[0]) * 0.1;
                self.vel[2] += (look[2] / flat * speed - self.vel[2]) * 0.1;
            }
            self.vel = [
                self.vel[0] * 0.99_f32 as f64,
                self.vel[1] * 0.98_f32 as f64,
                self.vel[2] * 0.99_f32 as f64,
            ];
            self.do_move();
            return self.after_move();
        }
        let slip = if self.ground {
            self.below(0.500001).friction
        } else {
            1.0
        };
        let speed = if self.ground {
            self.speed as f32 * (0.21600002_f32 / (slip * slip * slip))
        } else if self.sprinting {
            0.025999999
        } else {
            0.02
        };
        self.accelerate(s, f, yaw, speed as f64);
        if self.climbing() {
            let c = 0.15_f32 as f64;
            self.vel = [
                self.vel[0].clamp(-c, c),
                self.vel[1].max(-c),
                self.vel[2].clamp(-c, c),
            ];
            if self.vel[1] < 0.0 && self.keys.shift {
                self.vel[1] = 0.0;
            }
        }
        self.do_move();
        let mut y = self.vel[1];
        if (self.hcoll || self.keys.jump) && self.climbing() {
            y = 0.2;
        }
        y = match self.effects.levitation {
            Some(a) => y + (0.05 * (a as f64 + 1.0) - y) * 0.2,
            None if self.vel[1] <= 0.0 && self.effects.slow_fall => y - 0.01,
            None => y - 0.08,
        };
        let drag = (slip * 0.91_f32) as f64;
        self.vel = [self.vel[0] * drag, y * 0.98_f32 as f64, self.vel[2] * drag];
        if self.cheat == Cheat::Fly {
            self.vel[1] = 0.0;
        }
        self.after_move();
    }

    fn wet(&self, b: Bx) -> bool {
        let t = table();
        (b[0].floor() as i32..=(b[3].ceil() as i32 - 1)).any(|x| {
            (b[1].floor() as i32..=(b[4].ceil() as i32 - 1)).any(|y| {
                (b[2].floor() as i32..=(b[5].ceil() as i32 - 1))
                    .any(|z| t.info(self.world.block(x, y, z)).fluid.is_some())
            })
        })
    }

    /// `Entity.move`.
    fn do_move(&mut self) {
        let mut mv = self.vel;
        if let Some(m) = self.stuck.take() {
            mv = [mv[0] * m[0], mv[1] * m[1], mv[2] * m[2]];
            self.vel = [0.0; 3];
        }
        let b = bb(self.pos, self.height);
        if self.keys.shift && mv[1] <= 0.0 {
            let falls = |c: &Client, x: f64, z: f64, depth: f64| {
                c.free(if c.v >= V::V767 {
                    [b[0] + x, b[1] - depth - 1e-5, b[2] + z, b[3] + x, b[1], b[5] + z]
                } else {
                    shift(b, [x, -depth, z])
                })
            };
            let step = 0.6_f32 as f64;
            if self.ground || (self.fall < step && !falls(self, 0.0, 0.0, step - self.fall)) {
                let less = |d: f64| {
                    if d.abs() <= 0.05 {
                        0.0
                    } else {
                        d - 0.05 * d.signum()
                    }
                };
                while mv[0] != 0.0 && falls(self, mv[0], 0.0, step) {
                    mv[0] = less(mv[0]);
                }
                while mv[2] != 0.0 && falls(self, 0.0, mv[2], step) {
                    mv[2] = less(mv[2]);
                }
                while mv[0] != 0.0 && mv[2] != 0.0 && falls(self, mv[0], mv[2], step) {
                    mv[0] = less(mv[0]);
                    mv[2] = less(mv[2]);
                }
            }
        }
        let list = boxes(&self.world, grow(b, [mv[0], mv[1].max(0.0) + 1.2, mv[2]]));
        let list = if mv[1] < 0.0 {
            boxes(&self.world, grow(grow(b, [mv[0], mv[1], mv[2]]), [0.0, 1.2, 0.0]))
        } else {
            list
        };
        let mut got = if self.cheat == Cheat::Phase {
            [mv[0], collide(&list, b, [0.0, mv[1], 0.0])[1], mv[2]]
        } else {
            collide(&list, b, mv)
        };
        let max_step = if self.cheat == Cheat::Step {
            1.1
        } else {
            0.6_f32 as f64
        };
        let landed = mv[1] < 0.0 && got[1] != mv[1];
        if (self.ground || landed) && (got[0] != mv[0] || got[2] != mv[2]) {
            let flat = |d: P3| d[0] * d[0] + d[2] * d[2];
            if self.v >= V::V767 {
                let base = if landed { shift(b, [0.0, got[1], 0.0]) } else { b };
                let mut reach = grow(base, [mv[0], max_step, mv[2]]);
                if !landed {
                    reach[1] -= 1.0e-5_f32 as f64;
                }
                let mut heights: Vec<f32> = list
                    .iter()
                    .filter(|(s, _)| overlap(s, &reach))
                    .flat_map(|(s, _)| [s[1], s[4]])
                    .map(|y| (y - base[1]) as f32)
                    .filter(|h| *h >= 0.0 && *h as f64 <= max_step + 1e-6 && *h != got[1] as f32)
                    .collect();
                heights.sort_by(f32::total_cmp);
                for h in heights {
                    let up = collide(&list, base, [mv[0], h as f64, mv[2]]);
                    if flat(up) > flat(got) {
                        got = [up[0], up[1] + base[1] - b[1], up[2]];
                        break;
                    }
                }
            } else {
                let mut up = collide(&list, b, [mv[0], max_step, mv[2]]);
                let lift = collide(&list, grow(b, [mv[0], 0.0, mv[2]]), [0.0, max_step, 0.0]);
                if lift[1] < max_step {
                    let over = collide(&list, shift(b, lift), [mv[0], 0.0, mv[2]]);
                    if flat(over) > flat(up) {
                        up = [over[0], over[1] + lift[1], over[2]];
                    }
                }
                if flat(up) > flat(got) {
                    let down = collide(&list, shift(b, up), [0.0, mv[1] - up[1], 0.0]);
                    got = [up[0], up[1] + down[1], up[2]];
                }
            }
        }
        for (own, moved) in self.pos.iter_mut().zip(got) {
            *own += moved;
        }
        let hit = [0, 2].map(|k| (got[k] - mv[k]).abs() >= 1.0e-5_f32 as f64);
        self.hcoll = hit[0] || hit[1];
        self.ground = got[1] != mv[1] && mv[1] < 0.0;
        self.fall = if self.ground {
            0.0
        } else {
            (self.fall - got[1]).max(0.0)
        };
        if hit[0] {
            self.vel[0] = 0.0;
        }
        if hit[1] {
            self.vel[2] = 0.0;
        }
        if got[1] != mv[1] {
            if self.below(0.2_f32 as f64).name == "minecraft:slime_block" && !self.keys.shift {
                self.vel[1] = self.vel[1].abs();
            } else {
                self.vel[1] = 0.0;
            }
        }
        if self.v < V::V768 {
            self.step_on();
        }
        if !self.gliding {
            let feet = table().block_of(self.world.block(
                self.pos[0].floor() as i32,
                self.pos[1].floor() as i32,
                self.pos[2].floor() as i32,
            ));
            let f = if feet.name == "minecraft:water" || feet.speed_factor != 1.0 {
                feet.speed_factor
            } else {
                self.below(0.500001).speed_factor
            };
            self.vel[0] *= f as f64;
            self.vel[2] *= f as f64;
        }
    }

    fn step_on(&mut self) {
        let y = self.vel[1].abs();
        if self.ground
            && !self.keys.shift
            && y < 0.1
            && self.below(0.2_f32 as f64).name == "minecraft:slime_block"
        {
            self.vel[0] *= 0.4 + y * 0.2;
            self.vel[2] *= 0.4 + y * 0.2;
        }
    }

    fn after_move(&mut self) {
        if self.v >= V::V768 {
            self.step_on();
        }
        let b = bb(self.pos, self.height);
        for x in (b[0] + 1e-5).floor() as i32..=(b[3] - 1e-5).floor() as i32 {
            for y in (b[1] + 1e-5).floor() as i32..=(b[4] - 1e-5).floor() as i32 {
                for z in (b[2] + 1e-5).floor() as i32..=(b[5] - 1e-5).floor() as i32 {
                    if self.block(x as f64, y as f64, z as f64) == "minecraft:cobweb" {
                        self.stuck = Some([0.25, 0.05_f32 as f64, 0.25]);
                    }
                    if self.block(x as f64, y as f64, z as f64) == "minecraft:honey_block" {
                        self.slide([x, y, z]);
                    }
                }
            }
        }
    }

    /// `HoneyBlock.entityInside`.
    fn slide(&mut self, c: [i32; 3]) {
        let fall = self.vel[1] / 0.98_f32 as f64 + 0.08;
        let beside = |k: usize| (c[k] as f64 + 0.5 - self.pos[k]).abs() + 1.0e-7 > 0.4375 + 0.3;
        if self.ground
            || self.pos[1] > c[1] as f64 + 0.9375 - 1.0e-7
            || fall >= -0.08
            || !(beside(0) || beside(2))
        {
            return;
        }
        if fall < -0.13 {
            self.vel[0] *= -0.05 / fall;
            self.vel[2] *= -0.05 / fall;
        }
        self.vel[1] = (-0.05 - 0.08) * 0.98_f32 as f64;
    }

    /// `Entity.push`, once from each side.
    fn push_others(&mut self) {
        let me = bb(self.pos, self.height);
        for o in &self.others {
            if !overlap(&me, &bb(o.1, 1.8)) {
                continue;
            }
            let (dx, dz) = (self.pos[0] - o.1[0], self.pos[2] - o.1[2]);
            let m = dx.abs().max(dz.abs());
            if m < 0.01 {
                continue;
            }
            let root = m.sqrt();
            let e = (1.0 / root).min(1.0) * 0.05_f32 as f64 * 2.0;
            self.vel[0] += dx / root * e;
            self.vel[2] += dz / root * e;
        }
    }
}

/// The server's idea of one player, updated by packets like `Instance::handle_packet`.
struct Server {
    id: Uuid,
    pos: P3,
    yaw: f32,
    pitch: f32,
    ground: bool,
    fall: f64,
    sneaking: bool,
    sprinting: bool,
    using: bool,
    gliding: bool,
    effects: Effects,
    sent_effects: Effects,
    pending_teleport: Option<i32>,
    next_teleport: i32,
    teleported: f64,
}

struct Peer {
    client: Client,
    server: Server,
    down: VecDeque<(f64, ToClient)>,
    up: VecDeque<(f64, ToServer)>,
    rng: Rng,
    /// Base one-way delay and jitter, ms.
    delay: (f64, f64),
    next_tick: f64,
    tick_ms: f64,
    frozen_until: f64,
    keys: Keys,
    keys_left: i32,
    use_item: bool,
    attacks: bool,
    script: Option<fn(i32) -> Keys>,
    ticks: i32,
}

struct Net {
    guard: MeteusGuard,
    world: World,
    peers: Vec<Peer>,
    now: f64,
    ticks: i32,
    next_ping: i32,
    alerts: Vec<(f64, GuardAlert)>,
    setbacks: usize,
    moves: usize,
    /// Time spent in the guard's movement check.
    spent: std::time::Duration,
    hits: (usize, usize),
    rng: Rng,
    /// Random knockback, effects, block changes, teleports and freezes.
    events: bool,
    /// Everyone freezes and thaws again and again.
    cold: bool,
}

impl Net {
    fn new(world: World, seed: u64) -> Self {
        Self {
            guard: MeteusGuard::enforcing(),
            world,
            peers: Vec::new(),
            now: 0.0,
            ticks: 0,
            next_ping: -1,
            alerts: Vec::new(),
            setbacks: 0,
            moves: 0,
            spent: std::time::Duration::ZERO,
            hits: (0, 0),
            rng: Rng::new(seed ^ 0xABCD),
            events: false,
            cold: false,
        }
    }

    fn join(&mut self, v: V, pos: P3, delay: (f64, f64), seed: u64) -> usize {
        let i = self.peers.len();
        let mut rng = Rng::new(seed.wrapping_add(i as u64 * 7919));
        let next_tick = rng.range(0.0, 50.0);
        self.peers.push(Peer {
            client: Client::new(v, self.world.clone(), pos),
            server: Server {
                id: Uuid::from_u128(0x1000 + i as u128),
                pos,
                yaw: 0.0,
                pitch: 0.0,
                ground: true,
                fall: 0.0,
                sneaking: false,
                sprinting: false,
                using: false,
                gliding: false,
                effects: Effects::default(),
                sent_effects: Effects::default(),
                pending_teleport: None,
                next_teleport: 1,
                teleported: 0.0,
            },
            down: VecDeque::new(),
            up: VecDeque::new(),
            rng,
            delay,
            next_tick,
            tick_ms: 50.0,
            frozen_until: 0.0,
            keys: Keys::default(),
            keys_left: 0,
            use_item: false,
            attacks: false,
            script: None,
            ticks: 0,
        });
        self.teleport(i, pos);
        i
    }

    fn send(&mut self, i: usize, m: ToClient) {
        let p = &mut self.peers[i];
        let at = self.now + p.delay.0 + p.rng.f() * p.delay.1;
        let at = p.down.back().map_or(at, |b| at.max(b.0));
        p.down.push_back((at, m));
    }

    fn teleport(&mut self, i: usize, pos: P3) {
        let s = &mut self.peers[i].server;
        s.pos = pos;
        s.fall = 0.0;
        s.teleported = self.now;
        let id = s.next_teleport;
        s.next_teleport += 1;
        s.pending_teleport = Some(id);
        let u = s.id;
        self.send(i, ToClient::Teleport(id, pos));
        self.guard.on_teleport(u, pos, id);
    }

    fn velocity(&mut self, i: usize, v: P3) {
        let id = self.next_ping;
        self.next_ping -= 1;
        self.send(i, ToClient::Motion(v));
        self.send(i, ToClient::Ping(id));
        self.guard.velocity(self.peers[i].server.id, v, Some(id));
    }

    fn impulse(&mut self, i: usize, v: P3) {
        let id = self.next_ping;
        self.next_ping -= 1;
        self.send(i, ToClient::Impulse(v));
        self.send(i, ToClient::Ping(id));
        self.guard.impulse(self.peers[i].server.id, v, [0.0; 3], Some(id));
    }

    fn set_block(&mut self, p: BlockPos, s: BlockState) -> bool {
        let old = self.world.block(p.x, p.y, p.z);
        if !self.world.set_block(p.x, p.y, p.z, s, table()) {
            return false;
        }
        self.guard.block_changed(p, old, s);
        true
    }

    fn server_tick(&mut self) {
        self.ticks += 1;
        let mut changed = Vec::new();
        if self.events {
            for i in 0..self.peers.len() {
                let mut r = self.rng.clone();
                if r.chance(0.01) {
                    let a = r.range(0.0, std::f64::consts::TAU);
                    let h = r.range(0.2, 0.9);
                    self.velocity(i, [a.cos() * h, r.range(0.1, 0.45), a.sin() * h]);
                }
                if r.chance(0.004) {
                    self.impulse(i, [r.range(-0.6, 0.6), r.range(0.2, 0.7), r.range(-0.6, 0.6)]);
                }
                // The guard sees effects when the player moves, so not twice in between.
                if self.ticks % 40 == 0 && r.chance(0.4) && self.peers[i].server.pending_teleport.is_none() {
                    let e = &mut self.peers[i].server.effects;
                    let on = |r: &mut Rng, max: u64| r.chance(0.3).then(|| (r.next() % max) as u8);
                    *e = Effects {
                        speed: on(&mut r, 3),
                        slowness: on(&mut r, 3),
                        jump: on(&mut r, 3),
                        slow_fall: r.chance(0.15),
                        levitation: if r.chance(0.1) { Some(1) } else { None },
                        frost: e.frost,
                    };
                }
                if r.chance(0.003) {
                    let p = [
                        r.range(-10.0, 10.0).floor() + 0.5,
                        66.0,
                        r.range(-10.0, 10.0).floor() + 0.5,
                    ];
                    self.teleport(i, p);
                }
                if r.chance(0.02) {
                    // A block next to or below the player changes.
                    let p = self.peers[i].server.pos;
                    let at = BlockPos::new(
                        (p[0] + r.range(-1.5, 1.5)).floor() as i32,
                        (p[1] + r.range(-1.2, 1.2)).floor() as i32,
                        (p[2] + r.range(-1.5, 1.5)).floor() as i32,
                    );
                    let next = if self.world.block(at.x, at.y, at.z) == BlockState::AIR {
                        block("stone")
                    } else {
                        BlockState::AIR
                    };
                    // The model has no currents, so water stays closed.
                    let near_water = (-1..=1).any(|x| {
                        (-1..=1).any(|y| {
                            (-1..=1).any(|z| {
                                let s = self.world.block(at.x + x, at.y + y, at.z + z);
                                table().info(s).fluid.is_some()
                            })
                        })
                    });
                    if at.y > 60 && !near_water && self.set_block(at, next) {
                        changed.push((at, next));
                    }
                }
                if r.chance(0.002) {
                    self.peers[i].frozen_until = self.now + r.range(100.0, 1500.0);
                }
                self.rng = r;
            }
        }
        if self.cold {
            // 100 ticks of the effect, then warm for as long; steps like `Instance::show_frost`.
            let t = self.ticks % 200;
            let ticks = if t < 100 { t } else { (100 - (t - 100) * 2).max(0) };
            for p in &mut self.peers {
                p.server.effects.frost = ticks / 28 * 28;
            }
        }
        for i in 0..self.peers.len() {
            let s = &mut self.peers[i].server;
            if s.sent_effects != s.effects {
                s.sent_effects = s.effects;
                let e = s.effects;
                self.send(i, ToClient::Effects(e));
            }
            for &(p, s) in &changed {
                self.send(i, ToClient::Block(p, s));
            }
            if self.ticks % 2 == 0 {
                let list = (0..self.peers.len())
                    .filter(|o| *o != i)
                    .map(|o| (o, self.peers[o].server.pos))
                    .collect();
                self.send(i, ToClient::Others(list));
            }
        }
        let id = self.next_ping;
        self.next_ping -= 1;
        self.guard.transactions_sent(id, self.ns());
        for i in 0..self.peers.len() {
            self.send(i, ToClient::Ping(id));
        }
    }

    fn ns(&self) -> u64 {
        ((self.now + 1000.0) * 1.0e6) as u64
    }

    fn client_side(&mut self, i: usize) {
        let now = self.now;
        let p = &mut self.peers[i];
        if now < p.frozen_until {
            return;
        }
        let mut out = Vec::new();
        while p.down.front().is_some_and(|m| m.0 <= now) {
            let m = p.down.pop_front().unwrap().1;
            p.client.receive(m, &mut out);
        }
        let mut burst = 0;
        while p.next_tick <= now {
            p.next_tick += p.tick_ms;
            burst += 1;
            // `DeltaTracker` runs at most 10 ticks per frame and drops the rest.
            if burst > 10 {
                continue;
            }
            p.ticks += 1;
            let r = &mut p.rng;
            if let Some(script) = p.script {
                p.keys = script(p.ticks);
            } else {
                p.keys_left -= 1;
                if p.keys_left <= 0 {
                    p.keys_left = r.range(1.0, 25.0) as i32;
                    p.keys = if r.chance(0.15) {
                        Keys::default()
                    } else {
                        Keys {
                            f: [1, 1, 1, 0, -1][(r.next() % 5) as usize],
                            s: [0, 0, 1, -1][(r.next() % 4) as usize],
                            jump: r.chance(0.35),
                            shift: r.chance(0.2),
                            sprint: r.chance(0.7),
                        }
                    };
                    p.use_item = r.chance(0.2);
                }
                if !p.keys.eq(&Keys::default()) || r.chance(0.05) {
                    p.client.yaw += r.range(-25.0, 25.0) as f32;
                    p.client.pitch = (p.client.pitch + r.range(-10.0, 10.0) as f32).clamp(-90.0, 90.0);
                }
            }
            let attack = p.attacks && p.rng.chance(0.3);
            p.client.tick(p.keys, p.use_item, attack, &mut out);
        }
        for m in out {
            let at = now + p.delay.0 + p.rng.f() * p.delay.1;
            let at = p.up.back().map_or(at, |b| at.max(b.0));
            p.up.push_back((at, m));
        }
    }

    fn server_side(&mut self, i: usize) {
        while self.peers[i].up.front().is_some_and(|m| m.0 <= self.now) {
            let m = self.peers[i].up.pop_front().unwrap().1;
            self.packet(i, m);
        }
    }

    fn packet(&mut self, i: usize, m: ToServer) {
        let now = self.ns();
        let version = self.peers[i].client.v;
        let s = &mut self.peers[i].server;
        let id = s.id;
        self.guard.packet_time(id, now);
        match m {
            ToServer::Pong(p) => self.guard.transaction(id, p),
            ToServer::Confirm(t) => {
                if s.pending_teleport == Some(t) {
                    s.pending_teleport = None;
                    self.guard.teleport_confirmed(id, t);
                }
            }
            ToServer::Input(flags) => {
                self.guard.player_input(id, flags);
                s.sneaking = flags & 32 != 0;
            }
            ToServer::Shift(on) => s.sneaking = on,
            ToServer::Sprint(on) => s.sprinting = on,
            ToServer::Use(on) => s.using = on,
            ToServer::Glide => s.gliding = true,
            ToServer::Attack(target, shown) => {
                self.guard.attack_sent(id);
                let (a, t) = (&self.peers[i].server, &self.peers[target].server);
                let ctx = AttackContext {
                    attacker: a.id,
                    target: t.id,
                    attacker_eye: [
                        a.pos[0],
                        a.pos[1] + if a.sneaking { 1.27 } else { 1.62 },
                        a.pos[2],
                    ],
                    target_box: bb(t.pos, if t.sneaking { 1.5 } else { 1.8 }),
                    creative: false,
                    reach_attribute: 3.0,
                    world: &self.world,
                    blocks: table(),
                };
                // Through a wall is not a vanilla hit; the model does not trace blocks.
                let eye = ctx.attacker_eye;
                let sees = !meteus_sim::physics::clips_anything(
                    &self.world,
                    table(),
                    eye,
                    [shown[0], shown[1] + 0.9, shown[2]],
                );
                // Nor is one on a target the server has just moved elsewhere.
                if !sees || a.pending_teleport.is_some() || self.now - t.teleported < 800.0 {
                    return;
                }
                self.hits.0 += 1;
                if self.guard.attack(&ctx) {
                    self.hits.1 += 1;
                    if self.events || self.peers[target].attacks {
                        let a = self.rng.range(0.0, std::f64::consts::TAU);
                        self.velocity(target, [a.cos() * 0.5, 0.36, a.sin() * 0.5]);
                    }
                }
            }
            ToServer::Move {
                pos,
                yaw,
                pitch,
                ground,
            } => {
                if s.pending_teleport.is_some() {
                    return;
                }
                let from = s.pos;
                let to = pos.unwrap_or(from);
                let e = s.effects;
                let ctx = MoveContext {
                    player: id,
                    version,
                    from,
                    to,
                    yaw,
                    pitch,
                    on_ground: ground,
                    was_on_ground: s.ground,
                    sprinting: s.sprinting,
                    sneaking: s.sneaking,
                    flying: false,
                    may_fly: false,
                    gliding: s.gliding,
                    game_mode: 0,
                    using_item: s.using,
                    sneaking_speed: 0.3,
                    nearby_mobs: 0,
                    move_speed: e.move_speed(),
                    unfrosted_speed: (e.frost > 0).then(|| Effects { frost: 0, ..e }.move_speed()),
                    jump_boost_amp: e.jump,
                    speed_amp: e.speed,
                    slowness_amp: e.slowness,
                    slow_falling: e.slow_fall,
                    levitation_amp: e.levitation,
                    spin_ticks: 0,
                    in_water: false,
                    in_lava: false,
                    dolphins_grace: false,
                    water_movement_efficiency: 0.0,
                    has_weaving: false,
                    can_walk_on_powder_snow: false,
                    was_in_powder_snow: false,
                    fall_distance: s.fall,
                    eye_height: if s.gliding {
                        0.4
                    } else if s.sneaking {
                        1.27
                    } else {
                        1.62
                    },
                    height: if s.gliding {
                        0.6
                    } else if s.sneaking {
                        1.5
                    } else {
                        1.8
                    },
                    world: &self.world,
                    blocks: table(),
                    now_nanos: now,
                };
                self.moves += 1;
                let start = std::time::Instant::now();
                let verdict = self.guard.movement_ctx(&ctx);
                self.spent += start.elapsed();
                let alerts = self.guard.drain_alerts();
                self.alerts.extend(alerts.into_iter().map(|a| (self.now, a)));
                if verdict == Verdict::Setback {
                    self.setbacks += 1;
                    self.teleport(i, from);
                    return;
                }
                let s = &mut self.peers[i].server;
                let dy = to[1] - from[1];
                s.fall = if ground { 0.0 } else { (s.fall - dy).max(0.0) };
                s.pos = to;
                s.yaw = yaw;
                s.pitch = pitch;
                s.ground = ground;
            }
        }
    }

    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        let mut next = (self.now / 50.0).ceil() * 50.0;
        while self.now < end {
            if self.now >= next {
                self.server_tick();
                next += 50.0;
            }
            for i in 0..self.peers.len() {
                self.client_side(i);
                self.server_side(i);
            }
            self.now += 2.0;
        }
    }

    fn assert_clean(&self, what: &str) {
        assert!(
            self.alerts.is_empty() && self.setbacks == 0,
            "{what}: {} setbacks in {} moves, first alerts {:#?}",
            self.setbacks,
            self.moves,
            &self.alerts[..self.alerts.len().min(3)]
        );
    }
}

fn block(name: &str) -> BlockState {
    table().state(&format!("minecraft:{name}"), &[]).unwrap()
}

fn block_with(name: &str, props: &[(&str, &str)]) -> BlockState {
    let props: Vec<_> = props
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    table().state(&format!("minecraft:{name}"), &props).unwrap()
}

fn floor(name: &str) -> World {
    let mut w = World::new(Dimension::OVERWORLD, 0);
    let s = block(name);
    for x in -24..=24 {
        for z in -24..=24 {
            for y in [62, 63] {
                w.set_block(x, y, z, if y == 63 { s } else { block("stone") }, table());
            }
        }
    }
    // Nobody leaves the arena.
    for k in -24..=24 {
        for y in 64..80 {
            for (x, z) in [(k, -24), (k, 24), (-24, k), (24, k)] {
                w.set_block(x, y, z, block("stone"), table());
            }
        }
    }
    w
}

/// Patches of special floor, steps, walls, a pool, ladders, cobwebs, holes and a low ceiling.
fn arena(seed: u64) -> World {
    let mut w = floor("stone");
    let mut r = Rng::new(seed ^ 0x55);
    for name in [
        "ice",
        "blue_ice",
        "slime_block",
        "soul_sand",
        "honey_block",
        "packed_ice",
    ] {
        let (x0, z0) = (r.range(-22.0, 16.0) as i32, r.range(-22.0, 16.0) as i32);
        for x in x0..x0 + 5 {
            for z in z0..z0 + 5 {
                w.set_block(x, 63, z, block(name), table());
            }
        }
    }
    for _ in 0..110 {
        let (x, z) = (r.range(-22.0, 22.0) as i32, r.range(-22.0, 22.0) as i32);
        let s = match r.next() % 12 {
            0 | 1 => block("oak_slab"),
            2 => block_with(
                "oak_stairs",
                &[
                    ("facing", "east"),
                    ("half", "bottom"),
                    ("shape", "straight"),
                    ("waterlogged", "false"),
                ],
            ),
            3 => block_with(
                "oak_stairs",
                &[
                    ("facing", "north"),
                    ("half", "bottom"),
                    ("shape", "straight"),
                    ("waterlogged", "false"),
                ],
            ),
            4 => block("white_carpet"),
            5 => block("oak_fence"),
            6 => block("cobweb"),
            7 => block("chest"),
            8 => block("stone_brick_wall"),
            _ => block("stone"),
        };
        w.set_block(x, 64, z, s, table());
        if s == block("stone") && r.chance(0.5) {
            w.set_block(x, 65, z, block("stone"), table());
            w.set_block(
                x + 1,
                64,
                z,
                block_with("ladder", &[("facing", "east"), ("waterlogged", "false")]),
                table(),
            );
            w.set_block(
                x + 1,
                65,
                z,
                block_with("ladder", &[("facing", "east"), ("waterlogged", "false")]),
                table(),
            );
        }
    }
    let water = block_with("water", &[("level", "0")]);
    let (x0, z0) = (r.range(-20.0, 12.0) as i32, r.range(-20.0, 12.0) as i32);
    for x in x0..x0 + 6 {
        for z in z0..z0 + 6 {
            for y in 62..=66 {
                w.set_block(x, y, z, if y < 64 { water } else { BlockState::AIR }, table());
            }
            w.set_block(x, 61, z, block("stone"), table());
        }
    }
    let (x0, z0) = (r.range(-20.0, 12.0) as i32, r.range(-20.0, 12.0) as i32);
    for x in x0..x0 + 4 {
        for z in z0..z0 + 4 {
            w.set_block(x, 66, z, block("stone"), table());
        }
    }
    w
}

/// Seeds per version; `REPLAY_SEEDS=200` for a long soak.
fn seeds() -> u64 {
    std::env::var("REPLAY_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(6)
}

const VERSIONS: [V; 10] = [
    V::V765,
    V::V766,
    V::V767,
    V::V768,
    V::V769,
    V::V770,
    V::V771,
    V::V772,
    V::V773,
    V::V774,
];

fn quiet(world: World, v: V, script: fn(i32) -> Keys, seconds: f64) -> Net {
    let mut net = Net::new(world, 1);
    let i = net.join(v, [0.5, 64.0, 0.5], (30.0, 10.0), 1);
    net.peers[i].script = Some(script);
    net.run(seconds * 1000.0);
    net
}

/// Sprint-jumping in a circle-free straight line would hit the wall: turn around at times.
fn sprint_jump(t: i32) -> Keys {
    Keys {
        f: if t % 120 < 110 { 1 } else { 0 },
        s: [0, 1, 0, -1][(t / 15 % 4) as usize],
        jump: t % 30 < 20,
        shift: false,
        sprint: true,
    }
}

#[test]
fn single_player_with_random_keys_raises_nothing() {
    for (n, v) in VERSIONS.into_iter().enumerate() {
        for seed in 0..seeds() {
            let seed = seed * 100 + n as u64;
            let mut r = Rng::new(seed);
            let mut net = Net::new(arena(seed), seed);
            let delay = (r.range(0.0, 150.0), r.range(0.0, 60.0));
            let i = net.join(v, [0.5, 66.0, 0.5], delay, seed);
            net.run(60_000.0);
            assert!(net.moves > 600, "the client moved ({})", net.moves);
            net.assert_clean(&format!("{v:?} seed {seed} delay {delay:?} peer {i}"));
        }
    }
}

#[test]
fn knockback_effects_block_changes_teleports_and_freezes_raise_nothing() {
    for (n, v) in VERSIONS.into_iter().enumerate() {
        for seed in 0..seeds() {
            let seed = 1000 + seed * 100 + n as u64;
            let mut r = Rng::new(seed);
            let mut net = Net::new(arena(seed), seed);
            net.events = true;
            let delay = (r.range(0.0, 200.0), r.range(0.0, 80.0));
            net.join(v, [0.5, 66.0, 0.5], delay, seed);
            net.run(60_000.0);
            net.assert_clean(&format!("{v:?} seed {seed} delay {delay:?}"));
        }
    }
}

#[test]
fn brawls_with_latency_raise_nothing_and_every_hit_counts() {
    let mut hits = 0;
    for seed in 0..seeds() * 2 {
        let seed = 5000 + seed;
        let mut r = Rng::new(seed);
        let mut net = Net::new(floor("stone"), seed);
        for k in 0..4 {
            let v = VERSIONS[(r.next() % 10) as usize];
            let delay = (r.range(5.0, 160.0), r.range(0.0, 50.0));
            let i = net.join(v, [k as f64 * 1.5, 64.0, 0.5], delay, seed + k);
            net.peers[i].attacks = true;
        }
        // Keep them together.
        for t in 0..20 {
            net.run(1_500.0);
            for i in 0..4 {
                let p = net.peers[i].server.pos;
                if p[0].hypot(p[2]) > 6.0 {
                    net.teleport(i, [(t % 4) as f64 + i as f64, 64.0, 0.5]);
                }
            }
        }
        net.assert_clean(&format!("brawl seed {seed}"));
        assert_eq!(
            net.hits.0, net.hits.1,
            "seed {seed}: legitimate hits were cancelled"
        );
        hits += net.hits.0;
    }
    assert!(hits > 500, "only {hits} hits exercised");
}

#[test]
fn elytra_with_rockets_raises_nothing() {
    for v in [V::V765, V::V768, V::V774] {
        for seed in 0..4 {
            let mut net = Net::new(floor("stone"), seed);
            let i = net.join(v, [0.5, 200.0, 0.5], (60.0, 30.0), seed);
            net.run(1000.0);
            net.peers[i].client.gliding = true;
            let at = net.now + 60.0;
            net.peers[i].up.push_back((at, ToServer::Glide));
            net.peers[i].client.pitch = -20.0;
            let mut boosted = false;
            for t in 0..160 {
                // A rocket for 30 of every 60 ticks; the client has its own copy of it.
                if t % 60 == 20 || t % 60 == 50 {
                    boosted = !boosted;
                    net.send(i, ToClient::Rocket(boosted));
                }
                if boosted {
                    let id = net.peers[i].server.id;
                    net.guard.rocket_boost(id, [0.0; 3]);
                }
                net.run(50.0);
            }
            assert!(net.moves > 100);
            net.assert_clean(&format!("elytra {v:?} seed {seed}"));
        }
    }
}

#[test]
fn standing_still_for_minutes_raises_nothing() {
    for v in [V::V765, V::V774] {
        let mut net = quiet(
            floor("stone"),
            v,
            |t| {
                if t % 1200 < 1100 {
                    Keys::default()
                } else {
                    sprint_jump(t)
                }
            },
            180.0,
        );
        net.assert_clean("idle");
        // Leaving a sneaking edge after waiting there uses the velocity built up unseen.
        net.run(1000.0);
        net.assert_clean("idle end");
    }
}

fn detected(v: V, world: World, cheat: Cheat, script: fn(i32) -> Keys, seconds: f64) -> Net {
    let mut net = Net::new(world, 3);
    let i = net.join(v, [0.5, 64.0, 0.5], (40.0, 20.0), 3);
    net.peers[i].script = Some(script);
    net.run(1000.0);
    net.assert_clean("before the cheat");
    net.peers[i].client.cheat = cheat;
    net.run(seconds * 1000.0);
    assert!(
        net.setbacks > 0,
        "{cheat:?} on {v:?} went unnoticed over {} moves",
        net.moves
    );
    net
}

#[test]
fn movement_cheats_are_set_back() {
    let walk = |_: i32| Keys {
        f: 1,
        sprint: true,
        ..Keys::default()
    };
    // Back and forth, so that the arena is long enough.
    let pace = |t: i32| Keys {
        f: 1 - 2 * (t / 40 % 2),
        sprint: true,
        ..Keys::default()
    };
    let hop = |t: i32| Keys {
        f: 1,
        sprint: true,
        jump: t % 13 == 0,
        ..Keys::default()
    };
    for v in [V::V765, V::V767, V::V768, V::V774] {
        detected(v, floor("stone"), Cheat::Speed(1.15), pace, 6.0);
        detected(v, floor("stone"), Cheat::Speed(1.4), hop, 4.0);
        detected(v, floor("stone"), Cheat::Fly, hop, 3.0);
        detected(
            v,
            floor("stone"),
            Cheat::AirJump,
            |t| Keys {
                f: 1,
                jump: t % 6 < 2,
                ..Keys::default()
            },
            3.0,
        );
        let mut wall = floor("stone");
        for x in -24..=24 {
            for y in 64..68 {
                wall.set_block(x, y, 6, block("stone"), table());
            }
        }
        let net = detected(v, wall.clone(), Cheat::Phase, walk, 4.0);
        assert!(
            net.peers[0].server.pos[2] < 5.8,
            "phased to {:?}",
            net.peers[0].server.pos
        );
        let mut ledge = floor("stone");
        for x in -24..=24 {
            for z in 6..=23 {
                ledge.set_block(x, 64, z, block("stone"), table());
            }
        }
        let net = detected(v, ledge, Cheat::Step, walk, 4.0);
        assert!(
            net.peers[0].server.pos[1] < 64.9,
            "stepped up to {:?}",
            net.peers[0].server.pos
        );
        let mut pool = floor("stone");
        for x in -24..=24 {
            for z in 6..=23 {
                pool.set_block(x, 63, z, block_with("water", &[("level", "0")]), table());
            }
        }
        detected(v, pool, Cheat::Jesus, walk, 4.0);
        let net = detected(v, floor("stone"), Cheat::NoFall, hop, 3.0);
        assert!(
            net.alerts.iter().any(|a| a.1.check == "GroundSpoof"),
            "{:?}",
            net.alerts.first()
        );
    }
}

#[test]
fn item_use_without_slowing_down_is_set_back() {
    for v in [V::V765, V::V768, V::V774] {
        let mut net = Net::new(floor("stone"), 4);
        let i = net.join(v, [0.5, 64.0, -15.5], (40.0, 20.0), 4);
        net.peers[i].script = Some(|_| Keys {
            f: 1,
            sprint: true,
            ..Keys::default()
        });
        net.run(500.0);
        net.peers[i].use_item = true;
        net.run(800.0);
        net.assert_clean("using an item normally");
        net.peers[i].client.cheat = Cheat::NoSlow;
        net.run(3000.0);
        assert!(net.setbacks > 0, "{v:?}");
        assert!(
            net.alerts.iter().any(|a| a.1.check == "NoSlow"),
            "{:?}",
            net.alerts
        );
    }
}

#[test]
fn ignored_knockback_is_reported_even_if_its_ping_is_skipped() {
    for v in [V::V765, V::V774] {
        for skip in [false, true] {
            let mut net = Net::new(floor("stone"), 5);
            let i = net.join(v, [0.5, 64.0, 0.5], (40.0, 20.0), 5);
            net.peers[i].script = Some(|t| Keys {
                f: 1 - 2 * (t / 20 % 2),
                ..Keys::default()
            });
            net.run(1000.0);
            net.peers[i].client.cheat = Cheat::NoKnockback;
            net.velocity(i, [0.5, 0.36, 0.3]);
            if skip {
                // The cheat drops the knockback's own ping and answers all others.
                net.peers[i].down.pop_back();
            }
            net.run(1500.0);
            assert!(
                net.alerts.iter().any(|a| a.1.check == "Knockback") && net.setbacks > 0,
                "{v:?} skip={skip}: {:?}",
                net.alerts
            );
        }
    }
}

#[test]
fn fast_clocks_are_caught_and_catching_up_is_not() {
    for v in [V::V765, V::V774] {
        // 10% fast.
        let mut net = Net::new(floor("stone"), 6);
        let i = net.join(v, [0.5, 64.0, 0.5], (40.0, 20.0), 6);
        net.peers[i].script = Some(sprint_jump);
        net.run(3000.0);
        net.assert_clean("normal speed");
        net.peers[i].tick_ms = 50.0 / 1.1;
        net.run(12_000.0);
        assert!(net.setbacks > 0, "timer 1.1 on {v:?} went unnoticed");

        // Every freeze is followed by up to 10 ticks at once.
        let mut net = Net::new(floor("stone"), 7);
        let i = net.join(v, [0.5, 64.0, 0.5], (40.0, 20.0), 7);
        net.peers[i].script = Some(sprint_jump);
        for k in 0..20 {
            net.run(1500.0);
            net.peers[i].frozen_until = net.now + 100.0 * (k % 10) as f64;
        }
        // The network holds everything back for a while and then delivers it at once.
        for k in 0..10 {
            let hold = net.now + 300.0 * k as f64;
            for q in &mut net.peers[i].up {
                q.0 = q.0.max(hold);
            }
            net.run(4000.0);
        }
        net.assert_clean("freezes");
    }
}

#[test]
fn reach_follows_what_the_attacker_saw() {
    let world = floor("stone");
    let mut net = Net::new(world, 8);
    let a = net.join(V::V774, [0.5, 64.0, 0.5], (80.0, 0.0), 8);
    let t = net.join(V::V774, [0.5, 64.0, 4.2], (20.0, 0.0), 9);
    net.peers[a].script = Some(|_| Keys::default());
    net.peers[t].script = Some(|_| Keys::default());
    net.run(2000.0);
    let hit = |net: &mut Net, eye_z: f64| {
        let ctx = AttackContext {
            attacker: net.peers[a].server.id,
            target: net.peers[t].server.id,
            attacker_eye: [0.5, 65.62, eye_z],
            target_box: bb(net.peers[t].server.pos, 1.8),
            creative: false,
            reach_attribute: 3.0,
            world: &net.world,
            blocks: table(),
        };
        net.guard.attack(&ctx)
    };
    // The box starts at z = 3.9: 3.0 + the 0.1 margin away is fine, 3.5 is not.
    assert!(hit(&mut net, 0.85));
    assert!(!hit(&mut net, 0.4), "a 3.5 block hit on a standing target");
    assert!(!hit(&mut net, -0.6));
    // It walks away; the attacker still shows it 160 ms and an interpolation behind.
    net.peers[t].script = Some(|_| Keys {
        f: 1,
        sprint: true,
        ..Keys::default()
    });
    net.run(260.0);
    let gone = net.peers[t].server.pos[2] - 4.2;
    assert!(gone > 0.3, "moved {gone}");
    assert!(hit(&mut net, 0.85), "a hit where the attacker saw the target");
    net.run(1500.0);
    assert!(!hit(&mut net, 0.85), "the old position expired");
}

#[test]
fn unanswered_and_forged_pings_do_not_help() {
    let mut net = Net::new(floor("stone"), 10);
    let i = net.join(V::V774, [0.5, 64.0, 0.5], (20.0, 0.0), 10);
    net.peers[i].script = Some(|t| Keys {
        f: 1 - 2 * (t / 20 % 2),
        ..Keys::default()
    });
    net.run(1000.0);
    net.peers[i].client.cheat = Cheat::NoKnockback;
    // Never answers again: knockback stays optional only for so long.
    for _ in 0..300 {
        net.peers[i].down.retain(|m| !matches!(m.1, ToClient::Ping(_)));
        if net.ticks == 60 {
            net.velocity(i, [0.4, 0.36, 0.2]);
            net.peers[i].down.clear();
        }
        let id = net.peers[i].server.id;
        net.peers[i].up.retain(|m| !matches!(m.1, ToServer::Pong(_)));
        // An id that was never sent changes nothing.
        net.guard.transaction(id, i32::MIN + 5);
        net.run(50.0);
    }
    assert!(
        net.alerts.iter().any(|a| a.1.check == "Knockback"),
        "{:?}",
        net.alerts
    );
}

/// `cargo test -p meteus-guard --test replay -- --ignored --nocapture cost`
#[test]
#[ignore = "prints timings"]
fn cost_per_move() {
    for (name, v, events) in [
        ("1.21.11", V::V774, false),
        ("1.20.4", V::V765, false),
        ("1.21.11 busy", V::V774, true),
    ] {
        let mut net = Net::new(arena(3), 3);
        net.events = events;
        for k in 0..8 {
            net.join(v, [k as f64, 66.0, 0.5], (40.0, 20.0), 3 + k);
        }
        net.run(60_000.0);
        eprintln!(
            "{name}: {} moves, {:.2} us each",
            net.moves,
            net.spent.as_secs_f64() * 1.0e6 / net.moves as f64
        );
    }
}

#[test]
fn garbage_coordinates_are_refused_and_alerts_stay_bounded() {
    let mut net = Net::new(floor("stone"), 11);
    let i = net.join(V::V774, [0.5, 64.0, 0.5], (10.0, 0.0), 11);
    net.peers[i].script = Some(|_| Keys::default());
    net.run(500.0);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0e300, -3.1e7] {
        for axis in 0..3 {
            let before = net.setbacks;
            let mut pos = net.peers[i].server.pos;
            pos[axis] = bad;
            net.packet(
                i,
                ToServer::Move {
                    pos: Some(pos),
                    yaw: 0.0,
                    pitch: 0.0,
                    ground: true,
                },
            );
            assert_eq!(net.setbacks, before + 1, "{bad} on axis {axis}");
            net.run(100.0);
        }
    }
    // Nobody drains: 5000 bad packets must not pile up 5000 alerts.
    for _ in 0..5000 {
        net.guard
            .client_brand(net.peers[i].server.id, &net.rng.next().to_string());
    }
    let kept = net.guard.drain_alerts().len();
    assert!(kept <= 256, "{kept} alerts kept");
}

/// The arena with the cold blocks of 26.4 in it: brittle ice, packed ice bricks and icicles,
/// whose shape is shifted by their position.
fn cold_arena(seed: u64) -> World {
    let mut w = arena(seed);
    let mut r = Rng::new(seed ^ 0x99);
    for k in 0..40 {
        let (x, z) = (r.range(-22.0, 22.0) as i32, r.range(-22.0, 22.0) as i32);
        match k % 4 {
            0 => w.set_block(x, 64, z, block("icicle"), table()),
            1 => w.set_block(x, 64, z, block("sulfur_spike"), table()),
            2 => w.set_block(x, 63, z, block("brittle_ice"), table()),
            _ => w.set_block(x, 64, z, block("packed_ice_brick_slab"), table()),
        };
    }
    w
}

#[test]
fn freezing_players_raise_nothing() {
    let versions = VERSIONS
        .into_iter()
        .chain([V::V775, V::V776, V::V777, V::V778, V::V779]);
    for (n, v) in versions.enumerate() {
        for seed in 0..seeds().div_ceil(2) {
            let seed = 20_000 + seed * 100 + n as u64;
            let mut r = Rng::new(seed);
            let mut net = Net::new(cold_arena(seed), seed);
            net.events = seed % 200 >= 100;
            net.cold = true;
            let delay = (r.range(0.0, 200.0), r.range(0.0, 80.0));
            net.join(v, [0.5, 66.0, 0.5], delay, seed);
            net.run(60_000.0);
            net.assert_clean(&format!("{v:?} seed {seed} delay {delay:?}"));
        }
    }
}

#[test]
fn walking_at_full_speed_while_freezing_is_caught() {
    let walk = |t: i32| Keys {
        f: if t / 60 % 2 == 0 { 1 } else { -1 },
        ..Keys::default()
    };
    for (cheat, caught) in [(Cheat::None, false), (Cheat::Warm, true)] {
        let mut net = Net::new(floor("stone"), 1);
        net.cold = true;
        let i = net.join(V::V779, [0.5, 64.0, 0.5], (30.0, 10.0), 1);
        net.peers[i].client.cheat = cheat;
        net.peers[i].script = Some(walk);
        net.run(20_000.0);
        assert_eq!(net.setbacks > 0, caught, "{cheat:?}: {} setbacks", net.setbacks);
    }
}
