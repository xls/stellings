//! Ambient life: worms, birds, a snail, a beetle, fireflies and star motes. Purely cosmetic.
//!
//! Critters only read the world (terrain, walkers, springs, counters) and never change it, so the
//! simulation and its tests stay deterministic. They draw their own random numbers from a generator
//! seeded per level.

use render::{Quad, Space};
use sim::{Material, State, World};

use crate::sprites::Sprites;

const MAX_BIRDS: usize = 2;
const MAX_SLIME: usize = 40;
const GRAVITY: f32 = 90.0;
/// Height of a Stellar's head above its feet, for birds that sit on a Stopper.
const HEAD: f32 = 12.5;
const WHITE: [f32; 4] = [1.0; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Meadow,
    Caverns,
    Stardust,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Worm,
    Bird,
    Snail,
    Beetle,
}

impl Kind {
    fn anim(self) -> &'static str {
        match self {
            Kind::Worm => "worm",
            Kind::Bird => "bird",
            Kind::Snail => "snail",
            Kind::Beetle => "beetle",
        }
    }

    /// Drawn size relative to the atlas world size.
    fn scale(self) -> f32 {
        match self {
            Kind::Worm => 1.45,
            Kind::Bird => 1.5,
            Kind::Snail => 1.5,
            Kind::Beetle => 1.5,
        }
    }

    /// Height of the head above the feet, for hearts.
    fn height(self) -> f32 {
        match self {
            Kind::Worm => 5.4,
            Kind::Bird => 4.0,
            Kind::Snail => 3.2,
            Kind::Beetle => 3.2,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Worm under ground, snail in its shell: waits `timer` seconds.
    Hidden,
    /// Worm coming up and peeking.
    Rise,
    /// Worm looking around, bird sitting, beetle pausing.
    Idle,
    /// Worm ducking, bird startled.
    Startle,
    /// Bird flying, snail crawling, beetle walking.
    Move,
    /// Bird flying away for good.
    Flee,
    /// Beetle on its back.
    Flipped,
    /// Snail or beetle falling after the ground went away.
    Fall,
}

struct Critter {
    kind: Kind,
    mode: Mode,
    /// Feet position: the top edge of the floor cell for ground critters.
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Facing: 1 right, -1 left.
    dir: f32,
    timer: f32,
    /// Seconds in the current mode.
    age: f32,
    frame: usize,
    /// Worm: visible part, 0 under ground to 1 fully up.
    reveal: f32,
    /// Hop height above the feet and its speed, for cheers and flips.
    hop: f32,
    hop_v: f32,
    /// Bird: landing place and the Stopper it sits on or flies to.
    target: Option<(f32, f32)>,
    perch: Option<usize>,
    /// Bird: flying to the point above the target first, then down.
    descending: bool,
    /// Beetle: seconds left running away.
    scurry: f32,
    /// Beetle: distance walked, which steps the legs.
    gait: f32,
    /// Time of the last heart, so cheers do not flood the screen.
    cheer_at: f32,
    /// Moved distance since the last slime dot (snail).
    trail: f32,
    /// After a nuke: stays hidden.
    shy: bool,
    gone: bool,
}

impl Critter {
    fn new(kind: Kind, x: f32, y: f32, dir: f32) -> Self {
        Self {
            kind,
            mode: Mode::Hidden,
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            dir,
            timer: 0.0,
            age: 0.0,
            frame: 0,
            reveal: 0.0,
            hop: 0.0,
            hop_v: 0.0,
            target: None,
            perch: None,
            descending: false,
            scurry: 0.0,
            gait: 0.0,
            cheer_at: -10.0,
            trail: 0.0,
            shy: false,
            gone: false,
        }
    }

    fn set(&mut self, mode: Mode) {
        self.mode = mode;
        self.age = 0.0;
    }

    /// Out where the player can see it, so a cheer reads.
    fn visible(&self) -> bool {
        match self.kind {
            Kind::Worm => self.reveal > 0.6 && self.mode != Mode::Startle,
            Kind::Snail => self.mode == Mode::Move,
            Kind::Beetle => matches!(self.mode, Mode::Move | Mode::Idle),
            Kind::Bird => self.mode != Mode::Flee,
        }
    }
}

struct Mote {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    home: (f32, f32),
    goal: (f32, f32),
    timer: f32,
    phase: f32,
    /// Star sparkle (Stardust) instead of a firefly.
    star: bool,
    size: f32,
}

struct Heart {
    x: f32,
    y: f32,
    age: f32,
}

enum Event {
    /// A Stellar splatted, drowned or burst here.
    Death(f32, f32),
    /// A spring pad fired here.
    Spring(f32, f32),
    Saved,
    Nuke,
    Won,
}

pub struct Ambient {
    rng: u32,
    group: Group,
    critters: Vec<Critter>,
    motes: Vec<Mote>,
    hearts: Vec<Heart>,
    /// Snail trail dots: position and age in seconds.
    slime: Vec<(f32, f32, f32)>,
    /// Flat open floor cells, for spawning and landing.
    floors: Vec<(i32, i32)>,
    /// Per walker: 0 alive, 1 dying, 2 leaving or gone.
    seen: Vec<u8>,
    seen_launch: Vec<Option<u64>>,
    seen_saved: u32,
    seen_nuked: bool,
    seen_won: bool,
    bird_in: f32,
    time: f32,
    width: f32,
    height: f32,
    /// Highest ground surface.
    sky: f32,
    exit: (f32, f32),
}

impl Ambient {
    /// Places the critters of the level's group. Same level, same critters.
    pub fn new(world: &World) -> Self {
        let lv = &world.level;
        let group = match lv.group.as_str() {
            "Caverns" | "Emberforge" => Group::Caverns,
            "Stardust" | "Frostfall" | "Celestial Citadel" => Group::Stardust,
            _ => Group::Meadow,
        };
        let seed = lv.name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) | 1;
        let e = lv.exit;
        let mut me = Self {
            rng: seed,
            group,
            critters: Vec::new(),
            motes: Vec::new(),
            hearts: Vec::new(),
            slime: Vec::new(),
            floors: find_floors(world),
            seen: Vec::new(),
            seen_launch: Vec::new(),
            seen_saved: world.saved,
            seen_nuked: world.nuked,
            seen_won: false,
            bird_in: 0.0,
            time: 0.0,
            width: lv.width as f32,
            height: lv.height as f32,
            sky: (0..lv.width).step_by(4).filter_map(|x| (0..lv.height).find(|&y| world.terrain.solid(x, y))).min().unwrap_or(lv.height) as f32,
            exit: (e.x as f32 + e.w as f32 * 0.5, (e.y + e.h) as f32),
        };
        me.bird_in = me.range(2.0, 5.0);
        let (worms, snails, beetles, fireflies, stars) = match group {
            Group::Meadow => (3, 1, 1, 0, 0),
            Group::Caverns => (2, 1, 1, 10, 0),
            Group::Stardust => (0, 0, 1, 3, 14),
        };
        for _ in 0..worms {
            if let Some((x, y)) = me.free_floor(world, true) {
                let mut c = Critter::new(Kind::Worm, x, y, me.sign());
                c.timer = me.range(0.5, 4.0);
                me.critters.push(c);
            }
        }
        for (n, kind) in [(snails, Kind::Snail), (beetles, Kind::Beetle)] {
            for _ in 0..n {
                if let Some((x, y)) = me.free_floor(world, false) {
                    let mut c = Critter::new(kind, x, y, me.sign());
                    c.set(Mode::Move);
                    c.timer = me.range(3.0, 7.0);
                    me.critters.push(c);
                }
            }
        }
        for i in 0..fireflies + stars {
            let star = i >= fireflies;
            let p = me.air_spot(world, !star);
            let size = if star { me.range(1.4, 2.6) } else { 3.4 };
            let phase = me.range(0.0, std::f32::consts::TAU);
            me.motes.push(Mote { x: p.0, y: p.1, vx: 0.0, vy: 0.0, home: p, goal: p, timer: 0.0, phase, star, size });
        }
        me
    }

    // ---- random numbers ----

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng & 0xffff) as f32 / 65535.0
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rand()
    }

    fn sign(&mut self) -> f32 {
        if self.rand() < 0.5 { -1.0 } else { 1.0 }
    }

    /// A floor spot away from other critters, the spawn and the exit. Worms need soil.
    fn free_floor(&mut self, world: &World, soil: bool) -> Option<(f32, f32)> {
        if self.floors.is_empty() {
            return None;
        }
        for _ in 0..40 {
            let i = (self.rand() * (self.floors.len() - 1) as f32) as usize;
            let (x, y) = self.floors[i];
            if soil && world.terrain.get(x, y) != Material::Soil {
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32);
            if self.critters.iter().any(|c| (c.x - fx).abs() < 40.0 && (c.y - fy).abs() < 30.0) {
                continue;
            }
            return Some((fx, fy));
        }
        None
    }

    /// An open air point; for fireflies one under a ceiling, so they stay in the caves.
    fn air_spot(&mut self, world: &World, under_roof: bool) -> (f32, f32) {
        let t = &world.terrain;
        let mut best = (self.width * 0.5, self.height * 0.5);
        for _ in 0..60 {
            let (x, y) = (self.range(8.0, self.width - 8.0), self.range(6.0, self.height - 6.0));
            let (ix, iy) = (x as i32, y as i32);
            if t.solid(ix, iy) || t.solid(ix, iy - 3) || t.solid(ix, iy + 3) || in_water(world, ix, iy) {
                continue;
            }
            best = (x, y);
            if !under_roof || (1..60).any(|d| t.solid(ix, iy - d)) {
                break;
            }
        }
        best
    }

    // ---- update ----

    /// Advances the critters by `dt` seconds, reacting to what happened in the world.
    pub fn update(&mut self, dt: f32, world: &World) {
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        for e in self.events(world) {
            self.react(e);
        }
        for i in 0..self.critters.len() {
            let mut c = std::mem::replace(&mut self.critters[i], Critter::new(Kind::Worm, 0.0, 0.0, 1.0));
            match c.kind {
                Kind::Worm => self.worm(&mut c, dt, world),
                Kind::Bird => self.bird(&mut c, dt, world),
                Kind::Snail => self.snail(&mut c, dt, world),
                Kind::Beetle => self.beetle(&mut c, dt, world),
            }
            c.age += dt;
            if c.hop > 0.0 || c.hop_v > 0.0 {
                c.hop_v -= GRAVITY * dt;
                c.hop += c.hop_v * dt;
                if c.hop <= 0.0 {
                    c.hop = 0.0;
                    c.hop_v = 0.0;
                }
            }
            self.critters[i] = c;
        }
        self.critters.retain(|c| !c.gone);
        self.spawn_birds(dt, world);
        self.update_motes(dt, world);
        for h in &mut self.hearts {
            h.age += dt;
            h.y -= 5.0 * dt;
        }
        self.hearts.retain(|h| h.age < 1.4);
        for s in &mut self.slime {
            s.2 += dt;
        }
        self.slime.retain(|&(x, y, age)| {
            let (x, y) = (x as i32, y as i32);
            age < 17.0 && world.terrain.solid(x, y) && !world.terrain.solid(x, y - 1)
        });
    }

    fn events(&mut self, world: &World) -> Vec<Event> {
        let mut out = Vec::new();
        for (i, w) in world.walkers.iter().enumerate() {
            let now = match w.state {
                State::Splat { .. } | State::Vanishing { .. } | State::Exploding { .. } => 1,
                State::Exiting { .. } | State::Exited | State::Dead => 2,
                _ => 0,
            };
            match self.seen.get(i).copied() {
                None => self.seen.push(now),
                Some(old) => {
                    if old == 0 && now == 1 {
                        out.push(Event::Death(w.x as f32, w.y as f32));
                    }
                    self.seen[i] = now;
                }
            }
        }
        self.seen_launch.resize(world.springs.len(), None);
        for (i, s) in world.springs.iter().enumerate() {
            if s.last_launch.is_some() && s.last_launch != self.seen_launch[i] {
                out.push(Event::Spring(s.x as f32, s.y as f32));
            }
            self.seen_launch[i] = s.last_launch;
        }
        if world.saved > self.seen_saved {
            out.push(Event::Saved);
        }
        self.seen_saved = world.saved;
        if world.nuked && !self.seen_nuked {
            out.push(Event::Nuke);
        }
        self.seen_nuked = world.nuked;
        let won = world.outcome() == sim::Outcome::Won;
        if won && !self.seen_won {
            out.push(Event::Won);
        }
        self.seen_won = won;
        out
    }

    fn react(&mut self, e: Event) {
        match e {
            Event::Death(x, y) | Event::Spring(x, y) => {
                let r = if matches!(e, Event::Spring(..)) { 45.0 } else { 55.0 };
                for i in 0..self.critters.len() {
                    let c = &self.critters[i];
                    if (c.x - x).abs() < r && (c.y - y).abs() < r * 0.7 {
                        self.startle(i, x);
                    }
                }
                for m in &mut self.motes {
                    let (dx, dy) = (m.x - x, m.y - y);
                    let d = (dx * dx + dy * dy).sqrt().max(1.0);
                    if d < 40.0 {
                        m.vx += dx / d * 25.0;
                        m.vy += dy / d * 25.0;
                    }
                }
            }
            Event::Nuke => {
                for i in 0..self.critters.len() {
                    self.critters[i].shy = true;
                    let x = self.critters[i].x + self.sign();
                    self.startle(i, x);
                }
                for m in &mut self.motes {
                    m.vx += (m.x - self.width * 0.5).signum() * 30.0;
                    m.vy -= 15.0;
                }
                self.bird_in = f32::INFINITY;
            }
            Event::Saved => {
                // the critters near the exit cheer; if none is near, the nearest one does
                let (ex, ey) = self.exit;
                let near: Vec<usize> = (0..self.critters.len())
                    .filter(|&i| {
                        let c = &self.critters[i];
                        c.visible() && (c.x - ex).abs() < 110.0 && (c.y - ey).abs() < 80.0
                    })
                    .collect();
                if near.is_empty() {
                    let best = (0..self.critters.len())
                        .filter(|&i| self.critters[i].visible())
                        .min_by(|&a, &b| dist(&self.critters[a], ex, ey).total_cmp(&dist(&self.critters[b], ex, ey)));
                    if let Some(i) = best {
                        self.cheer(i, 2.5);
                    }
                } else {
                    for i in near {
                        self.cheer(i, 2.5);
                    }
                }
            }
            Event::Won => {
                for i in 0..self.critters.len() {
                    if self.critters[i].visible() {
                        self.cheer(i, 0.0);
                    }
                }
            }
        }
    }

    fn cheer(&mut self, i: usize, cooldown: f32) {
        let now = self.time;
        let c = &mut self.critters[i];
        if now - c.cheer_at < cooldown {
            return;
        }
        c.cheer_at = now;
        if c.kind != Kind::Bird || c.mode == Mode::Idle {
            c.hop_v = 20.0;
        }
        let top = c.y - c.kind.height() * c.kind.scale() - 1.5 - c.hop;
        self.hearts.push(Heart { x: c.x, y: top, age: 0.0 });
    }

    /// Something scary happened near `from_x`.
    fn startle(&mut self, i: usize, from_x: f32) {
        let calm = self.range(3.0, 6.0);
        let c = &mut self.critters[i];
        match c.kind {
            Kind::Worm => {
                if c.reveal > 0.05 && c.mode != Mode::Startle {
                    c.set(Mode::Startle);
                } else {
                    c.timer = c.timer.max(calm);
                }
            }
            Kind::Bird => {
                if c.mode != Mode::Flee && c.mode != Mode::Startle {
                    c.dir = if c.x < from_x { -1.0 } else { 1.0 };
                    c.set(Mode::Startle);
                }
            }
            Kind::Snail => {
                if c.mode != Mode::Fall {
                    c.set(Mode::Hidden);
                    c.timer = calm;
                }
            }
            Kind::Beetle => {
                if c.mode != Mode::Fall && c.mode != Mode::Flipped {
                    c.set(Mode::Flipped);
                    c.hop_v = 26.0;
                    c.timer = calm * 0.7;
                }
            }
        }
    }

    fn worm(&mut self, c: &mut Critter, dt: f32, world: &World) {
        let t = &world.terrain;
        let (ix, iy) = (c.x as i32, c.y as i32);
        if !t.solid(ix, iy) {
            c.gone = true; // dug away
            return;
        }
        let blocked = (1..7).any(|d| t.solid(ix, iy - d));
        let near = crowd(world, c.x, c.y - 5.0, 16.0, 14.0, None) > 0 || digging_near(world, c.x, c.y, 32.0, 24.0);
        match c.mode {
            Mode::Hidden => {
                c.reveal = (c.reveal - dt * 2.2).max(0.0);
                c.timer -= dt;
                if near {
                    c.timer = c.timer.max(1.5);
                }
                if c.timer <= 0.0 && c.reveal == 0.0 && !c.shy && !blocked {
                    c.set(Mode::Rise);
                    c.frame = 0;
                    c.dir = self.sign();
                }
            }
            Mode::Rise => {
                c.reveal = (c.reveal + dt * 1.4).min(1.0);
                if near || blocked {
                    c.set(Mode::Startle);
                } else if c.reveal >= 1.0 && c.age > 1.6 {
                    c.set(Mode::Idle);
                    c.frame = 1;
                    c.timer = self.range(3.5, 7.0);
                }
            }
            Mode::Idle => {
                if near || blocked {
                    c.set(Mode::Startle);
                } else {
                    // look one way, then the other, now and then a big happy stretch
                    let beat = (c.age / 1.3) as u32;
                    c.frame = if beat % 3 == 2 { 2 } else { 1 };
                    c.dir = if beat.is_multiple_of(2) { c.dir.abs() } else { -c.dir.abs() };
                    c.timer -= dt;
                    if c.timer <= 0.0 {
                        c.set(Mode::Hidden);
                        c.timer = self.range(4.0, 9.0);
                    }
                }
            }
            Mode::Startle => {
                c.frame = 3;
                c.reveal = c.reveal.max(0.85);
                if c.age > 0.4 {
                    c.set(Mode::Hidden);
                    c.timer = self.range(3.0, 7.0);
                }
            }
            _ => c.set(Mode::Hidden),
        }
    }

    fn bird(&mut self, c: &mut Critter, dt: f32, world: &World) {
        let t = &world.terrain;
        let flap = |c: &Critter, rate: f32| if ((c.age * rate) as u32).is_multiple_of(2) { 1 } else { 2 };
        match c.mode {
            Mode::Move => {
                c.frame = flap(c, 8.0);
                // a Stopper target moves with its walker and goes away when released
                if let Some(p) = c.perch {
                    match world.walkers.get(p).filter(|w| w.state == State::Stopping) {
                        Some(w) => c.target = Some((w.x as f32 + 0.5, w.y as f32 + 1.0 - HEAD)),
                        None => {
                            c.perch = None;
                            c.target = None;
                        }
                    }
                }
                if let Some((tx, ty)) = c.target {
                    let (gx, gy) = if c.descending { (tx, ty) } else { (tx, ty - 28.0) };
                    let (dx, dy) = (gx - c.x, gy - c.y);
                    let d = (dx * dx + dy * dy).sqrt();
                    let speed = if c.descending { 9.0 } else { 16.0 };
                    if d < 1.0 {
                        if c.descending {
                            c.x = tx;
                            c.y = ty;
                            c.set(Mode::Idle);
                            c.frame = 0;
                            c.timer = self.range(5.0, 10.0);
                            return;
                        }
                        c.descending = true;
                    } else {
                        c.vx = dx / d * speed;
                        c.vy = dy / d * speed;
                        if dx.abs() > 0.5 {
                            c.dir = dx.signum();
                        }
                    }
                    // the ground spot got crowded or dug away: keep flying
                    if c.perch.is_none() && (crowd(world, tx, ty - 5.0, 20.0, 16.0, None) > 0 || !t.solid(tx as i32, ty as i32)) {
                        c.target = None;
                    }
                } else {
                    c.vx = c.dir * 15.0;
                    c.vy = (c.age * 2.1).sin() * 3.0;
                    // climb over hills in the way
                    if (0..4).any(|k| t.solid((c.x + c.dir * (6.0 + k as f32 * 4.0)) as i32, c.y as i32 + 2)) {
                        c.vy = -14.0;
                    }
                }
                c.x += c.vx * dt;
                c.y += c.vy * dt;
                if c.x < -12.0 || c.x > self.width + 12.0 || c.y < -20.0 {
                    c.gone = true;
                }
            }
            Mode::Idle => {
                c.frame = 0;
                let scared = match c.perch {
                    Some(p) => match world.walkers.get(p).filter(|w| w.state == State::Stopping) {
                        Some(w) => {
                            c.x = w.x as f32 + 0.5;
                            c.y = w.y as f32 + 1.0 - HEAD;
                            // the Stopper is fine, but a pushing crowd is not
                            crowd(world, c.x, c.y + HEAD * 0.5, 14.0, 10.0, Some(p)) >= 3
                        }
                        None => true,
                    },
                    None => {
                        !t.solid(c.x as i32, c.y as i32)
                            || crowd(world, c.x, c.y - 4.0, 18.0, 14.0, None) > 0
                            || digging_near(world, c.x, c.y, 30.0, 20.0)
                    }
                };
                if scared {
                    c.set(Mode::Startle);
                    return;
                }
                // little hops and turns
                if c.hop == 0.0 && self.rand() < dt * 0.6 {
                    c.hop_v = 12.0;
                    if self.rand() < 0.5 {
                        c.dir = -c.dir;
                    }
                }
                c.timer -= dt;
                if c.timer <= 0.0 {
                    c.perch = None;
                    c.target = None;
                    c.descending = false;
                    c.set(Mode::Move);
                    c.y -= 1.0;
                }
            }
            Mode::Startle => {
                c.frame = 3;
                if c.age > 0.3 {
                    c.set(Mode::Flee);
                    c.perch = None;
                    c.vx = c.dir * 24.0;
                    c.vy = -20.0;
                }
            }
            Mode::Flee => {
                c.frame = flap(c, 14.0);
                c.x += c.vx * dt;
                c.y += c.vy * dt;
                if c.x < -12.0 || c.x > self.width + 12.0 || c.y < -20.0 {
                    c.gone = true;
                }
            }
            _ => c.set(Mode::Move),
        }
    }

    fn snail(&mut self, c: &mut Critter, dt: f32, world: &World) {
        if c.mode != Mode::Fall && !world.terrain.solid(c.x as i32, c.y as i32) {
            c.set(Mode::Fall);
            c.vy = 0.0;
        }
        let near = crowd(world, c.x, c.y - 4.0, 12.0, 12.0, None) > 0 || digging_near(world, c.x, c.y, 24.0, 20.0);
        match c.mode {
            Mode::Move => {
                c.frame = if ((c.age / 0.7) as u32).is_multiple_of(2) { 0 } else { 1 };
                if near {
                    c.set(Mode::Hidden);
                    c.timer = 2.0;
                    return;
                }
                let step = 0.7 * dt;
                if !self.walk(c, step, world) {
                    c.dir = -c.dir;
                    return;
                }
                c.trail += step;
                if c.trail >= 0.36 {
                    c.trail -= 0.36;
                    if self.slime.len() >= MAX_SLIME {
                        self.slime.remove(0);
                    }
                    // Record the floor actually crossed by the foot. A
                    // backwards offset can land in air on slopes and turns.
                    self.slime.push((c.x,c.y,0.0));
                }
            }
            Mode::Hidden => {
                c.frame = 2;
                if near {
                    c.timer = c.timer.max(1.5);
                }
                c.timer -= dt;
                if c.timer <= 0.0 && !c.shy {
                    c.set(Mode::Move);
                }
            }
            Mode::Fall => {
                c.frame = 2;
                if self.fall(c, dt, world) {
                    c.set(Mode::Hidden);
                    c.timer = 3.0;
                }
            }
            _ => c.set(Mode::Move),
        }
    }

    fn beetle(&mut self, c: &mut Critter, dt: f32, world: &World) {
        if !matches!(c.mode, Mode::Fall) && c.hop == 0.0 && !world.terrain.solid(c.x as i32, c.y as i32) {
            c.set(Mode::Fall);
            c.vy = 0.0;
        }
        match c.mode {
            Mode::Move | Mode::Idle => {
                if let Some(wx) = nearest_walker_x(world, c.x, c.y - 3.0, 16.0, 12.0) {
                    if c.scurry <= 0.0 {
                        c.dir = if wx < c.x { 1.0 } else { -1.0 };
                    }
                    c.scurry = 1.0;
                    if c.mode != Mode::Move {
                        c.set(Mode::Move);
                    }
                }
                if c.mode == Mode::Idle {
                    c.frame = 0;
                    c.timer -= dt;
                    if c.timer <= 0.0 {
                        if self.rand() < 0.4 {
                            c.dir = -c.dir;
                        }
                        c.set(Mode::Move);
                        c.timer = self.range(2.0, 6.0);
                    }
                    return;
                }
                let fast = c.scurry > 0.0;
                c.scurry -= dt;
                let step = if fast { 8.0 } else { 2.6 } * dt;
                if !self.walk(c, step, world) {
                    c.dir = -c.dir;
                }
                // one leg swap per 0.4 world pixels, so the legs keep pace with the ground
                c.gait += step;
                c.frame = if ((c.gait / 0.4) as u32).is_multiple_of(2) { 0 } else { 1 };
                c.timer -= dt;
                if c.timer <= 0.0 && !fast {
                    c.set(Mode::Idle);
                    c.timer = self.range(0.8, 2.5);
                }
            }
            Mode::Flipped => {
                c.frame = 2;
                c.timer -= dt;
                if c.timer <= 0.0 && c.hop == 0.0 && !c.shy {
                    c.hop_v = 18.0;
                    c.set(Mode::Move);
                    c.timer = self.range(2.0, 5.0);
                }
            }
            Mode::Fall => {
                c.frame = 2;
                if self.fall(c, dt, world) {
                    c.set(Mode::Flipped);
                    c.hop_v = 14.0;
                    c.timer = 3.0;
                }
            }
            _ => c.set(Mode::Move),
        }
    }

    /// Moves a ground critter `step` along the floor, following small slopes. False at a wall,
    /// an edge or the level border, where it should turn.
    fn walk(&self, c: &mut Critter, step: f32, world: &World) -> bool {
        let nx = c.x + c.dir * step;
        if nx < 6.0 || nx > self.width - 6.0 {
            return false;
        }
        let t = &world.terrain;
        let (ix, iy) = (nx as i32, c.y as i32);
        // look ahead a little so it turns before hanging over an edge
        let ahead = (nx + c.dir * 2.5) as i32;
        let floor_at = |x: i32| (-3..=3).map(|d| iy + d).find(|&y| t.solid(x, y) && !t.solid(x, y - 1) && !t.solid(x, y - 2));
        if floor_at(ahead).is_none() || in_water(world, ahead, iy - 1) {
            return false;
        }
        match floor_at(ix) {
            Some(y) => {
                c.x = nx;
                c.y = y as f32;
                true
            }
            None => false,
        }
    }

    /// Falls under gravity; true once it lands. Gone when it leaves the level.
    fn fall(&self, c: &mut Critter, dt: f32, world: &World) -> bool {
        c.vy = (c.vy + GRAVITY * dt).min(80.0);
        let ny = c.y + c.vy * dt;
        let t = &world.terrain;
        for y in c.y as i32..=ny as i32 {
            if t.solid(c.x as i32, y) {
                c.y = y as f32;
                c.vy = 0.0;
                return true;
            }
        }
        c.y = ny;
        if c.y > self.height + 10.0 {
            c.gone = true;
        }
        false
    }

    fn spawn_birds(&mut self, dt: f32, world: &World) {
        if self.group == Group::Caverns {
            return;
        }
        self.bird_in -= dt;
        let birds = self.critters.iter().filter(|c| c.kind == Kind::Bird).count();
        let cap = if self.group == Group::Stardust { 1 } else { MAX_BIRDS };
        if self.bird_in > 0.0 || birds >= cap {
            return;
        }
        self.bird_in = if self.group == Group::Stardust { self.range(14.0, 26.0) } else { self.range(7.0, 15.0) };
        let dir = self.sign();
        let x = if dir > 0.0 { -8.0 } else { self.width + 8.0 };
        // over the highest ground, low enough to be seen with the crowd
        let y = self.range((self.sky - 70.0).max(8.0), (self.sky - 22.0).max(12.0));
        let mut c = Critter::new(Kind::Bird, x, y, dir);
        c.set(Mode::Move);
        if self.rand() < 0.7 {
            // a Stopper's head is the best seat in the house
            let stoppers: Vec<usize> = (0..world.walkers.len()).filter(|&i| world.walkers[i].state == State::Stopping).collect();
            if !stoppers.is_empty() && self.rand() < 0.75 {
                let p = stoppers[(self.rand() * (stoppers.len() - 1) as f32).round() as usize];
                c.perch = Some(p);
                let w = &world.walkers[p];
                c.target = Some((w.x as f32 + 0.5, w.y as f32 + 1.0 - HEAD));
            } else {
                for _ in 0..12 {
                    let k = (self.rand() * self.floors.len() as f32) as usize;
                    let Some(&(fx, fy)) = self.floors.get(k) else { break };
                    let (tx, ty) = (fx as f32 + 0.5, fy as f32);
                    let open = !(1..30).any(|d| world.terrain.solid(fx, fy - d));
                    if open && crowd(world, tx, ty - 5.0, 30.0, 20.0, None) == 0 && world.terrain.solid(fx, fy) {
                        c.target = Some((tx, ty));
                        break;
                    }
                }
            }
        }
        self.critters.push(c);
    }

    fn update_motes(&mut self, dt: f32, world: &World) {
        let (w, h) = (self.width, self.height);
        for i in 0..self.motes.len() {
            let r = (self.rand(), self.rand(), self.rand());
            let m = &mut self.motes[i];
            m.phase += dt;
            if m.star {
                // slow upward drift with a sway; around again from the bottom
                m.vx += ((m.phase * 0.7).sin() * 2.0 - m.vx) * dt;
                m.vy += (-1.6 - m.vy) * dt;
                if m.y < -4.0 {
                    m.y = h + 4.0;
                    m.x = 8.0 + r.0 * (w - 16.0);
                }
            } else {
                m.timer -= dt;
                if m.timer <= 0.0 {
                    m.timer = 1.5 + r.0 * 2.5;
                    m.goal = (m.home.0 + (r.1 - 0.5) * 50.0, m.home.1 + (r.2 - 0.5) * 30.0);
                }
                let (dx, dy) = (m.goal.0 - m.x, m.goal.1 - m.y);
                m.vx += (dx * 0.6 - m.vx) * dt * 1.2;
                m.vy += (dy * 0.6 - m.vy) * dt * 1.2;
                // shy of Stellars
                for wk in world.walkers.iter().filter(|w| w.is_active()) {
                    let (ex, ey) = (m.x - wk.x as f32, m.y - (wk.y as f32 - 5.0));
                    let d2 = ex * ex + ey * ey;
                    if d2 < 100.0 {
                        let d = d2.sqrt().max(0.5);
                        m.vx += ex / d * 40.0 * dt;
                        m.vy += ey / d * 40.0 * dt;
                    }
                }
                let speed = (m.vx * m.vx + m.vy * m.vy).sqrt();
                if speed > 14.0 {
                    m.vx *= 14.0 / speed;
                    m.vy *= 14.0 / speed;
                }
                // bounce off rock and soil
                if world.terrain.solid((m.x + m.vx * dt * 4.0) as i32, (m.y + m.vy * dt * 4.0) as i32) {
                    m.vx = -m.vx;
                    m.vy = -m.vy;
                    m.goal = m.home;
                }
            }
            m.x = (m.x + m.vx * dt).clamp(-5.0, w + 5.0);
            m.y += m.vy * dt;
            if !m.star {
                m.y = m.y.clamp(2.0, h - 2.0);
            }
        }
    }

    // ---- drawing ----

    /// Draws the critters in world space, with `sp` holding the ambient atlas.
    pub fn draw(&self, q: &mut Vec<Quad>, sp: &Sprites) {
        for &(x, y, age) in &self.slime {
            let fade = (1.0 - age / 17.0).max(0.0);
            let glint = (x * 3.7 + self.time * 1.3).cos().max(0.0).powi(6);
            let h = (0.26 + 0.15 * glint) * fade.sqrt();
            q.push(Quad::rounded(Space::World, x-0.25, y+0.06, 0.5, h, h*0.5, [0.63, 1.0, 0.88, fade*(0.32+0.38*glint)]));
        }
        for c in &self.critters {
            if c.kind == Kind::Worm && c.reveal <= 0.0 {
                continue;
            }
            // a wiggle on its back
            let jx = if c.kind == Kind::Beetle && c.mode == Mode::Flipped { (self.time * 22.0).sin() * 0.3 } else { 0.0 };
            let clip = if c.kind == Kind::Worm { c.reveal } else { 1.0 };
            // Fade the final sliver of the worm's outline into the soil.
            let mut tint = WHITE;
            tint[3] = (clip * 4.0).min(1.0);
            put(q, sp, c.kind.anim(), c.frame, c.x + jx, c.y - c.hop, c.kind.scale(), c.dir < 0.0, tint, clip);
        }
        for m in &self.motes {
            let tw = (m.phase * if m.star { 2.3 } else { 3.1 }).sin() * 0.5 + 0.5;
            if m.star {
                put(q, sp, "glow", 0, m.x, m.y, m.size * (2.2 + 1.2 * tw), false, [1.0, 0.9, 0.6, 0.22 + 0.25 * tw], 1.0);
                let s = m.size * (0.75 + 0.25 * tw) / 1.9;
                put(q, sp, "star", 0, m.x, m.y, s, false, [1.0, 1.0, 1.0, 0.65 + 0.35 * tw], 1.0);
            } else {
                // the glow sits on the tail, behind and below the body
                let (gx, gy) = (m.x - if m.vx < 0.0 { -1.0 } else { 1.0 } * 0.9, m.y + 0.5);
                put(q, sp, "glow", 0, gx, gy, 6.0 + 2.5 * tw, false, [0.7, 1.0, 0.3, 0.20 + 0.22 * tw], 1.0);
                put(q, sp, "glow", 0, gx, gy, 2.2, false, [1.0, 1.0, 0.7, 0.55 + 0.4 * tw], 1.0);
                let f = ((m.phase * 14.0) as usize) % 2;
                put(q, sp, "firefly", f, m.x, m.y, m.size / 2.5, m.vx < 0.0, WHITE, 1.0);
            }
        }
        for h in &self.hearts {
            let grow = (h.age / 0.15).min(1.0);
            let a = ((1.4 - h.age) / 0.4).clamp(0.0, 1.0);
            put(q, sp, "heart", 0, h.x, h.y, 1.7 * (0.5 + 0.5 * grow), false, [1.0, 1.0, 1.0, a], 1.0);
        }
    }
}

