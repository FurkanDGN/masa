use super::{list::Row, *};

const FOLD: Duration = Duration::from_millis(240);
/// Points per second, the same for every group however many chats it has.
const SPEED: f32 = 1500.;
/// The last stretch of the way, on which a group slows down.
const BRAKE: f32 = 90.;
pub(super) const ROW: f32 = 32.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Side {
    Left,
    Right,
}

/// A row, and below it the rows of its group while any of them can be seen.
pub(super) struct Part {
    pub(super) row: Row,
    pub(super) high: f32,
    pub(super) inside: Vec<Row>,
}

impl From<Row> for Part {
    fn from(row: Row) -> Self {
        Self {
            row,
            high: ROW,
            inside: Vec::new(),
        }
    }
}

/// The edge of a group on its way, in points below its head.
struct Move {
    from: f32,
    to: f32,
    since: Instant,
}

impl Move {
    fn now(&self) -> f32 {
        let way = self.to - self.from;
        self.from + way.signum() * gone_way(way.abs(), self.since.elapsed().as_secs_f32())
    }

    fn is_over(&self) -> bool {
        self.now() == self.to
    }
}

fn gone_way(whole: f32, seconds: f32) -> f32 {
    let brake = whole.min(BRAKE);
    let steady = (whole - brake) / SPEED;
    if seconds <= steady {
        return seconds * SPEED;
    }
    let slow = 2. * brake / SPEED;
    let left = (1. - (seconds - steady) / slow).max(0.);
    whole - brake * left * left
}

/// Keeps the pressed row in its place on the screen while the list moves around it.
struct Hold {
    row: Row,
    from: f32,
    to: f32,
    since: Instant,
}

/// The groups of a list; at most one of them is open.
#[derive(Default)]
pub(super) struct Folds {
    open: Option<String>,
    moves: HashMap<String, Move>,
    hold: Option<Hold>,
    sought: Option<Row>,
    pub(super) scroll: ScrollHandle,
}

fn gone(since: Instant) -> f32 {
    let gone = since.elapsed().as_secs_f32() / FOLD.as_secs_f32();
    ease_out_quint()(gone.min(1.))
}

impl Folds {
    pub(super) fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    pub(super) fn is_seen(&self, id: &str) -> bool {
        self.is_open(id) || self.moves.contains_key(id)
    }

    pub(super) fn reset(&mut self) {
        (self.open, self.hold, self.sought) = (None, None, None);
        self.moves.clear();
        self.scroll.set_offset(Point::default());
    }

    /// Opens a group with so many chats and closes the other one.
    pub(super) fn open(&mut self, id: Option<&str>, count: usize, parts: &[Part], high: f32) {
        if self.open.as_deref() == id {
            return;
        }
        let since = Instant::now();
        if let Some(old) = self.open.clone() {
            let head = Row::Project(old.clone());
            let part = parts.iter().find(|part| part.row == head);
            let out = part.map_or(0., |part| self.inside_high(part));
            // What is below the edge of the list would only delay the closing.
            let top = self.top_of(&head, parts).unwrap_or_default() + ROW;
            let seen = high - top - f32::from(self.scroll.offset().y);
            let from = out.min(seen.clamp(0., high));
            self.moves.insert(
                old,
                Move {
                    from,
                    to: 0.,
                    since,
                },
            );
        }
        if let Some(id) = id {
            let from = self.moves.get(id).map_or(0., Move::now);
            let to = (count as f32 * ROW).min(high);
            self.moves.insert(id.into(), Move { from, to, since });
        }
        self.open = id.map(String::from);
    }

    pub(super) fn end_moves(&mut self) {
        self.moves.clear();
    }

    /// Brings a row into sight.
    pub(super) fn seek(&mut self, row: Option<Row>) {
        (self.sought, self.hold) = (row, None);
    }

