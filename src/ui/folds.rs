use super::{list::Row, *};

const FOLD: Duration = Duration::from_millis(240);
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

struct Move {
    from: f32,
    to: f32,
    since: Instant,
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

    /// How much of a group is out, from 0 to 1.
    pub(super) fn share(&self, id: &str) -> f32 {
        match self.moves.get(id) {
            Some(way) => way.from + (way.to - way.from) * gone(way.since),
            None => f32::from(self.is_open(id)),
        }
    }

    pub(super) fn is_seen(&self, id: &str) -> bool {
        self.is_open(id) || self.moves.contains_key(id)
    }

    pub(super) fn reset(&mut self) {
        (self.open, self.hold, self.sought) = (None, None, None);
        self.moves.clear();
        self.scroll.set_offset(Point::default());
    }

    pub(super) fn open(&mut self, id: Option<&str>, still: bool) {
        if self.open.as_deref() == id {
            return;
        }
        let since = Instant::now();
        for (id, to) in [(self.open.clone(), 0.), (id.map(String::from), 1.)] {
            if let Some(id) = id.filter(|_| !still) {
                let from = self.share(&id);
                self.moves.insert(id, Move { from, to, since });
            }
        }
        self.open = id.map(String::from);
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
        part.inside.len() as f32 * ROW * self.share(id)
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
        self.moves.retain(|_, way| way.since.elapsed() < FOLD);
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
            .is_some_and(|hold| hold.since.elapsed() >= FOLD)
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
        let still = cx.reduce_motion();
        let mut folds = std::mem::take(self.folds_mut(side));
        let before = self.parts(side, &folds);
        let opens = !folds.is_open(id);
        let count = if opens { self.jobs_in(id).len() } else { 0 };
        folds.hold(Row::Project(id.into()), &before, count);
        folds.open(opens.then_some(id), still);
        *self.folds_mut(side) = folds;
        cx.notify();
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