/// Pushes frame `i` of animation `id` with its anchor at (x, y), scaled by `mul`, showing only the
/// top `clip` part sitting on the anchor (a worm half out of its hole).
#[allow(clippy::too_many_arguments)]
fn put(q: &mut Vec<Quad>, sp: &Sprites, id: &str, i: usize, x: f32, y: f32, mul: f32, flip: bool, tint: [f32; 4], clip: f32) {
    let Some(a) = sp.anim(id) else { return };
    let Some(f) = a.frames.get(i).or(a.frames.last()) else { return };
    let s = a.scale * mul;
    let (left, mut uv) = if flip { (-(f.off_x + f.w), f.uv.flipped_x()) } else { (f.off_x, f.uv) };
    let (top, h) = (y + f.off_y * s, f.h * s);
    let clip = clip.clamp(0.0, 1.0);
    if clip <= 0.0 {
        return;
    }
    // the bottom of the frame sits at the anchor; keep the top part and slide it down into the ground
    let bottom = top + h;
    let shown = h * clip;
    uv.v1 = uv.v0 + (uv.v1 - uv.v0) * clip;
    let (top, h) = if clip < 1.0 { (bottom - shown, shown) } else { (top, h) };
    q.push(Quad::sprite(Space::World, x + left * s, top, f.w * s, h, f.page, uv, tint));
}

