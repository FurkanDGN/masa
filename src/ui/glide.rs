use super::*;

/// A number that glides to its new value whenever it changes.
#[derive(IntoElement)]
pub(super) struct Glide {
    id: ElementId,
    to: f32,
    lasts: Duration,
    draw: Box<dyn Fn(f32) -> AnyElement>,
}

struct Way {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

pub(super) fn glide<E: IntoElement>(
    id: impl Into<ElementId>,
    to: f32,
    lasts: Duration,
    draw: impl Fn(f32) -> E + 'static,
) -> Glide {
    Glide {
        id: id.into(),
        to,
        lasts,
        draw: Box::new(move |now| draw(now).into_any_element()),
    }
}

impl RenderOnce for Glide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (to, lasts) = (self.to, self.lasts);
        let still = cx.reduce_motion();
        let way = window.use_keyed_state(self.id, cx, |_, _| Way {
            from: to,
            to,
            since: None,
        });
        let now = way.update(cx, |way, _| {
            let gone = way.since.map_or(1., |since| {
                (since.elapsed().as_secs_f32() / lasts.as_secs_f32()).min(1.)
            });
            let now = way.from + (way.to - way.from) * ease_out_quint()(gone);
            if gone == 1. {
                way.since = None;
            }
            if way.to == to {
                return now;
            }
            (way.from, way.to) = (now, to);
            way.since = (!still).then(Instant::now);
            if still { to } else { now }
        });
        if way.read(cx).since.is_some() {
            window.request_animation_frame();
        }
        (self.draw)(now)
    }
}