    pub(super) fn hold(&mut self, row: Row, parts: &[Part], count: usize) {
        let Some(top) = self.top_of(&row, parts) else {
            return;
        };
        let from = top + f32::from(self.scroll.offset().y);
        let high = f32::from(self.scroll.bounds().size.height);
        // The pressed row moves only when its chats would open out of sight.
        let wanted = (count.min(2) + 1) as f32 * ROW;
        let to = from.min(high - wanted).max(0.);
        let since = Instant::now();
        (self.sought, self.hold) = (
            None,
            Some(Hold {
                row,
                from,
                to,
                since,
            }),
        );
    }

    fn inside_high(&self, part: &Part) -> f32 {
        let Row::Project(id) = &part.row else {
            return 0.;
        };
        let whole = part.inside.len() as f32 * ROW;
        match self.moves.get(id) {
            Some(way) => way.now().min(whole),
            None => whole * f32::from(self.is_open(id)),
        }
    }

    fn whole_high(&self, parts: &[Part]) -> f32 {
        parts.iter().map(|p| p.high + self.inside_high(p)).sum()
    }

    fn top_of(&self, row: &Row, parts: &[Part]) -> Option<f32> {
        let mut top = 0.;
        for part in parts {
            if part.row == *row {
                return Some(top);
            }
            top += part.high;
            if let Some(ix) = part.inside.iter().position(|inner| inner == row) {
                return Some(top + ix as f32 * ROW);
            }
            top += self.inside_high(part);
        }
        None
    }

    /// Moves the list on; true while another frame is needed.
    pub(super) fn step(&mut self, parts: impl Fn(&Self) -> Vec<Part>) -> bool {
        self.moves.retain(|_, way| !way.is_over());
        let moving = !self.moves.is_empty();
        if self.hold.is_none() && self.sought.is_none() {
            return moving;
        }
        let high = f32::from(self.scroll.bounds().size.height);
        if high <= 0. {
            return true;
        }
        let parts = parts(self);
        let whole = self.whole_high(&parts);
        let now = f32::from(self.scroll.offset().y);
        let mut to = now;
        if let Some(hold) = &self.hold {
            if let Some(top) = self.top_of(&hold.row, &parts) {
                to = hold.from + (hold.to - hold.from) * gone(hold.since) - top;
            }
        } else if let Some(row) = &self.sought
            && let Some(top) = self.top_of(row, &parts)
            && (top + now < 0. || top + now + ROW > high)
        {
            to = (high - ROW) / 2. - top;
        }
        let to = to.clamp(-(whole - high).max(0.), 0.);
        self.scroll.set_offset(point(px(0.), px(to)));
        if self
            .hold
            .as_ref()
            .is_some_and(|hold| !moving && hold.since.elapsed() >= FOLD)
        {
            self.hold = None;
        }
        if !moving {
            self.sought = None;
        }
        moving || self.hold.is_some()
    }
}

impl Workspace {
    pub(super) fn folds(&self, side: Side) -> &Folds {
        match side {
            Side::Left => &self.rail_folds,
            Side::Right => &self.recents.folds,
        }
    }

    fn folds_mut(&mut self, side: Side) -> &mut Folds {
        match side {
            Side::Left => &mut self.rail_folds,
            Side::Right => &mut self.recents.folds,
        }
    }

    fn parts(&self, side: Side, folds: &Folds) -> Vec<Part> {
        match side {
            Side::Left => self.rail_parts(folds),
            Side::Right => self.recent_parts(folds),
        }
    }

    /// The names of the open groups in the left and in the right list.
    pub fn open_groups(&self) -> [Option<&str>; 2] {
        [Side::Left, Side::Right].map(|side| {
            let id = self.folds(side).open.as_deref()?;
            Some(self.shelf.project(id)?.name.as_str())
        })
    }

    pub(super) fn step_folds(&mut self, window: &mut Window) {
        for side in [Side::Left, Side::Right] {
            let mut folds = std::mem::take(self.folds_mut(side));
            let moving = folds.step(|folds| self.parts(side, folds));
            *self.folds_mut(side) = folds;
            if moving {
                window.request_animation_frame();
            }
        }
    }