fn dist(c: &Critter, x: f32, y: f32) -> f32 {
    (c.x - x).hypot(c.y - y)
}

/// Active walkers inside the box of half sizes (rx, ry) around (x, y), not counting `skip`.
fn crowd(world: &World, x: f32, y: f32, rx: f32, ry: f32, skip: Option<usize>) -> usize {
    world
        .walkers
        .iter()
        .enumerate()
        .filter(|&(i, w)| Some(i) != skip && w.is_active() && (w.x as f32 - x).abs() < rx && (w.y as f32 - 5.0 - y).abs() < ry)
        .count()
}

fn nearest_walker_x(world: &World, x: f32, y: f32, rx: f32, ry: f32) -> Option<f32> {
    world
        .walkers
        .iter()
        .filter(|w| w.is_active() && (w.x as f32 - x).abs() < rx && (w.y as f32 - 5.0 - y).abs() < ry)
        .map(|w| w.x as f32)
        .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
}

fn digging_near(world: &World, x: f32, y: f32, rx: f32, ry: f32) -> bool {
    world.walkers.iter().any(|w| {
        matches!(w.state, State::Digging { .. } | State::Tunneling { .. }) && (w.x as f32 - x).abs() < rx && (w.y as f32 - y).abs() < ry
    })
}

fn in_water(world: &World, x: i32, y: i32) -> bool {
    world.level.water.iter().any(|r| r.contains(x, y))
}

