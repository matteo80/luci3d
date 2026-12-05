//! Costruzione della geometria del palco a ogni fotogramma (scena piccola: si rifà da zero).
//!
//! Coordinate in metri: x verso destra, y verso l'alto, z verso il pubblico.
//! Il piano del palco è a y = 0, il fondale a z = -profondità/2, la platea a y = -RISER.

use crate::model::fixture::{Fixture, FixtureState, Mount, Role};
use crate::model::Project;
use glam::Vec3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

const RISER: f32 = 0.6;

fn v(p: Vec3, n: Vec3, c: [f32; 4]) -> Vertex {
    Vertex { pos: p.to_array(), normal: n.to_array(), color: c }
}

/// Base ortonormale con `f` come asse
fn basis(f: Vec3) -> (Vec3, Vec3) {
    let a = if f.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let r = f.cross(a).normalize();
    let u = r.cross(f).normalize();
    (r, u)
}

/// Parallelepipedo centrato in `c`, assi `ax` (già scalati alle mezze dimensioni)
fn boxed(out: &mut Vec<Vertex>, c: Vec3, ax: [Vec3; 3], col: [f32; 3]) {
    let col = [col[0], col[1], col[2], 1.0];
    for (i, sign) in [(0usize, 1.0f32), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)] {
        let n = ax[i] * sign;
        let (a, b) = (ax[(i + 1) % 3], ax[(i + 2) % 3]);
        let fc = c + n;
        let p = [fc - a - b, fc + a - b, fc + a + b, fc - a + b];
        let nn = n.normalize();
        for k in [0, 1, 2, 0, 2, 3] {
            out.push(v(p[k], nn, col));
        }
    }
}

fn aabb(out: &mut Vec<Vertex>, min: Vec3, max: Vec3, col: [f32; 3]) {
    let c = (min + max) * 0.5;
    let h = (max - min) * 0.5;
    boxed(out, c, [Vec3::X * h.x, Vec3::Y * h.y, Vec3::Z * h.z], col);
}

/// Disco/ellisse a ventaglio: centro con `c_in`, bordo con `c_out`
fn fan(out: &mut Vec<Vertex>, seg: usize, c: Vec3, a: Vec3, b: Vec3, n: Vec3, c_in: [f32; 4], c_out: [f32; 4]) {
    for i in 0..seg {
        let t0 = i as f32 / seg as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / seg as f32 * std::f32::consts::TAU;
        let p0 = c + a * t0.cos() + b * t0.sin();
        let p1 = c + a * t1.cos() + b * t1.sin();
        out.push(v(c, n, c_in));
        out.push(v(p0, n, c_out));
        out.push(v(p1, n, c_out));
    }
}

/// Dove il fascio colpisce: palco, fondale o platea. Restituisce (distanza, normale del piano).
fn hit(p: Vec3, d: Vec3, stage: [f32; 3]) -> Option<(f32, Vec3)> {
    let [w, h, dep] = stage;
    let mut best: Option<(f32, Vec3)> = None;
    let mut consider = |t: f32, n: Vec3, ok: &dyn Fn(Vec3) -> bool| {
        if t > 0.05 && ok(p + d * t) && best.map(|b| t < b.0).unwrap_or(true) {
            best = Some((t, n));
        }
    };
    if d.y < -1e-3 {
        consider(-p.y / d.y, Vec3::Y, &|q| q.x.abs() <= w / 2.0 + 0.01 && q.z.abs() <= dep / 2.0 + 0.01);
        consider((-RISER - p.y) / d.y, Vec3::Y, &|q| q.z > dep / 2.0);
    }
    if d.z < -1e-3 {
        consider((-dep / 2.0 - p.z) / d.z, Vec3::Z, &|q| q.x.abs() <= w / 2.0 + 1.0 && q.y >= 0.0 && q.y <= h + 1.5);
    }
    best
}

fn strobe_on(s: &FixtureState, time_s: f64) -> bool {
    if s.strobe <= 0.05 {
        return true;
    }
    let hz = 1.0 + s.strobe as f64 * 15.0;
    (time_s * hz).fract() <= 0.3
}

fn is_fog(f: &Fixture) -> bool {
    f.roles.iter().all(|r| *r == Role::Fog)
}

fn is_head(f: &Fixture) -> bool {
    f.roles.contains(&Role::Pan) || f.roles.contains(&Role::Tilt)
}

