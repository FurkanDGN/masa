//! Plays a figure: keeps its step and time, and paints it.
use crate::figure::{self, Art, Form, Line, Rgba, Scene, Shape, Spec};
use gpui_kit::{prelude::FluentBuilder as _, *};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const MOVE: f32 = 0.6;
/// How long arrows keep running after the user steps by hand.
const FLOW: Duration = Duration::from_secs(6);
const SPEED: f32 = 110.;

/// The one figure that plays by itself; the others wait for it.
pub type Floor = Rc<Cell<Option<EntityId>>>;

pub struct Show {
    pub spec: Option<Spec>,
    pub at: usize,
    pub playing: bool,
    before: Option<usize>,
    /// It has not had its turn to play yet.
    waiting: bool,
    seen: bool,
    since: Option<Instant>,
    flows_until: Option<Instant>,
    width: f32,
    scenes: HashMap<u32, Rc<Scene>>,
    clock: Option<Task<()>>,
    pictures: Pictures,
    floor: Floor,
    id: EntityId,
}

impl Drop for Show {
    fn drop(&mut self) {
        self.leave_floor();
    }
}

impl Show {
    pub fn new(source: &str, floor: Floor, cx: &mut Context<Self>) -> Self {
        Self {
            spec: Spec::read(source).ok(),
            at: 0,
            playing: false,
            before: None,
            waiting: true,
            seen: false,
            since: None,
            flows_until: None,
            width: 786.,
            scenes: HashMap::new(),
            clock: None,
            pictures: Pictures::default(),
            floor,
            id: cx.entity_id(),
        }
    }

    pub fn steps(&self) -> usize {
        self.spec.as_ref().map_or(0, Spec::steps)
    }

    pub fn is_over(&self) -> bool {
        !self.playing && self.at + 1 == self.steps()
    }

    fn leave_floor(&mut self) {
        if self.floor.get() == Some(self.id) {
            self.floor.set(None);
        }
    }

    fn go(&mut self, step: usize, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.before = Some(self.at);
        self.at = step;
        self.since = Some(now);
        self.flows_until = Some(now + FLOW);
        self.seen = false;
        cx.notify();
    }

    /// The user takes over, so it stops playing by itself.
    pub fn go_to(&mut self, step: usize, cx: &mut Context<Self>) {
        self.pause(cx);
        self.go(step, cx);
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        (self.playing, self.waiting, self.clock) = (false, false, None);
        self.leave_floor();
        cx.notify();
    }

    /// Its question left the screen; it goes on when the user is back.
    pub fn put_off(&mut self) {
        (self.playing, self.waiting, self.clock) = (false, true, None);
        self.leave_floor();
    }

    pub fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            return self.pause(cx);
        }
        let next = if self.is_over() { 0 } else { self.at + 1 };
        self.go(next, cx);
        self.floor.set(Some(self.id));
        self.play(cx);
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        (self.playing, self.waiting) = (true, false);
        let caption = self.spec.as_ref().map_or("", |s| s.caption(self.at));
        let hold = (1800 + 60 * caption.chars().count() as u64).clamp(2400, 7000);
        let timer = cx.background_executor().timer(Duration::from_millis(hold));
        self.clock = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| this.turn_over(cx)).ok();
        }));
    }

    fn turn_over(&mut self, cx: &mut Context<Self>) {
        let another = self.floor.get() != Some(self.id);
        if self.at + 1 >= self.steps() || another || !self.seen {
            self.playing = false;
            // Out of sight: it goes on when the user comes back to it.
            self.waiting = !self.seen && !another && self.at + 1 < self.steps();
            self.leave_floor();
            cx.notify();
            return;
        }
        self.go(self.at + 1, cx);
        self.play(cx);
    }

    fn on_screen(&mut self, cx: &mut Context<Self>) {
        self.seen = true;
        if self.since.is_none() {
            let now = cx.background_executor().now();
            self.since = Some(now);
            self.flows_until = Some(now + FLOW);
        }
        if self.waiting && self.floor.get().is_none() {
            if self.steps() > 1 && !cx.reduce_motion() {
                self.floor.set(Some(self.id));
                self.play(cx);
                cx.notify();
            } else {
                self.waiting = false;
            }
        }
    }

    fn scene(&mut self, width: f32, window: &Window) -> Option<Rc<Scene>> {
        let key = width.round() as u32;
        if let Some(scene) = self.scenes.get(&key) {
            return Some(scene.clone());
        }
        let measure = |text: &str, size: f32, bold: bool| {
            f32::from(shape(text, size, bold, INK, window).width)
        };
        let scene = Rc::new(self.spec.as_ref()?.lay_out(key as f32, &measure));
        if self.scenes.len() > 12 {
            self.scenes.clear();
        }
        self.scenes.insert(key, scene.clone());
        Some(scene)
    }

    /// Shapes as they stand now, how far the arrows have run, and whether anything still moves.
    fn now(&self, scene: &Scene, cx: &App) -> (Vec<Shape>, Option<f32>, bool) {
        let end = &scene.steps[self.at];
        let now = cx.background_executor().now();
        let Some(since) = self.since.filter(|_| !cx.reduce_motion()) else {
            return (end.clone(), None, false);
        };
        let past = now.saturating_duration_since(since).as_secs_f32();
        let flows = self.playing || self.flows_until.is_some_and(|until| now < until);
        let run = (flows && end.iter().any(|s| s.flows)).then_some(past);
        if past >= MOVE {
            return (end.clone(), run, run.is_some());
        }
        let start = self.before.map_or(&scene.intro, |ix| &scene.steps[ix]);
        let moved = ease_in_out(past / MOVE);
        (figure::between(start, end, moved), run, true)
    }
}