    pub(super) fn toggle_group(&mut self, side: Side, id: &str, cx: &mut Context<Self>) {
        let opens = !self.folds(side).is_open(id);
        let parts = self.parts(side, self.folds(side));
        let count = if opens { self.count_in(side, id) } else { 0 };
        let row = Row::Project(id.into());
        self.folds_mut(side).hold(row, &parts, count);
        self.open_group(side, opens.then_some(id), cx);
    }

    pub(super) fn open_group(&mut self, side: Side, id: Option<&str>, cx: &mut Context<Self>) {
        let count = id.map_or(0, |id| self.count_in(side, id));
        let parts = self.parts(side, self.folds(side));
        let folds = self.folds_mut(side);
        let high = f32::from(folds.scroll.bounds().size.height);
        folds.open(id, count, &parts, high);
        if cx.reduce_motion() {
            folds.end_moves();
        }
        cx.notify();
    }

    /// Pinned chats stand above the groups of the left list.
    fn count_in(&self, side: Side, id: &str) -> usize {
        let apart = |job: &&Job| side == Side::Left && self.shelf.is_pinned(&job.id);
        let jobs = self.jobs_in(id).into_iter();
        jobs.filter(|job| !apart(job)).count()
    }

    /// The wheel takes over from a list that is still moving.
    pub(super) fn let_scroll(&mut self, side: Side) {
        self.folds_mut(side).seek(None);
    }

    /// The lines of a list; only the rows near the visible part are built.
    pub(super) fn lines(
        &self,
        side: Side,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let folds = self.folds(side);
        let parts = self.parts(side, folds);
        let high = f32::from(window.viewport_size().height);
        let seen = f32::from(folds.scroll.bounds().size.height);
        let most = (folds.whole_high(&parts) - seen).max(0.);
        let gone = (-f32::from(folds.scroll.offset().y)).min(most);
        let first = gone - high / 2.;
        let last = first + high * 2.;
        let mut lines = Vec::new();
        let mut top = 0.;
        for part in parts {
            let inside = folds.inside_high(&part);
            lines.push(self.list_item(side, part.row, part.high, window, cx));
            top += part.high;
            if inside <= 0. {
                continue;
            }
            let from = ((first - top) / ROW).floor().max(0.) as usize;
            let to = ((last.min(top + inside) - top) / ROW).ceil().max(0.) as usize;
            let rows = part.inside.into_iter().enumerate();
            let rows = rows.skip(from).take(to.saturating_sub(from));
            let rows = rows.map(|(ix, row)| {
                let place = div().absolute().left_0().top(px(ix as f32 * ROW));
                place.child(self.list_item(side, row, ROW, window, cx))
            });
            let rows: Vec<_> = rows.collect();
            let group = div().relative().w_full().h(px(inside)).flex_shrink_0();
            lines.push(group.overflow_hidden().children(rows).into_any_element());
            top += inside;
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::{Folds, Part, ROW, Row, SPEED, gone_way};

    #[test]
    fn every_group_opens_at_the_same_speed() {
        for seconds in [0.01, 0.03, 0.05] {
            let (some, many) = (gone_way(200., seconds), gone_way(700., seconds));
            assert!((some - many).abs() < 0.01, "{some} {many}");
        }
        for whole in [0., 32., 90., 700.] {
            assert_eq!(gone_way(whole, 1.), whole);
        }
        let last = gone_way(700., 0.46) - gone_way(700., 0.45);
        assert!(last < SPEED * 0.01, "sonunda yavaşlar");
    }

    #[test]
    fn the_open_group_closes_step_by_step() {
        let parts = ["a", "b"].map(|id| Part {
            inside: vec![Row::NewProject; 10],
            ..Part::from(Row::Project(id.into()))
        });
        let mut folds = Folds::default();
        folds.open(Some("a"), 10, &parts, 600.);
        folds.end_moves();
        assert_eq!(folds.inside_high(&parts[0]), 10. * ROW);
        folds.open(Some("b"), 10, &parts, 600.);
        assert!(folds.inside_high(&parts[0]) > 5. * ROW);
        assert!(folds.inside_high(&parts[1]) < 5. * ROW);
    }
}
