use gpui_kit::*;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

/// A pause this long ends a scroll that does not say where it starts, like a mouse wheel's.
const PAUSE: Duration = Duration::from_millis(250);

thread_local! {
    /// What the scroll under way moves: a box by its id, or the page.
    static HELD: RefCell<Option<(Option<ElementId>, Instant)>> = const { RefCell::new(None) };
}

fn hold(by: Option<ElementId>) {
    HELD.set(Some((by, Instant::now())));
}

fn vertical(event: &ScrollEvent, window: &Window) -> Pixels {
    let delta = event.delta.pixel_delta(window.line_height());
    match delta.y.abs() >= delta.x.abs() {
        true => delta.y,
        false => px(0.),
    }
}

/// The page around the boxes tells that it is the one that moves.
pub(super) fn page_scrolls(event: &ScrollEvent, window: &Window) {
    if vertical(event, window) != px(0.) {
        hold(None);
    }
}

/// A box that scrolls inside a page that scrolls. Only one of them moves:
/// the one the scroll began on, until it ends.
#[derive(IntoElement)]
pub(super) struct InnerScroll {
    id: ElementId,
    handle: Option<ScrollHandle>,
    ground: Option<(Hsla, Pixels)>,
    body: Div,
}

pub(super) fn inner_scroll(id: impl Into<ElementId>, body: Div) -> InnerScroll {
    InnerScroll {
        id: id.into(),
        handle: None,
        ground: None,
        body,
    }
}

/// How far text melts into the ground where a box goes on out of sight.
const FADE: Pixels = px(36.);

fn melt(handle: ScrollHandle, ground: Hsla, radius: Pixels) -> impl IntoElement {
    // Drawn after the box, when it is known how much of it is out of sight.
    let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        let above = -handle.offset().y;
        let below = handle.max_offset().y - above;
        let size = size(bounds.size.width, FADE.min(bounds.size.height));
        let mut fade = |angle: f32, origin, corners| {
            let from = linear_color_stop(ground, 0.);
            let to = linear_color_stop(ground.opacity(0.), 1.);
            let place = Bounds { origin, size };
            window.paint_quad(fill(place, linear_gradient(angle, from, to)).corner_radii(corners));
        };
        let (round, none) = (radius, px(0.));
        if above > px(1.) {
            fade(
                180.,
                bounds.origin,
                Corners {
                    top_left: round,
                    top_right: round,
                    bottom_left: none,
                    bottom_right: none,
                },
            );
        }
        if below > px(1.) {
            let origin = point(bounds.left(), bounds.bottom() - size.height);
            fade(
                0.,
                origin,
                Corners {
                    top_left: none,
                    top_right: none,
                    bottom_left: round,
                    bottom_right: round,
                },
            );
        }
    };
    canvas(|_, _, _| (), paint)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

impl InnerScroll {
    /// Its ground, and how round its corners are.
    pub fn on(mut self, ground: Hsla, radius: Pixels) -> Self {
        self.ground = Some((ground, radius));
        self
    }

    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl RenderOnce for InnerScroll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = self.handle.unwrap_or_else(|| {
            let key = (self.id.clone(), "scroll");
            let kept = window.use_keyed_state(key, cx, |_, _| ScrollHandle::new());
            kept.read(cx).clone()
        });
        let (id, view) = (self.id.clone(), window.current_view());
        let melt = self
            .ground
            .map(|(ground, radius)| melt(handle.clone(), ground, radius));
        let body = self
            .body
            .id(self.id)
            .overflow_hidden()
            .track_scroll(&handle)
            .on_scroll(move |event, window, cx| {
                if event.touch_phase == TouchPhase::Started {
                    HELD.set(None);
                }
                let by = vertical(event, window);
                let held = HELD.with_borrow(|held| {
                    let held = held.as_ref().filter(|(_, at)| at.elapsed() < PAUSE);
                    held.map(|(by, _)| by.as_ref() == Some(&id))
                });
                let from = handle.offset();
                let to = (from.y + by).clamp(-handle.max_offset().y, px(0.));
                match held {
                    Some(false) => return,
                    None if by == px(0.) || to == from.y => return,
                    _ => {}
                }
                hold(Some(id.clone()));
                cx.stop_propagation();
                if to != from.y {
                    handle.set_offset(point(from.x, to));
                    cx.notify(view);
                }
            });
        div().relative().child(body).children(melt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    struct Page {
        page: ScrollHandle,
        inner: ScrollHandle,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let block = |height| div().flex_shrink_0().w_full().h(px(height));
            let inner = div().flex_shrink_0().w_full().max_h(px(100.));
            div()
                .id("page")
                .size_full()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(&self.page)
                .on_scroll(|event, window, _| page_scrolls(event, window))
                .child(block(50.))
                .child(inner_scroll("inner", inner.child(block(300.))).track(&self.inner))
                .child(block(2000.))
        }
    }

    #[gpui_kit::test]
    fn a_scroll_moves_only_what_it_began_on(cx: &mut TestAppContext) {
        let (page, inner) = (ScrollHandle::new(), ScrollHandle::new());
        let view = Page {
            page: page.clone(),
            inner: inner.clone(),
        };
        let (_, cx) = cx.add_window_view(|_, _| view);
        let mut scroll = |y: f32, by: f32, touch_phase| {
            cx.simulate_event(ScrollEvent {
                position: point(px(20.), px(y)),
                delta: ScrollDelta::Pixels(point(px(0.), px(by))),
                touch_phase,
                ..Default::default()
            });
            cx.run_until_parked();
            (f32::from(page.offset().y), f32::from(inner.offset().y))
        };
        use TouchPhase::{Moved, Started};
        assert_eq!(scroll(100., -50., Started), (0., -50.));
        assert_eq!(scroll(100., -500., Moved), (0., -200.));
        assert_eq!(scroll(100., -30., Moved), (0., -200.), "aynı hareket");
        assert_eq!(scroll(100., -30., Started), (-30., -200.), "kutu bitti");
        assert_eq!(scroll(100., 10., Moved), (-20., -200.), "sayfada başladı");
        assert_eq!(scroll(100., 10., Started), (-20., -190.));
        assert_eq!(scroll(400., -10., Started), (-30., -190.));
        assert_eq!(scroll(60., 10., Moved), (-20., -190.), "kutu altına geldi");
        std::thread::sleep(PAUSE);
        assert_eq!(scroll(60., 10., Moved), (-20., -180.), "yeni hareket");
    }
}
