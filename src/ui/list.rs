//! The list of areas, projects and jobs in the rail, and moving through it with the keyboard.
use super::*;
use crate::{
    catalog::fold,
    shelf::{Project, Shelf, Sort, put_at},
    texts::to_user,
};

/// How many jobs of a project show until the rest is asked for.
const SHOWN: usize = 8;

/// The area on screen: pinned jobs, then every project with the rest of its jobs.
struct Listing<'a> {
    pinned: Vec<&'a Job>,
    projects: Vec<(&'a Project, Vec<&'a Job>)>,
}

impl Listing<'_> {
    fn project_ids(&self) -> Vec<String> {
        self.projects.iter().map(|(p, _)| p.id.clone()).collect()
    }

    fn job_ids(&self, project: &str) -> Vec<String> {
        let found = self.projects.iter().find(|(p, _)| p.id == project);
        let jobs = found.map(|(_, jobs)| jobs.as_slice()).unwrap_or_default();
        jobs.iter().map(|j| j.id.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    /// Says that the jobs below it are the pinned ones.
    Pins,
    /// Between the pinned jobs and the projects.
    Line,
    Project(String),
    Job(String),
    /// The end of a project with more jobs than fit: how many are left out, none when all are here.
    Rest(String, usize),
    NewProject,
    /// Offered while the area on screen is empty.
    DropArea,
}

impl Row {
    /// The keyboard goes past what cannot be used.
    fn is_usable(&self) -> bool {
        !matches!(self, Row::Pins | Row::Line)
    }
}

/// What is being named in place.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Naming {
    Area(String),
    Project(String),
}

impl Workspace {
    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub(super) fn save_shelf(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.backend.store.save_shelf(&self.shelf) {
            self.show_notice(to_user::shelf_not_saved(&error), cx);
        }
        cx.notify();
    }

    /// Gives a new or restored job its place in the list.
    pub(super) fn settle(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.iter().find(|j| j.id == id) {
            self.shelf.folder_changed(job);
            self.save_shelf(cx);
        }
    }

    /// Puts a new job where it was started; otherwise its folder decides.
    pub(super) fn place_new(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settle(id, cx);
        let started_in = self.new_in.clone().filter(|_| self.selected.is_none());
        if let Some(project) = started_in.filter(|p| self.project_of(id).as_ref() != Some(p)) {
            self.shelf.move_job(id, &project);
            self.save_shelf(cx);
        }
    }

    /// An empty desk whose first question starts a job in this project.
    pub(super) fn new_job_in(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.shelf.project(id) else {
            return;
        };
        let folder = project.folders.iter().find(|f| f.is_dir()).cloned();
        self.show_trash = false;
        self.select(None, window, cx);
        self.new_folder = folder;
        self.new_in = Some(id.into());
    }

