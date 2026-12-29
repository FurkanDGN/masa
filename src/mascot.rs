//! The little helper: a soft 3D character ray-marched into short loops, no model files needed.
use gpui_kit::RenderImage;
use image::{Delay, Frame, RgbaImage};
use std::{f32::consts::TAU, sync::Arc, time::Duration};

pub const SIZE: u32 = 240;
const FRAMES: usize = 36;
const FRAME: Duration = Duration::from_millis(80);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mood {
    Idle,
    Thinking,
    Happy,
    Asking,
}

impl Mood {
    pub const ALL: [Mood; 4] = [Mood::Idle, Mood::Thinking, Mood::Happy, Mood::Asking];
}

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> V {
    mul(a, 1. / length(a).max(1e-6))
}
fn mix(a: V, b: V, t: f32) -> V {
    add(mul(a, 1. - t), mul(b, t))
}
fn turn(a: f32, b: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    (a * c - b * s, a * s + b * c)
}
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Joins two shapes with a soft seam.
fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * k * 0.25
}
fn ball(p: V, center: V, radius: V) -> f32 {
    let q = sub(p, center);
    let k0 = length([q[0] / radius[0], q[1] / radius[1], q[2] / radius[2]]);
    let r2 = [radius[0].powi(2), radius[1].powi(2), radius[2].powi(2)];
    let k1 = length([q[0] / r2[0], q[1] / r2[1], q[2] / r2[2]]);
    k0 * (k0 - 1.) / k1.max(1e-4)
}
fn limb(p: V, a: V, b: V, radius: f32) -> f32 {
    let (pa, ba) = (sub(p, a), sub(b, a));
    let h = (dot(pa, ba) / dot(ba, ba)).clamp(0., 1.);
    length(sub(pa, mul(ba, h))) - radius
}

const SKIN: V = [1.0, 0.47, 0.31];
const BELLY: V = [1.0, 0.80, 0.66];
const INK: V = [0.10, 0.07, 0.09];

struct Pose {
    lift: f32,
    squash: f32,
    lean: f32,
    look: [f32; 2],
    blink: f32,
    smile: bool,
    hands: [V; 2],
    lamp: V,
    glow: f32,
    sway: f32,
}

impl Pose {
    /// `t` runs from 0 to 1 and joins up with itself.
    fn at(mood: Mood, t: f32) -> Self {
        let wave = |turns: f32| (t * TAU * turns).sin();
        let blink = |at: f32| 1. - smooth(0., 0.035, (t - at).abs());
        let rest = [[-0.60, -0.30, 0.30], [0.60, -0.30, 0.30]];
        let base = Self {
            lift: 0.,
            squash: 0.02 * wave(1.),
            lean: 0.03 * wave(1.),
            look: [0.05 * wave(1.), 0.],
            blink: blink(0.62),
            smile: false,
            hands: rest,
            lamp: [1.0, 0.78, 0.35],
            glow: 0.35,
            sway: 0.05 * wave(1.),
        };
        match mood {
            Mood::Idle => base,
            Mood::Thinking => Self {
                lean: 0.10 + 0.03 * wave(1.),
                look: [0.10 + 0.05 * wave(1.), 0.11],
                hands: [rest[0], [0.34, -0.14 + 0.02 * wave(2.), 0.62]],
                lamp: [0.45, 0.70, 1.0],
                glow: 0.65 + 0.35 * wave(3.),
                sway: 0.09 * wave(2.),
                ..base
            },
            Mood::Happy => {
                let hop = wave(1.5).abs();
                Self {
                    lift: 0.17 * hop,
                    squash: 0.10 * (hop - 0.45),
                    lean: 0.08 * wave(1.),
                    smile: true,
                    hands: [
                        [-0.72, 0.22 + 0.12 * hop, 0.22],
                        [0.72, 0.22 + 0.12 * hop, 0.22],
                    ],
                    lamp: [0.55, 1.0, 0.55],
                    glow: 0.8,
                    sway: 0.14 * wave(2.),
                    ..base
                }
            }
            Mood::Asking => Self {
                lean: -0.10,
                look: [0., 0.03],
                hands: [rest[0], [0.76 + 0.07 * wave(3.), 0.34, 0.24]],
                lamp: [1.0, 0.72, 0.15],
                glow: 0.7 + 0.3 * wave(2.),
                sway: 0.08 * wave(3.),
                ..base
            },
        }
    }

    fn lamp_at(&self) -> V {
        [self.sway * 1.6, 0.98, 0.02]
    }