/// What the agent drew, as pixels: by name, width and how visible it is.
#[derive(Clone, Default)]
struct Pictures(Rc<RefCell<Drawn>>);

type Drawn = HashMap<(String, u32, u8), Option<Arc<RenderImage>>>;

const SHADES: f32 = 8.;

impl Pictures {
    fn get(&self, art: &Art, wide: f32, alpha: f32, cx: &App) -> Option<Arc<RenderImage>> {
        let wide = (wide.ceil() as u32).clamp(32, 2048).next_power_of_two();
        let shade = (alpha * SHADES).round() as u8;
        let whole = (art.key.clone(), wide, SHADES as u8);
        let mut pictures = self.0.borrow_mut();
        let full = pictures.entry(whole).or_insert_with(|| {
            let renderer = cx.svg_renderer();
            let svg = renderer.parse_svg(art.svg.as_bytes()).ok()?;
            let high = (wide as f32 / art.ratio).round().max(1.) as i32;
            let pixels = size(DevicePixels(wide as i32), DevicePixels(high));
            renderer
                .render_parsed(&svg, SvgSize::ExactSize(pixels))
                .ok()
        });
        let full = full.clone()?;
        let dimmed = pictures
            .entry((art.key.clone(), wide, shade))
            .or_insert_with(|| {
                let pixels = full.size(0);
                let mut bytes = full.as_bytes(0)?.to_vec();
                for pixel in bytes.as_chunks_mut::<4>().0 {
                    pixel[3] = (pixel[3] as f32 * shade as f32 / SHADES) as u8;
                }
                let (wide, high) = (pixels.width.0 as u32, pixels.height.0 as u32);
                let buffer = image::RgbaImage::from_raw(wide, high, bytes)?;
                Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
            });
        dimmed.clone()
    }
}

fn paint_art(
    art: &Art,
    around: Bounds<Pixels>,
    alpha: f32,
    pictures: &Pictures,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(ink) = art.ink {
        let (path, svg) = (art.key.clone().into(), Some(art.svg.as_bytes()));
        let still = TransformationMatrix::unit();
        window
            .paint_svg(around, path, svg, still, color(ink, alpha), cx)
            .ok();
        return;
    }
    let wide = f32::from(around.size.width) * window.scale_factor();
    if let Some(picture) = pictures.get(art, wide, alpha, cx) {
        window
            .paint_image(around, around, Corners::default(), picture, 0, false)
            .ok();
    }
}

const INK: Rgba = [1.; 4];

fn color([r, g, b, a]: Rgba, alpha: f32) -> Hsla {
    Rgba8 {
        r,
        g,
        b,
        a: a * alpha,
    }
    .into()
}

use gpui_kit::Rgba as Rgba8;

fn shape(text: &str, size: f32, bold: bool, ink: Rgba, window: &Window) -> ShapedLine {
    let mut font = window.text_style().font();
    font.weight = if bold {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    let run = TextRun {
        len: text.len(),
        font,
        color: color(ink, 1.),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = SharedString::from(text.to_string());
    window
        .text_system()
        .shape_line(text, px(size), &[run], None)
}

/// The moving part of a figure. `whole` fills the space it is given.
pub fn paper(show: &Entity<Show>, whole: bool, window: &Window, cx: &mut App) -> impl IntoElement {
    let height = show.update(cx, |show, _| {
        let width = show.width;
        show.scene(width, window).map_or(0., |scene| scene.height)
    });
    let show = show.clone();
    let place = {
        let show = show.clone();
        move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let (wide, high) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            show.update(cx, |show, cx| {
                if !whole {
                    if (show.width - wide).abs() > 0.5 && wide > 0. {
                        show.width = wide;
                        window.request_animation_frame();
                    }
                    return show.scene(wide, window).map(|scene| (scene, 1.));
                }
                let mut scales = (4..=22).rev().map(|tenths| tenths as f32 / 10.);
                let _ = &cx;
                scales.find_map(|scale| {
                    let scene = show.scene(wide / scale, window)?;
                    (scene.height * scale <= high || scale <= 0.4).then_some((scene, scale))
                })
            })
        }
    };
    canvas(place, move |bounds, scene, window, cx| {
        let Some((scene, scale)) = scene else {
            return;
        };
        if !window.content_mask().bounds.intersects(&bounds) {
            return;
        }
        show.update(cx, |show, cx| show.on_screen(cx));
        let (shapes, run, moving) = show.read(cx).now(&scene, cx);
        let pictures = show.read(cx).pictures.clone();
        let left_over = (bounds.size.height - px(scene.height * scale)).max(px(0.));
        let down = if whole { left_over / 2. } else { px(0.) };
        let origin = bounds.origin + point(px(0.), down);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for shape in &shapes {
                paint(shape, run, (origin, scale), &pictures, window, cx);
            }
        });
        if moving {
            window.request_animation_frame();
        }
    })
    .w_full()
    .map(|this| match whole {
        true => this.h_full(),
        false => this.h(px(height)),
    })
}