    pub(super) fn new_job_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = match &self.cursor {
            Some(Row::Project(id)) => Some(id.clone()),
            Some(Row::Job(id)) => self.project_of(id),
            _ => None,
        };
        match project {
            Some(id) => self.new_job_in(&id, window, cx),
            None => self.select(None, window, cx),
        }
    }

    pub(super) fn is_filtered(&self, cx: &App) -> bool {
        self.show_trash || !self.search.read(cx).value().trim().is_empty()
    }

    /// `open` is the wide rail; the closed one has no jobs, the pill tells what is going on.
    pub(super) fn rows(&self, open: bool, cx: &App) -> Vec<Row> {
        let query = self.search.read(cx).value();
        let filtered = open && self.is_filtered(cx);
        let query = if filtered { query.as_ref() } else { "" };
        let order = view::rail_order(&self.jobs, query, filtered && self.show_trash);
        let row = |job: &Job| Row::Job(job.id.clone());
        if !open {
            return Vec::new();
        }
        if filtered {
            return order.into_iter().map(row).collect();
        }
        let listing = self.listing();
        let mut empty = listing.pinned.is_empty();
        let mut rows = Vec::new();
        if !empty {
            rows.push(Row::Pins);
            rows.extend(listing.pinned.into_iter().map(row));
            rows.push(Row::Line);
        }
        for (project, jobs) in listing.projects {
            empty &= jobs.is_empty();
            rows.push(Row::Project(project.id.clone()));
            if !project.open {
                continue;
            }
            if jobs.len() <= SHOWN + 1 {
                rows.extend(jobs.into_iter().map(row));
                continue;
            }
            let whole = self.whole.contains(&project.id);
            let mut left_out = 0;
            for (ix, job) in jobs.into_iter().enumerate() {
                let shown = ix < SHOWN
                    || self.selected.as_ref() == Some(&job.id)
                    || job.waiting().is_some()
                    || job.is_running();
                match whole || shown {
                    true => rows.push(row(job)),
                    false => left_out += 1,
                }
            }
            rows.push(Row::Rest(project.id.clone(), left_out));
        }
        rows.push(Row::NewProject);
        if empty && self.shelf.areas.len() > 1 {
            rows.push(Row::DropArea);
        }
        rows
    }

    fn listing(&self) -> Listing<'_> {
        let places = self.shelf.places();
        let mut pinned = Vec::new();
        let projects = self.shelf.current().projects.iter();
        let mut projects: Vec<(&Project, Vec<&Job>)> = projects.map(|p| (p, Vec::new())).collect();
        for job in view::rail_order(&self.jobs, "", false) {
            match places.of(job) {
                Some((a, _)) if a != self.shelf.area => {}
                Some(_) if self.shelf.is_pinned(&job.id) => pinned.push(job),
                Some((_, p)) => projects[p].1.push(job),
                None => {}
            }
        }
        pinned.sort_by_key(|job| self.shelf.pinned.iter().position(|id| *id == job.id));
        projects.retain(|(project, jobs)| !project.loose || !jobs.is_empty());
        match self.shelf.sort {
            Sort::Manual => {
                for (project, jobs) in &mut projects {
                    let place: HashMap<&str, usize> = project
                        .order
                        .iter()
                        .enumerate()
                        .map(|(ix, id)| (id.as_str(), ix))
                        .collect();
                    jobs.sort_by_key(|job| place.get(job.id.as_str()).copied());
                }
            }
            Sort::Recent => projects.sort_by_key(|(_, jobs)| {
                std::cmp::Reverse(jobs.iter().map(|j| j.updated_at).max().unwrap_or_default())
            }),
            Sort::Name => {
                projects.sort_by_cached_key(|(project, _)| fold(&project.name));
                for (_, jobs) in &mut projects {
                    jobs.sort_by_cached_key(|job| fold(&job.title));
                }
            }
        }
        projects.sort_by_key(|(project, _)| !project.pinned);
        Listing { pinned, projects }
    }

    pub(super) fn jobs_in(&self, project: &str) -> Vec<&Job> {
        let places = self.shelf.places();
        let spot = self.shelf.find(project);
        let jobs = self.jobs.iter().filter(|j| j.trashed_at.is_none());
        jobs.filter(|j| spot.is_some() && places.of(j) == spot)
            .collect()
    }

    pub(super) fn project_of(&self, job: &str) -> Option<String> {
        let (a, p) = self.shelf.places().of(self.job(job)?)?;
        Some(self.shelf.areas[a].projects[p].id.clone())
    }

    /// Turns the list to where the job is.
    pub(super) fn show_place(&mut self, job: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project_of(job) else {
            return;
        };
        let area = self.shelf.find(&project).map_or(0, |spot| spot.0);
        let open = self.shelf.project(&project).is_some_and(|p| p.open);
        let in_sight = open || self.shelf.is_pinned(job);
        if area == self.shelf.area && in_sight {
            return;
        }
        self.shelf.area = area;
        if let Some(project) = self.shelf.project_mut(&project).filter(|_| !in_sight) {
            project.open = true;
        }
        self.save_shelf(cx);
    }

    pub(super) fn show_area(&mut self, area: usize, cx: &mut Context<Self>) {
        if area != self.shelf.area && area < self.shelf.areas.len() {
            self.shelf.area = area;
            self.cursor = self.rows(true, cx).into_iter().find(Row::is_usable);
            self.save_shelf(cx);
        }
    }

    pub(super) fn step_area(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.shelf.areas.len() as isize;
        let next = (self.shelf.area as isize + by).rem_euclid(count);
        self.show_area(next as usize, cx);
    }

    /// Opens the list for the keyboard, or closes it.
    pub(super) fn toggle_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigating {
            self.close_list(window, cx);
            return;
        }
        if let Some(id) = self.selected.clone() {
            self.show_place(&id, cx);
        }
        self.cursor = self.selected.clone().map(Row::Job);
        self.enter_list(window, cx);
    }

    pub(super) fn enter_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigating = true;
        self.rail_focus.focus(window, cx);
        self.move_cursor(0, cx);
    }

    pub(super) fn close_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigating = false;
        self.held = None;
        self.rest(window, cx);
        cx.notify();
    }

    /// Hands the keyboard back to the text box, or to the desk while the box is covered.
    fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_page.is_some() || self.question().is_some() {
            self.desk_focus.focus(window, cx);
        } else {
            self.composer
                .update(cx, |state, cx| state.focus(window, cx));
        }
    }

    pub(super) fn move_cursor(&mut self, by: isize, cx: &mut Context<Self>) {
        let mut rows = self.rows(true, cx);
        rows.retain(Row::is_usable);
        let at = rows.iter().position(|r| Some(r) == self.cursor.as_ref());
        let last = rows.len().saturating_sub(1);
        let ix = at.map_or(0, |ix| ix.saturating_add_signed(by).min(last));
        self.put_cursor(rows.get(ix).cloned(), cx);
    }

    fn put_cursor(&mut self, row: Option<Row>, cx: &mut Context<Self>) {
        let ix = self
            .rows(true, cx)
            .iter()
            .position(|r| Some(r) == row.as_ref());
        if let Some(ix) = ix {
            self.rail_scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
        self.cursor = row;
        cx.notify();
    }

    pub(super) fn cursor_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rail_focus.is_focused(window) {
            self.move_cursor(1, cx);
        } else {
            // From the search box into what it found.
            self.cursor = None;
            self.enter_list(window, cx);
        }
    }

    pub(super) fn cursor_in(&mut self, cx: &mut Context<Self>) {
        if let Some(Row::Project(id)) = self.cursor.clone() {
            match self.shelf.project(&id).is_some_and(|p| p.open) {
                true => self.move_cursor(1, cx),
                false => self.toggle_project(&id, cx),
            }
        }
    }

    pub(super) fn cursor_out(&mut self, cx: &mut Context<Self>) {
        match self.cursor.clone() {
            Some(Row::Project(id)) if self.shelf.project(&id).is_some_and(|p| p.open) => {
                self.toggle_project(&id, cx)
            }
            Some(Row::Job(id)) if !self.is_filtered(cx) => {
                let project = self.project_of(&id).map(Row::Project);
                self.put_cursor(project, cx)
            }
            _ => {}
        }
    }

    pub(super) fn toggle_project(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(project) = self.shelf.project_mut(id) {
            project.open = !project.open;
            self.save_shelf(cx);
        }
    }

    pub(super) fn show_rest(&mut self, id: String, all: bool, cx: &mut Context<Self>) {
        let at = self
            .rows(true, cx)
            .iter()
            .position(|row| Some(row) == self.cursor.as_ref());
        match all {
            true => self.whole.insert(id),
            false => self.whole.remove(&id),
        };
        if let Some(at) = at.filter(|_| matches!(self.cursor, Some(Row::Rest(..)))) {
            // The first of those that came, or the last that stayed.
            let rows = self.rows(true, cx);
            self.put_cursor(rows.get(at.min(rows.len() - 1)).cloned(), cx);
        }
        cx.notify();
    }

    pub(super) fn activate(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            Row::Project(id) => self.toggle_project(&id, cx),
            Row::Job(id) => {
                if self.searching {
                    self.leave_search(window, cx);
                }
                self.select(Some(id), window, cx)
            }
            Row::Rest(id, left_out) => self.show_rest(id, left_out > 0, cx),
            Row::NewProject => self.new_project(window, cx),
            Row::Pins | Row::Line => {}
            Row::DropArea => {
                let id = self.shelf.current().id.clone();
                self.shelf.remove_area(&id);
                self.save_shelf(cx);
                self.cursor = None;
                self.move_cursor(0, cx);
            }
        }
    }

    pub(super) fn activate_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.cursor.clone() {
            self.activate(row, window, cx);
        }
    }

    pub(super) fn hold(&mut self, cx: &mut Context<Self>) {
        self.held = self
            .cursor
            .clone()
            .filter(|row| matches!(row, Row::Project(_) | Row::Job(_)));
        cx.notify();
    }

    /// Puts down what ⌘X picked up, where the cursor is.
    pub(super) fn put_down(&mut self, cx: &mut Context<Self>) {
        if self.is_filtered(cx) {
            return;
        }
        let Some(held) = self.held.take() else {
            return;
        };
        self.drop_on(held, self.cursor.clone(), cx);
    }

    /// `onto` is a row on screen; without one the end of the area.
    pub(super) fn drop_on(&mut self, held: Row, onto: Option<Row>, cx: &mut Context<Self>) {
        if onto.as_ref() == Some(&held) {
            return;
        }
        match &held {
            Row::Job(id) => self.drop_job(id, onto),
            Row::Project(id) => self.drop_project(id, onto),
            _ => return,
        }
        self.save_shelf(cx);
        self.put_cursor(Some(held), cx);
    }

    fn drop_job(&mut self, id: &str, onto: Option<Row>) {
        let area = self.shelf.area;
        let from = self.project_of(id);
        let here = from.as_deref().and_then(|p| self.shelf.find(p));
        let here = here.is_some_and(|spot| spot.0 == area);
        match onto {
            Some(Row::Job(other)) if self.shelf.is_pinned(&other) => {
                if let Some(project) = self.project_of(&other).filter(|_| !here) {
                    self.shelf.move_job(id, &project);
                }
                self.shelf.pin_at(id, &other);
            }
            Some(Row::Job(other)) => {
                let Some(project) = self.project_of(&other) else {
                    return;
                };
                let mut order = self.listing().job_ids(&project);
                put_at(&mut order, id, &other);
                self.put_in_order(id, &project, order);
            }
            Some(Row::Project(project)) => {
                self.shelf.unpin(id);
                self.shelf.move_job(id, &project);
            }
            _ => {
                self.shelf.unpin(id);
                if !here {
                    self.shelf.move_job_to_area(id, area);
                }
            }
        }
    }

    fn put_in_order(&mut self, id: &str, project: &str, order: Vec<String>) {
        let projects = self.listing().project_ids();
        self.shelf.set_order(&projects);
        self.shelf.unpin(id);
        self.shelf.move_job(id, project);
        if let Some(project) = self.shelf.project_mut(project) {
            project.order = order;
        }
    }

    fn drop_project(&mut self, id: &str, onto: Option<Row>) {
        let onto = match onto {
            Some(Row::Project(onto)) => Some(onto),
            Some(Row::Job(job)) => self.project_of(&job),
            _ => None,
        };
        let projects = self.listing().project_ids();
        self.shelf.set_order(&projects);
        let pinned = onto.as_deref().and_then(|onto| self.shelf.project(onto));
        let pinned = pinned.is_some_and(|onto| onto.pinned);
        self.shelf
            .move_project(id, self.shelf.area, onto.as_deref());
        if let Some(project) = self.shelf.project_mut(id) {
            project.pinned = pinned;
        }
    }

    /// Moves the row one place. A job at the edge of its project goes on to the next one.
    pub(super) fn nudge(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.is_filtered(cx) {
            return;
        }
        let near = |list: &[String], id: &str| {
            let ix = list.iter().position(|other| other == id)?;
            list.get(ix.checked_add_signed(by)?).cloned()
        };
        let listing = self.listing();
        let projects = listing.project_ids();
        match self.cursor.clone() {
            Some(Row::Project(id)) => {
                let same = |other: &String| {
                    let pinned = |id: &str| self.shelf.project(id).is_some_and(|p| p.pinned);
                    pinned(other) == pinned(&id)
                };
                if let Some(other) = near(&projects, &id).filter(same) {
                    self.drop_on(Row::Project(id), Some(Row::Project(other)), cx);
                }
            }
            Some(Row::Job(id)) => {
                let pinned: Vec<String> = listing.pinned.iter().map(|j| j.id.clone()).collect();
                let Some(project) = self.project_of(&id) else {
                    return;
                };
                let inside = match self.shelf.is_pinned(&id) {
                    true => pinned,
                    false => listing.job_ids(&project),
                };
                if let Some(other) = near(&inside, &id) {
                    self.drop_on(Row::Job(id), Some(Row::Job(other)), cx);
                } else if !self.shelf.is_pinned(&id)
                    && let Some(next) = near(&projects, &project)
                {
                    let mut order = listing.job_ids(&next);
                    order.insert(if by > 0 { 0 } else { order.len() }, id.clone());
                    self.put_in_order(&id, &next, order);
                    self.save_shelf(cx);
                    self.put_cursor(Some(Row::Job(id)), cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn toggle_pin(&mut self, row: &Row, cx: &mut Context<Self>) {
        match row {
            Row::Job(id) => self.shelf.toggle_pin(id),
            Row::Project(id) => {
                if let Some(project) = self.shelf.project_mut(id) {
                    project.pinned = !project.pinned;
                }
            }
            _ => return,
        }
        self.save_shelf(cx);
        self.put_cursor(self.cursor.clone(), cx);
    }

    pub(super) fn pin_cursor(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.cursor.clone() {
            self.toggle_pin(&row, cx);
        }
    }

    pub(super) fn next_sort(&mut self, cx: &mut Context<Self>) {
        self.shelf.sort = self.shelf.sort.next();
        self.save_shelf(cx);
        self.put_cursor(self.cursor.clone(), cx);
    }

    pub(super) fn nudge_area(&mut self, by: isize, cx: &mut Context<Self>) {
        let (area, areas) = (self.shelf.area, &self.shelf.areas);
        let other = area.checked_add_signed(by).and_then(|ix| areas.get(ix));
        if let Some(other) = other.map(|a| a.id.clone()) {
            let id = self.shelf.current().id.clone();
            self.shelf.move_area(&id, &other);
            self.save_shelf(cx);
        }
    }

    pub(super) fn trash_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.cursor.clone();
        match row {
            Some(Row::Job(id)) => {
                self.move_cursor(1, cx);
                let next = self.cursor.clone();
                self.trash(&id, window, cx);
                self.navigating = true;
                self.rail_focus.focus(window, cx);
                self.cursor = next;
                self.move_cursor(0, cx);
            }
            Some(Row::Project(id)) => self.remove_project(&id, cx),
            _ => {}
        }
    }

    pub(super) fn remove_project(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.jobs_in(id).is_empty() {
            self.show_notice(to_user::PROJECT_NOT_EMPTY, cx);
            return;
        }
        self.move_cursor(-1, cx);
        self.shelf.remove_project(id);
        self.save_shelf(cx);
    }

    pub(super) fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_filters(window, cx);
        let id = self.shelf.add_project();
        self.rename(Naming::Project(id), window, cx);
    }

    pub(super) fn new_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_filters(window, cx);
        let id = self.shelf.add_area();
        self.rename(Naming::Area(id), window, cx);
    }

    fn close_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_naming(true, cx);
        self.show_trash = false;
        if self.searching {
            self.leave_search(window, cx);
        }
    }

    pub(super) fn rename_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Row::Project(id)) = self.cursor.clone() {
            self.rename(Naming::Project(id), window, cx);
        }
    }

    pub(super) fn rename(&mut self, what: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &what {
            Naming::Project(id) => {
                self.cursor = Some(Row::Project(id.clone()));
                self.shelf.project(id).map(|p| p.name.clone())
            }
            Naming::Area(id) => self.shelf.area_mut(id).map(|a| a.name.clone()),
        };
        let Some(name) = name else {
            return;
        };
        self.put_cursor(self.cursor.clone(), cx);
        self.navigating = true;
        self.naming = Some(what);
        self.name.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Something new that never got a name goes away again.
    pub(super) fn finish_naming(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(what) = self.naming.take() else {
            return;
        };
        let typed = self.name.read(cx).value().trim().to_string();
        let old = match &what {
            Naming::Project(id) => self.shelf.project(id).map(|p| p.name.clone()),
            Naming::Area(id) => self.shelf.area_mut(id).map(|a| a.name.clone()),
        };
        let old = old.unwrap_or_default();
        let name = if keep && !typed.is_empty() {
            typed
        } else {
            old
        };
        match &what {
            Naming::Project(id) if name.is_empty() => self.shelf.remove_project(id),
            Naming::Area(id) if name.is_empty() => self.shelf.remove_area(id),
            Naming::Project(id) => {
                if let Some(project) = self.shelf.project_mut(id) {
                    project.name = name;
                }
            }
            Naming::Area(id) => {
                if let Some(area) = self.shelf.area_mut(id) {
                    area.name = name;
                }
            }
        }
        self.save_shelf(cx);
    }
}