    /// Into the character's own space: lift, lean and squash undone.
    fn local(&self, p: V) -> V {
        let (x, y) = turn(p[0], p[1] - self.lift + 0.62, self.lean);
        let tall = 1. + self.squash;
        [x * tall.sqrt(), y / tall - 0.62, p[2] * tall.sqrt()]
    }

    /// Distance to the surface and which part it is: 0 body, 1 lamp.
    fn scene(&self, p: V) -> (f32, u8) {
        let p = self.local(p);
        let mut body = blend(
            ball(p, [0., -0.12, 0.], [0.62, 0.56, 0.54]),
            ball(p, [0., 0.16, 0.], [0.50, 0.46, 0.46]),
            0.25,
        );
        for side in [-1., 1.] {
            body = blend(
                body,
                ball(p, [0.25 * side, -0.64, 0.10], [0.19, 0.13, 0.24]),
                0.08,
            );
        }
        for (side, hand) in [-1., 1.].into_iter().zip(self.hands) {
            body = blend(body, limb(p, [0.46 * side, -0.10, 0.10], hand, 0.105), 0.07);
        }
        let stem = limb(p, [0., 0.56, 0.], self.lamp_at(), 0.028);
        body = blend(body, stem, 0.06);
        let lamp = length(sub(p, self.lamp_at())) - 0.115;
        if lamp < body { (lamp, 1) } else { (body, 0) }
    }

    fn normal(&self, p: V) -> V {
        const E: f32 = 0.002;
        let d = |v: V| self.scene(add(p, v)).0;
        unit([
            d([E, 0., 0.]) - d([-E, 0., 0.]),
            d([0., E, 0.]) - d([0., -E, 0.]),
            d([0., 0., E]) - d([0., 0., -E]),
        ])
    }

    /// The face is painted on the front of the body.
    fn paint(&self, p: V) -> (V, f32) {
        let p = self.local(p);
        let belly = smooth(0.36, 0.26, length([p[0], (p[1] + 0.30) * 0.95, 0.]));
        let mut color = mix(SKIN, BELLY, if p[2] > 0. { belly } else { 0. });
        if p[2] <= 0.1 || p[1] < -0.2 {
            return (color, 0.25);
        }
        let side = p[0].signum();
        let cheek = length([(p[0].abs() - 0.36) / 0.09, (p[1] - 0.02) / 0.06, 0.]);
        color = mix(color, [1.0, 0.28, 0.30], 0.55 * smooth(1., 0.4, cheek));
        let (x, y) = (p[0].abs() - 0.20, p[1] - 0.19);
        let mouth_y = p[1] - 0.035 - 3.2 * p[0] * p[0];
        if p[0].abs() < 0.075 && mouth_y.abs() < 0.014 {
            return (INK, 0.);
        }
        if self.smile {
            let arc = y - 0.05 + 7. * x * x;
            if x.abs() < 0.085 && arc.abs() < 0.024 {
                return (INK, 0.);
            }
            return (color, 0.25);
        }
        let open = (1. - 0.92 * self.blink).max(0.08);
        let eye = length([x / 0.088, y / (0.118 * open), 0.]);
        if eye < 1. {
            let (gx, gy) = (x * side - self.look[0] * 0.35, y - self.look[1] * 0.35);
            let shine = length([gx + 0.028, gy - 0.042, 0.]) < 0.028
                || length([gx - 0.026, gy + 0.036, 0.]) < 0.014;
            return (if shine && open > 0.6 { [1.; 3] } else { INK }, 0.);
        }
        (color, 0.25)
    }

    fn shade(&self, origin: V, ray: V) -> [f32; 4] {
        let mut far = 0.;
        let mut near_lamp = f32::MAX;
        let lamp = {
            let l = self.lamp_at();
            let (x, y) = turn(l[0], l[1] + 0.62, -self.lean);
            [x, y - 0.62 + self.lift, l[2]]
        };
        for _ in 0..72 {
            let p = add(origin, mul(ray, far));
            near_lamp = near_lamp.min(length(sub(p, lamp)));
            let (d, part) = self.scene(p);
            if d < 0.0015 {
                return self.light(p, ray, part, lamp);
            }
            far += d * 0.85;
            if far > 7. {
                break;
            }
        }
        let halo = self.glow * smooth(0.34, 0.10, near_lamp) * 0.55;
        [self.lamp[0], self.lamp[1], self.lamp[2], halo]
    }

