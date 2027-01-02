use super::{
    folds::{Folds, Part, Side},
    *,
};
use crate::{
    catalog::fold,
    shelf::{Project, Shelf},
    texts::to_user,
};
use std::cmp::Reverse;

const GAP: f32 = 20.;

struct Listing<'a> {
    pinned: Vec<&'a Job>,
    projects: Vec<(&'a Project, Vec<&'a Job>)>,
}

impl Listing<'_> {
    fn project_ids(&self) -> Vec<String> {
        self.projects.iter().map(|(p, _)| p.id.clone()).collect()
    }
}

/// Sorts "2" before "10".
fn by_name(name: &str) -> String {
    let mut key = String::new();
    let mut number = String::new();
    for letter in fold(name).chars().chain(['\0']) {
        if letter.is_ascii_digit() {
            number.push(letter);
            continue;
        }
        if !number.is_empty() {
            key.push_str(&format!("{:0>20}", number.trim_start_matches('0')));
            number.clear();
        }
        key.push(letter);
    }
    key
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Section(&'static str),
    /// Sets the chats without a folder apart from the projects.
    Gap,
    Project(String),
    Job(String),
    NewProject,
    DropArea,
}

impl Row {
    fn is_usable(&self) -> bool {
        !matches!(self, Row::Section(_) | Row::Gap)
    }
}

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
        self.note_halves();
        if let Err(error) = self.backend.store.save_shelf(&self.shelf) {
            self.show_notice(to_user::shelf_not_saved(&error), cx);
        }
        cx.notify();
    }

    pub(super) fn settle(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.iter().find(|j| j.id == id) {
            self.shelf.folder_changed(job);
            self.save_shelf(cx);
        }
    }

    pub(super) fn add_to_shelf(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settle(id, cx);
        let started_in = self.new_in.clone().filter(|_| self.selected.is_none());
        if let Some(project) = started_in.filter(|p| self.project_of(id).as_ref() != Some(p)) {
            self.shelf.move_job(id, &project);
            self.save_shelf(cx);
        }
    }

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
            None => self.new_job(window, cx),
        }
    }

    /// The rows that can be walked through; those of closed groups are left out.
    pub(super) fn rows(&self) -> Vec<Row> {
        let parts = self.rail_parts(&self.rail_folds).into_iter();
        let rows = parts.flat_map(|part| {
            let open = matches!(&part.row, Row::Project(id) if self.rail_folds.is_open(id));
            let inside = part.inside.into_iter().filter(move |_| open);
            [part.row].into_iter().chain(inside)
        });
        rows.collect()
    }

    pub(super) fn rail_parts(&self, folds: &Folds) -> Vec<Part> {
        let row = |job: &Job| Row::Job(job.id.clone());
        if !self.rail_is_out() {
            return Vec::new();
        }
        if self.show_trash {
            let order = view::rail_order(&self.jobs, "", true);
            return order.into_iter().map(|job| row(job).into()).collect();
        }
        let listing = self.listing();
        let mut empty = listing.pinned.is_empty();
        let mut parts: Vec<Part> = Vec::new();
        if !empty {
            parts.push(Row::Section(to_user::PINNED).into());
            parts.extend(listing.pinned.into_iter().map(|job| row(job).into()));
            parts.push(Row::Section(to_user::PROJECTS).into());
        }
        let group = |(project, jobs): (&Project, Vec<&Job>)| {
            let seen = jobs.into_iter().filter(|_| folds.is_seen(&project.id));
            Part {
                inside: seen.map(row).collect(),
                ..Row::Project(project.id.clone()).into()
            }
        };
        empty &= listing.projects.iter().all(|(_, jobs)| jobs.is_empty());
        let (loose, projects): (Vec<_>, Vec<_>) =
            listing.projects.into_iter().partition(|(p, _)| p.loose);
        parts.extend(projects.into_iter().map(group));
        parts.push(Row::NewProject.into());
        if empty && self.shelf.areas.len() > 1 {
            parts.push(Row::DropArea.into());
        }
        if !loose.is_empty() {
            parts.push(Part {
                high: GAP,
                ..Row::Gap.into()
            });
            parts.extend(loose.into_iter().map(group));
        }
        parts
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
        projects.sort_by_cached_key(|(p, _)| (p.loose, !p.pinned, by_name(&p.name)));
        for (_, jobs) in &mut projects {
            jobs.sort_by_key(|job| Reverse(job.updated_at));
        }
        Listing { pinned, projects }
    }

    pub(super) fn jobs_in(&self, project: &str) -> Vec<&Job> {
        let places = self.shelf.places();
        let spot = self.shelf.find(project);
        let jobs = self.jobs.iter().filter(|j| j.is_listed());
        jobs.filter(|j| spot.is_some() && places.of(j) == spot)
            .collect()
    }

    pub(super) fn project_of(&self, job: &str) -> Option<String> {
        let (a, p) = self.shelf.places().of(self.job(job)?)?;
        Some(self.shelf.areas[a].projects[p].id.clone())
    }

    pub(super) fn show_place(&mut self, job: &str, cx: &mut Context<Self>) {
        let project = self.project_of(job);
        let spot = project.and_then(|project| self.shelf.find(&project));
        if let Some((area, _)) = spot.filter(|spot| spot.0 != self.shelf.area) {
            self.shelf.area = area;
            self.save_shelf(cx);
        }
    }

    pub(super) fn show_area(&mut self, area: usize, cx: &mut Context<Self>) {
        if area != self.shelf.area && area < self.shelf.areas.len() {
            self.shelf.area = area;
            self.cursor = self.rows().into_iter().find(Row::is_usable);
            if self.new_draft.is_empty() && self.composer.read(cx).value().is_empty() {
                self.start_in_area();
            }
            self.save_shelf(cx);
        }
    }

    pub(super) fn step_area(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.shelf.areas.len() as isize;
        let next = (self.shelf.area as isize + by).rem_euclid(count);
        self.show_area(next as usize, cx);
    }

    pub(super) fn toggle_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigating {
            self.close_list(window, cx);
            return;
        }
        if let Some(id) = self.selected.clone() {
            self.show_place(&id, cx);
        }
        self.enter_list(window, cx);
        let here = self.selected.clone();
        let group = here.as_deref().and_then(|id| self.project_of(id));
        let pinned = here.filter(|id| self.shelf.is_pinned(id)).map(Row::Job);
        self.cursor = pinned.or(group.map(Row::Project));
        self.move_cursor(0, cx);
    }

    pub(super) fn enter_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rail_is_out() {
            self.rail_folds.reset();
        }
        self.navigating = true;
        self.rail_focus.focus(window, cx);
        self.move_cursor(0, cx);
    }

    pub(super) fn close_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigating = false;
        self.show_trash = false;
        self.held = None;
        self.rest(window, cx);
        cx.notify();
    }

    pub(super) fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_is_open() || self.question().is_some() {
            self.desk_focus.focus(window, cx);
        } else {
            self.composer
                .update(cx, |state, cx| state.focus(window, cx));
        }
    }

    pub(super) fn move_cursor(&mut self, by: isize, cx: &mut Context<Self>) {
        let mut rows = self.rows();
        rows.retain(Row::is_usable);
        let at = rows.iter().position(|r| Some(r) == self.cursor.as_ref());
        let last = rows.len().saturating_sub(1);
        let ix = at.map_or(0, |ix| ix.saturating_add_signed(by).min(last));
        self.put_cursor(rows.get(ix).cloned(), cx);
    }

    fn put_cursor(&mut self, row: Option<Row>, cx: &mut Context<Self>) {
        self.rail_folds.seek(row.clone());
        self.cursor = row;
        cx.notify();
    }

    pub(super) fn cursor_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rail_focus.is_focused(window) {
            self.move_cursor(1, cx);
        } else {
            self.cursor = None;
            self.enter_list(window, cx);
        }
    }

    pub(super) fn cursor_in(&mut self, cx: &mut Context<Self>) {
        if let Some(Row::Project(id)) = self.cursor.clone() {
            match self.rail_folds.is_open(&id) {
                true => self.move_cursor(1, cx),
                false => self.toggle_group(Side::Left, &id, cx),
            }
        }
    }

    pub(super) fn cursor_out(&mut self, cx: &mut Context<Self>) {
        match self.cursor.clone() {
            Some(Row::Project(id)) if self.rail_folds.is_open(&id) => {
                self.toggle_group(Side::Left, &id, cx)
            }
            Some(Row::Job(id)) if !self.show_trash => {
                let project = self.project_of(&id).map(Row::Project);
                self.put_cursor(project, cx)
            }
            _ => {}
        }
    }

    pub(super) fn activate(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            Row::Project(id) => self.toggle_group(Side::Left, &id, cx),
            Row::Job(id) => self.select(Some(id), window, cx),
            Row::NewProject => self.new_project(window, cx),
            Row::Section(_) | Row::Gap => {}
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

    pub(super) fn drop_held(&mut self, cx: &mut Context<Self>) {
        if self.show_trash {
            return;
        }
        let Some(held) = self.held.take() else {
            return;
        };
        self.drop_on(held.clone(), self.cursor.clone(), cx);
        if let Row::Job(id) = &held {
            self.show_group_of(id, cx);
        }
    }

    /// Keeps the cursor on a chat that was moved into another group.
    fn show_group_of(&mut self, job: &str, cx: &mut Context<Self>) {
        let group = self.project_of(job).filter(|_| !self.shelf.is_pinned(job));
        if let Some(group) = group {
            self.open_group(Side::Left, Some(&group), cx);
        }
        self.put_cursor(Some(Row::Job(job.into())), cx);
    }

    pub(super) fn drop_on(&mut self, held: Row, onto: Option<Row>, cx: &mut Context<Self>) {
        if onto.as_ref() == Some(&held) {
            return;
        }
        match &held {
            Row::Job(id) => self.drop_job(id, onto),
            Row::Project(id) => self.drop_project(id),
            _ => return,
        }
        self.save_shelf(cx);
        self.cursor = Some(held);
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
                self.shelf.unpin(id);
                self.shelf.move_job(id, &project);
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

    fn drop_project(&mut self, id: &str) {
        if self.shelf.project(id).is_some_and(|p| !p.loose) {
            self.shelf.move_project(id, self.shelf.area);
        }
    }

    /// Moves a pinned chat among the pinned ones, any other into the next group.
    pub(super) fn move_row(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(Row::Job(id)) = self.cursor.clone().filter(|_| !self.show_trash) else {
            return;
        };
        let near = |list: &[String], id: &str| {
            let ix = list.iter().position(|other| other == id)?;
            list.get(ix.checked_add_signed(by)?).cloned()
        };
        let listing = self.listing();
        let onto = if self.shelf.is_pinned(&id) {
            let pinned: Vec<String> = listing.pinned.iter().map(|j| j.id.clone()).collect();
            near(&pinned, &id).map(Row::Job)
        } else {
            let project = self.project_of(&id);
            let next = project.and_then(|p| near(&listing.project_ids(), &p));
            next.map(Row::Project)
        };
        if onto.is_some() {
            self.drop_on(Row::Job(id.clone()), onto, cx);
            self.show_group_of(&id, cx);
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

    pub(super) fn move_area_by(&mut self, by: isize, cx: &mut Context<Self>) {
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

#[cfg(test)]
mod tests {
    use super::by_name;

    #[test]
    fn names_are_sorted_as_people_read_them() {
        let mut names = ["web 10", "Çay", "web 2", "Cam", "Web 02b"];
        names.sort_by_key(|name| by_name(name));
        assert_eq!(names, ["Cam", "Çay", "web 2", "Web 02b", "web 10"]);
    }
}