/// Riempie `lit` (superfici) e `add` (luce additiva); `seg` = spicchi di fasci e cerchi.
/// I vettori si riusano da un fotogramma all'altro per non riallocare.
#[allow(clippy::too_many_arguments)]
pub fn build(
    project: &Project,
    dmx: &[u8],
    time_s: f64,
    eye: Vec3,
    selected: Option<usize>,
    base_haze: f32,
    seg: usize,
    lit: &mut Vec<Vertex>,
    add: &mut Vec<Vertex>,
) {
    let [w, h, dep] = project.stage;
    lit.clear();
    add.clear();

    // Palco, fondale, platea
    aabb(lit, Vec3::new(-w / 2.0, -RISER, -dep / 2.0), Vec3::new(w / 2.0, 0.0, dep / 2.0), [0.035, 0.032, 0.03]);
    aabb(lit, Vec3::new(-w / 2.0 - 1.0, -RISER, -dep / 2.0 - 0.2), Vec3::new(w / 2.0 + 1.0, h + 1.5, -dep / 2.0), [0.02, 0.02, 0.025]);
    aabb(lit, Vec3::new(-w * 1.5, -RISER - 0.1, dep / 2.0), Vec3::new(w * 1.5, -RISER, dep / 2.0 + 10.0), [0.004, 0.004, 0.005]);

    // Americane: una per ogni fila di luci appese
    let mut rows: Vec<(i32, i32)> = project
        .fixtures
        .iter()
        .filter(|f| f.effective_mount() == Mount::Truss && !is_fog(f))
        .map(|f| ((f.pos[1] * 10.0).round() as i32, (f.pos[2] * 10.0).round() as i32))
        .collect();
    rows.sort();
    rows.dedup();
    let truss = [0.16, 0.16, 0.17];
    for (yi, zi) in rows {
        let y = yi as f32 / 10.0 + 0.2;
        let z = zi as f32 / 10.0;
        let half = w / 2.0 + 0.4;
        for dy in [-0.12f32, 0.12] {
            for dz in [-0.12f32, 0.12] {
                aabb(lit, Vec3::new(-half, y + dy - 0.025, z + dz - 0.025), Vec3::new(half, y + dy + 0.025, z + dz + 0.025), truss);
            }
        }
        for x in [-half, half] {
            aabb(lit, Vec3::new(x - 0.15, 0.0, z - 0.15), Vec3::new(x + 0.15, y + 0.15, z + 0.15), truss);
        }
    }

    // Aste: treppiede con palo fino alla luce
    for f in project.fixtures.iter().filter(|f| f.effective_mount() == Mount::Stand && !is_fog(f)) {
        let p = Vec3::from(f.pos);
        let top = (p.y - 0.15).max(0.3);
        aabb(lit, Vec3::new(p.x - 0.025, 0.0, p.z - 0.025), Vec3::new(p.x + 0.025, top, p.z + 0.025), truss);
        aabb(lit, Vec3::new(p.x - 0.12, top - 0.03, p.z - 0.05), Vec3::new(p.x + 0.12, top, p.z + 0.05), truss);
        for k in 0..3 {
            let a = k as f32 * std::f32::consts::TAU / 3.0;
            let foot = Vec3::new(p.x + a.cos() * 0.45, 0.0, p.z + a.sin() * 0.45);
            let knee = Vec3::new(p.x, 0.55f32.min(top), p.z);
            let mid = (foot + knee) * 0.5;
            let d = knee - foot;
            let (r, u) = basis(d.normalize());
            boxed(lit, mid, [r * 0.015, u * 0.015, d * 0.5], truss);
        }
    }
    // Pavimento: piccola base sotto la luce
    for f in project.fixtures.iter().filter(|f| f.effective_mount() == Mount::Floor && !is_fog(f)) {
        let p = Vec3::from(f.pos);
        if p.y > 0.05 {
            aabb(lit, Vec3::new(p.x - 0.15, 0.0, p.z - 0.15), Vec3::new(p.x + 0.15, (p.y - 0.12).max(0.02), p.z + 0.15), [0.05, 0.05, 0.055]);
        }
    }

    let states: Vec<FixtureState> = project.fixtures.iter().map(|f| f.state(dmx)).collect();
    let fog = states.iter().map(|s| s.fog).fold(0.0f32, f32::max);
    // Foschia di base della sala (cursore) più quella della macchina del fumo
    let haze = base_haze + 1.2 * fog;

    for (i, (f, s)) in project.fixtures.iter().zip(&states).enumerate() {
        let p = Vec3::from(f.pos);
        let body = if selected == Some(i) { [0.22, 0.2, 0.12] } else { [0.05, 0.05, 0.055] };
        if is_fog(f) {
            // Macchina del fumo: scatola sul pavimento con ugello
            aabb(lit, p + Vec3::new(-0.25, -0.15, -0.18), p + Vec3::new(0.25, 0.15, 0.18), body);
            let toward = if p.x > 0.0 { -1.0 } else { 1.0 };
            aabb(lit, p + Vec3::new(toward * 0.25, -0.04, -0.04), p + Vec3::new(toward * 0.35, 0.04, 0.04), [0.1, 0.1, 0.1]);
            if s.fog > 0.01 {
                fog_puffs(add, seg, p, toward, s.fog, w, time_s, eye);
            }
            continue;
        }
        let d = Vec3::from(crate::ui::stage::beam_dir(f, s)).normalize();
        let (r, u) = basis(d);
        let head = is_head(f);
        if head {
            aabb(lit, p + Vec3::new(-0.18, 0.12, -0.15), p + Vec3::new(0.18, 0.25, 0.15), body);
        }
        // Corpo orientato come il fascio
        let len = if head { 0.22 } else { 0.18 };
        let rad = if head { 0.13 } else { 0.12 };
        boxed(lit, p, [r * rad, u * rad, d * len], body);

        let on = s.intensity * if strobe_on(s, time_s) { 1.0 } else { 0.0 };
        let col = s.rgb;
        // Lente
        let lens_c = p + d * (len + 0.005);
        let lens = if on > 0.01 {
            [0.2 + col[0] * on * 3.0, 0.2 + col[1] * on * 3.0, 0.2 + col[2] * on * 3.0, 1.0]
        } else {
            [0.02, 0.02, 0.025, 1.0]
        };
        fan(lit, seg, lens_c, r * (rad * 0.85), u * (rad * 0.85), Vec3::ZERO, lens, lens);
        if on < 0.01 {
            continue;
        }

        // Fascio: cono aperto con normali radiali
        let half_angle = if head { 7f32 } else { 12f32 }.to_radians();
        let (t, n_plane) = hit(lens_c, d, project.stage).unwrap_or((25.0, Vec3::ZERO));
        let t = t.min(25.0);
        let r0 = rad * 0.8;
        let r1 = r0 + t * half_angle.tan();
        let a0 = on * 0.16 * haze;
        let a1 = on * 0.03 * haze;
        for k in 0..seg {
            let t0 = k as f32 / seg as f32 * std::f32::consts::TAU;
            let t1 = (k + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            let (n0, n1) = (r * t0.cos() + u * t0.sin(), r * t1.cos() + u * t1.sin());
            let (s0, s1) = (lens_c + n0 * r0, lens_c + n1 * r0);
            let (e0, e1) = (lens_c + d * t + n0 * r1, lens_c + d * t + n1 * r1);
            let c0 = [col[0], col[1], col[2], a0];
            let c1 = [col[0], col[1], col[2], a1];
            for (pp, nn, cc) in [(s0, n0, c0), (e0, n0, c1), (e1, n1, c1), (s0, n0, c0), (e1, n1, c1), (s1, n1, c0)] {
                add.push(v(pp, nn, cc));
            }
        }
        // Chiazza dove il fascio colpisce
        if n_plane != Vec3::ZERO {
            let c = lens_c + d * t + n_plane * 0.01;
            let cosv = d.dot(n_plane).abs().max(0.2);
            let along = (d - n_plane * d.dot(n_plane)).normalize_or_zero();
            let (a_ax, b_ax) = if along == Vec3::ZERO {
                let (pr, pu) = basis(n_plane);
                (pr * r1, pu * r1)
            } else {
                (along * (r1 / cosv), n_plane.cross(along).normalize() * r1)
            };
            let k = on * 0.9;
            fan(add, seg, c, a_ax, b_ax, Vec3::ZERO, [col[0], col[1], col[2], k], [col[0], col[1], col[2], 0.0]);
        }
    }
}

/// Sbuffi di fumo: dischi rivolti alla camera che si allontanano dalla macchina e si allargano
#[allow(clippy::too_many_arguments)]
fn fog_puffs(add: &mut Vec<Vertex>, seg: usize, p: Vec3, toward: f32, level: f32, w: f32, time_s: f64, eye: Vec3) {
    const N: usize = 18;
    for j in 0..N {
        let ph = ((time_s * 0.12 + j as f64 / N as f64).fract()) as f32;
        let wobble = ((j as f32 * 2.3 + time_s as f32 * 0.4).sin()) * 0.4;
        let c = p + Vec3::new(toward * ph * w * 0.55, 0.15 + ph * 1.4, wobble + ph * 0.8);
        let radius = 0.35 + ph * 1.8;
        let a = level * 0.05 * (std::f32::consts::PI * ph).sin();
        let to_eye = (eye - c).normalize();
        let (r, u) = basis(to_eye);
        let g = [0.55, 0.57, 0.62];
        fan(add, seg, c, r * radius, u * radius, Vec3::ZERO, [g[0], g[1], g[2], a], [g[0], g[1], g[2], 0.0]);
    }
}