    fn light(&self, p: V, ray: V, part: u8, lamp: V) -> [f32; 4] {
        let n = self.normal(p);
        let facing = (-dot(n, ray)).max(0.);
        if part == 1 {
            let c = mix(self.lamp, [1.; 3], 0.25 + 0.5 * self.glow * facing);
            return [c[0], c[1], c[2], 1.];
        }
        let (color, gloss) = self.paint(p);
        let key = unit([-0.55, 0.80, 0.75]);
        let wrap = ((dot(n, key) + 0.35) / 1.35).max(0.);
        let sky = 0.5 + 0.5 * n[1];
        let shine = dot(unit(sub(key, ray)), n).max(0.).powf(38.) * gloss;
        let rim = (1. - facing).powi(3) * 0.30;
        let to_lamp = sub(lamp, p);
        let glow =
            self.glow * 0.35 * dot(n, unit(to_lamp)).max(0.) / (0.35 + 6. * dot(to_lamp, to_lamp));
        let mut out = [1.; 4];
        for ix in 0..3 {
            let lit = color[ix] * (0.30 + 0.72 * wrap + 0.16 * sky);
            out[ix] = lit + shine + rim * [1.0, 0.75, 0.7][ix] + self.lamp[ix] * glow;
        }
        out
    }
}

fn render(mood: Mood, t: f32, size: u32) -> RgbaImage {
    let pose = Pose::at(mood, t);
    let origin = [0., 0.30, 4.6];
    RgbaImage::from_fn(size, size, |x, y| {
        let mut sum = [0.; 4];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let u = (x as f32 + dx) / size as f32 * 2. - 1.;
            let v = 1. - (y as f32 + dy) / size as f32 * 2.;
            let ray = unit([u * 0.285, v * 0.285 - 0.028, -1.]);
            let c = pose.shade(origin, ray);
            for ix in 0..3 {
                sum[ix] += c[ix].clamp(0., 1.) * c[3];
            }
            sum[3] += c[3];
        }
        let alpha = sum[3].max(1e-5);
        let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
        image::Rgba([
            byte(sum[0] / alpha),
            byte(sum[1] / alpha),
            byte(sum[2] / alpha),
            byte(sum[3] / 4.),
        ])
    })
}

/// The calm version for the corner of the eye.
pub fn still() -> Arc<RenderImage> {
    let mut image = render(Mood::Idle, 0., SIZE);
    image.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

/// One endless loop, in the blue-first order the window wants.
pub fn animate(mood: Mood) -> Arc<RenderImage> {
    let workers = 6;
    let mut frames: Vec<(usize, RgbaImage)> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    let mine = (worker..FRAMES).step_by(workers);
                    mine.map(|ix| (ix, render(mood, ix as f32 / FRAMES as f32, SIZE)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().unwrap_or_default())
            .collect()
    });
    frames.sort_by_key(|(ix, _)| *ix);
    let frames: Vec<Frame> = frames
        .into_iter()
        .map(|(_, mut image)| {
            image.pixels_mut().for_each(|p| p.0.swap(0, 2));
            Frame::from_parts(image, 0, 0, Delay::from_saturating_duration(FRAME))
        })
        .collect();
    Arc::new(RenderImage::new(frames))
}

/// The app icon: the character on a dark tile, in the shape macOS expects.
pub fn icon() -> RgbaImage {
    const FULL: u32 = 1024;
    const TILE: f32 = 824.;
    let face = render(Mood::Happy, 0.08, 760);
    RgbaImage::from_fn(FULL, FULL, |x, y| {
        let (cx, cy) = (x as f32 - 511.5, y as f32 - 511.5);
        let half = TILE / 2.;
        let power = ((cx / half).abs().powi(5) + (cy / half).abs().powi(5)).powf(0.2);
        let inside = ((1. - power) * half + 0.5).clamp(0., 1.);
        let back = 0.17 - 0.07 * (y as f32 / FULL as f32);
        let mut color = [back * 0.95, back, back * 1.15];
        if (132..892).contains(&x) && (150..910).contains(&y) {
            let p = face.get_pixel(x - 132, y - 150).0;
            let a = f32::from(p[3]) / 255.;
            for ix in 0..3 {
                color[ix] = color[ix] * (1. - a) + f32::from(p[ix]) / 255. * a;
            }
        }
        let byte = |v: f32| (v * 255.).round() as u8;
        image::Rgba([byte(color[0]), byte(color[1]), byte(color[2]), byte(inside)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_is_drawn_inside_the_picture() {
        for mood in Mood::ALL {
            let image = render(mood, 0.33, 48);
            assert_eq!(image.get_pixel(24, 24).0[3], 255, "{mood:?}");
            let edge = (0..48).flat_map(|i| [(i, 0), (i, 47), (0, i), (47, i)]);
            for (x, y) in edge {
                assert_eq!(image.get_pixel(x, y).0[3], 0, "{mood:?} {x},{y}");
            }
        }
    }
}