fn paint(
    shape: &Shape,
    run: Option<f32>,
    (origin, scale): (Point<Pixels>, f32),
    pictures: &Pictures,
    window: &mut Window,
    cx: &mut App,
) {
    if shape.alpha <= 0.01 {
        return;
    }
    let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
    if let Form::Curve(head) = shape.form {
        let ink = color(shape.border, shape.alpha);
        let p = &shape.at;
        let mut path = PathBuilder::stroke(px(2. * scale));
        path.move_to(at(p[0], p[1]));
        path.cubic_bezier_to(at(p[6], p[7]), at(p[2], p[3]), at(p[4], p[5]));
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
        let length: f32 = (0..10)
            .map(|ix| {
                let (a, b) = (
                    shape.along(ix as f32 / 10.),
                    shape.along((ix + 1) as f32 / 10.),
                );
                (b.0 - a.0).hypot(b.1 - a.1)
            })
            .sum();
        if head && length > 1. {
            let (tip, back) = (shape.along(1.), shape.along(1. - (6. / length).min(0.5)));
            let far = (tip.0 - back.0).hypot(tip.1 - back.1).max(0.01);
            let (dx, dy) = ((tip.0 - back.0) / far, (tip.1 - back.1) / far);
            let corner = |side: f32| at(tip.0 - dx * 8. - dy * side, tip.1 - dy * 8. + dx * side);
            let mut path = PathBuilder::fill();
            path.move_to(at(tip.0 + dx * 2., tip.1 + dy * 2.));
            path.line_to(corner(5.5));
            path.line_to(corner(-5.5));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        }
        if let Some(run) = run.filter(|_| shape.flows && length > 1.) {
            let count = (length / 70.).ceil().max(1.);
            for ix in 0..count as usize {
                let way = (run * SPEED / length + ix as f32 / count).fract();
                let (x, y) = shape.along(way);
                let fade = (way.min(1. - way) * 6.).min(1.);
                let dot = Bounds::centered_at(at(x, y), size(px(8. * scale), px(8. * scale)));
                let ink = color([0.75, 0.87, 1., 1.], shape.alpha * fade);
                window.paint_quad(fill(dot, ink).corner_radii(px(4. * scale)));
            }
        }
        return;
    }
    let [x, y, w, h, ..] = shape.at;
    let around = Bounds::new(at(x, y), size(px(w * scale), px(h * scale)));
    let round = match shape.form {
        Form::Box(radius) => radius.min(w / 2.).min(h / 2.),
        _ => w.min(h) / 2.,
    };
    if shape.fill[3] > 0. || shape.border[3] > 0. {
        // Whatever runs behind a dimmed box must not show through it.
        if shape.fill[3] == 1. && shape.alpha < 1. {
            let hidden = (shape.alpha / figure::DIM).min(1.);
            let under = fill(around, color(figure::PAPER, hidden));
            window.paint_quad(under.corner_radii(px(round * scale)));
        }
        let border = if shape.border[3] > 0. {
            1.5 * scale
        } else {
            0.
        };
        window.paint_quad(quad(
            around,
            px(round * scale),
            color(shape.fill, shape.alpha),
            px(border),
            color(shape.border, shape.alpha),
            BorderStyle::default(),
        ));
    }
    let tall: f32 = shape.lines.iter().map(Line::tall).sum();
    let inset = if matches!(shape.form, Form::Box(_)) && !shape.centered {
        16.
    } else {
        0.
    };
    let mut top = match shape.centered {
        true => y + (h - tall) / 2.,
        false => y + inset,
    };
    for line in &shape.lines {
        let mut ink = line.color;
        ink[3] *= shape.alpha;
        let row = line.tall();
        if let Some(art) = &line.art {
            let left = match shape.centered {
                true => x + (w - line.size) / 2.,
                false => x + inset,
            };
            let sides = size(px(line.size * scale), px(line.size / art.ratio * scale));
            let around = Bounds::new(at(left, top), sides);
            paint_art(art, around, shape.alpha, pictures, window, cx);
            top += row;
            continue;
        }
        let text = self::shape(&line.text, line.size * scale, line.bold, ink, window);
        let left = match shape.centered {
            true => x + (w - f32::from(text.width) / scale) / 2.,
            false => x + inset,
        };
        text.paint(
            at(left, top),
            px(row * scale),
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
        top += row;
    }
}