/// Open flat floor cells: solid with free air above and level neighbours, away from the spawn,
/// the exit and water.
fn find_floors(world: &World) -> Vec<(i32, i32)> {
    let t = &world.terrain;
    let lv = &world.level;
    let (sx, sy) = lv.spawn;
    let e = lv.exit;
    let mut out = Vec::new();
    for x in (8..lv.width - 8).step_by(3) {
        if (x - sx).abs() < 24 || (x >= e.x - 16 && x <= e.x + e.w + 16) {
            continue;
        }
        for y in 14..lv.height {
            let top = |x: i32| t.solid(x, y) && !t.solid(x, y - 1);
            if top(x) && top(x - 3) && top(x + 3) && !(1..14).any(|d| t.solid(x, y - d)) && !in_water(world, x, y - 1) && (y - sy).abs() < 400 {
                out.push((x, y));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(file: &str) -> sim::Level {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/levels").join(file);
        sim::Level::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Plays the stored solution with the critters watching. Returns the critters and the hearts seen.
    fn play(lv: &sim::Level) -> (Ambient, usize, World) {
        let mut world = World::new(lv.clone());
        let mut amb = Ambient::new(&world);
        let mut next = 0;
        let mut hearts = 0;
        while world.tick < 30 * 60 * 4 && world.outcome() == sim::Outcome::Running {
            if lv.solution.get(next).is_some_and(|st| sim::solution::fire(&mut world, st)) {
                next += 1;
            }
            world.step();
            let before = amb.hearts.len();
            amb.update(1.0 / 30.0, &world);
            hearts += amb.hearts.len().saturating_sub(before);
            assert!(amb.critters.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
            assert!(amb.critters.iter().filter(|c| c.kind == Kind::Bird).count() <= MAX_BIRDS);
        }
        (amb, hearts, world)
    }

    #[test]
    fn snail_trail_stays_on_the_floor_and_disappears_after_a_dig() {
        let mut world = World::new(level("001-soft-ground.json"));
        let mut amb = Ambient::new(&world);
        let mut snail = Critter::new(Kind::Snail, 110.0, 160.0, 1.0);
        snail.set(Mode::Move);
        amb.critters = vec![snail];
        for _ in 0..60 {
            amb.update(0.1, &world);
        }
        assert!(amb.slime.len() > 5);
        assert!(amb.slime.iter().all(|&(x,y,_)| x >= 110.0 && x <= amb.critters[0].x && y == 160.0));
        world.terrain.dig_row(110, 116, 160);
        amb.update(0.1, &world);
        assert!(amb.slime.is_empty());
    }

    #[test]
    fn hidden_worm_leaves_the_grass_clear() {
        let mut meadow = Ambient::new(&World::new(level("001-soft-ground.json")));
        meadow.critters.retain(|c| c.kind == Kind::Worm);
        meadow.motes.clear();
        assert!(!meadow.critters.is_empty());
        let mut sprites = Sprites { anims: Default::default(), icons: Default::default(), tick_rate: 30.0, body_scale: 1.0 };
        let frame = crate::sprites::Frame {
            page: render::Page(0), uv: render::Uv::FULL, off_x: -2.0, off_y: -4.0, w: 4.0, h: 4.0, hit: [-2.0, -4.0, 2.0, 0.0],
        };
        sprites.anims.insert("worm".into(), crate::sprites::Anim {
            frames: vec![frame], fps: 1.0, looping: false, loop_range: None, scale: 1.0,
        });
        let mut quads = Vec::new();
        meadow.draw(&mut quads, &sprites);
        assert!(quads.is_empty());
        meadow.critters[0].reveal = 0.1;
        meadow.draw(&mut quads, &sprites);
        assert_eq!(quads.len(), 1);
        assert!(quads[0].color[3] > 0.0 && quads[0].color[3] < 1.0);
    }

    #[test]
    fn every_group_gets_its_critters() {
        let m = Ambient::new(&World::new(level("001-soft-ground.json")));
        assert_eq!(m.group, Group::Meadow);
        assert!(m.critters.iter().any(|c| c.kind == Kind::Worm));
        let c = Ambient::new(&World::new(level("017-ledge-hopper.json")));
        assert_eq!(c.group, Group::Caverns);
        assert!(c.motes.iter().any(|m| !m.star));
        let s = Ambient::new(&World::new(level("031-drifting-isles.json")));
        assert_eq!(s.group, Group::Stardust);
        assert!(s.motes.iter().any(|m| m.star));
    }

    #[test]
    fn critters_watch_a_solution_and_cheer_saves() {
        for file in ["001-soft-ground.json", "003-hold-the-line.json", "016-spring-loaded.json", "031-drifting-isles.json"] {
            let lv = level(file);
            let (_, hearts, world) = play(&lv);
            assert!(world.saved > 0, "{file}");
            assert!(hearts > 0, "{file}: no critter cheered");
        }
    }

    #[test]
    fn same_level_same_critters() {
        let lv = level("004-over-the-edge.json");
        let (a, _, _) = play(&lv);
        let (b, _, _) = play(&lv);
        let pos = |x: &Ambient| x.critters.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>();
        assert_eq!(pos(&a), pos(&b));
    }
}
