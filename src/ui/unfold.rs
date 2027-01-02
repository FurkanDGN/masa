//! Things that open and close below the line that was pressed.
use super::*;
use gpui_kit::{component::v_flex, prelude::FluentBuilder as _};

/// Everything takes as long, however much there is to open.
pub(super) const FOLD: Duration = Duration::from_millis(190);

pub(super) fn gone(since: Instant) -> f32 {
    let gone = since.elapsed().as_secs_f32() / FOLD.as_secs_f32();
    ease_out_quint()(gone.min(1.))
}

#[derive(Clone, Copy)]
pub(super) struct Move {
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) since: Instant,
}

impl Move {
    pub(super) fn now(&self) -> f32 {
        self.from + (self.to - self.from) * gone(self.since)
    }

    pub(super) fn is_over(&self) -> bool {
        self.since.elapsed() >= FOLD
    }
}

/// How much of something is out, from 0 to 1.
pub(super) fn share(open: bool, way: Option<&Move>) -> f32 {
    let way = way.filter(|way| !way.is_over());
    way.map_or(f32::from(open), Move::now)
}

/// The way from where it is now, if it should be seen moving.
pub(super) fn turn(open: bool, way: Option<&Move>, cx: &App) -> Option<Move> {
    (!cx.reduce_motion()).then(|| Move {
        from: share(!open, way),
        to: f32::from(open),
        since: Instant::now(),
    })
}

/// At least this much of what opens comes into sight.
const REVEAL: f32 = 72.;

/// Shows the upper part of what it holds while that opens or closes.
#[derive(IntoElement)]
pub(super) struct Unfold {
    id: SharedString,
    share: f32,
    reveal: Option<ScrollHandle>,
    inside: AnyElement,
}

pub(super) fn unfold(id: impl Into<SharedString>, share: f32, inside: impl IntoElement) -> Unfold {
    Unfold {
        id: id.into(),
        share,
        reveal: None,
        inside: inside.into_any_element(),
    }
}

impl Unfold {
    /// Scrolls only as far as needed when it would open out of sight.
    pub(super) fn reveal(mut self, scroll: Option<ScrollHandle>) -> Self {
        self.reveal = scroll;
        self
    }
}

fn bring(scroll: &ScrollHandle, bottom: Pixels) {
    let hidden = bottom - scroll.bounds().bottom();
    if hidden > px(0.) {
        let at = scroll.offset();
        let lowest = -scroll.max_offset().y;
        scroll.set_offset(point(at.x, (at.y - hidden).max(lowest).min(at.y)));
    }
}

impl RenderOnce for Unfold {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let high = window.use_keyed_state(self.id, cx, |_, _| Pixels::ZERO);
        let seen = *high.read(cx);
        let moving = self.share < 1.;
        if moving {
            window.request_animation_frame();
        }
        let (share, reveal) = (self.share, self.reveal.filter(|_| moving));
        let measure = canvas(
            move |bounds, _, cx| {
                let whole = bounds.size.height;
                high.update(cx, |high, _| *high = whole);
                if let Some(scroll) = &reveal {
                    bring(scroll, bounds.top() + (whole * share).min(px(REVEAL)));
                }
            },
            |_, _, _, _| {},
        );
        div()
            .w_full()
            .flex_shrink_0()
            .when(moving, |this| this.overflow_hidden().h(seen * self.share))
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .flex_shrink_0()
                    .child(self.inside)
                    .child(measure.absolute().inset_0()),
            )
    }
}
