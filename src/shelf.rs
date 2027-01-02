use crate::model::{Job, now_millis};
use crate::texts::to_user;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub type Spot = (usize, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    #[serde(rename = "elle")]
    Manual,
    #[serde(rename = "son")]
    Recent,
    #[serde(rename = "ad")]
    Name,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Manual => Self::Recent,
            Self::Recent => Self::Name,
            Self::Name => Self::Manual,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    #[serde(rename = "ad")]
    pub name: String,
    #[serde(rename = "klasorler", default)]
    pub folders: Vec<PathBuf>,
    #[serde(rename = "acik", default)]
    pub open: bool,
    #[serde(rename = "klasorsuz", default)]
    pub loose: bool,
    #[serde(rename = "igneli", default)]
    pub pinned: bool,
    #[serde(rename = "sira", default)]
    pub order: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub id: String,
    #[serde(rename = "ad")]
    pub name: String,
    #[serde(rename = "klasor", default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    #[serde(rename = "projeler", default)]
    pub projects: Vec<Project>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    #[serde(rename = "alanlar")]
    pub areas: Vec<Area>,
    #[serde(rename = "alan", default)]
    pub area: usize,
    #[serde(rename = "yerler", default)]
    moved: BTreeMap<String, String>,
    #[serde(rename = "siralama", default)]
    pub sort: Sort,
    #[serde(rename = "igneli", default)]
    pub pinned: Vec<String>,
    /// The areas of the two halves while the window is split.
    #[serde(rename = "yarilar", default, skip_serializing_if = "Option::is_none")]
    pub halves: Option<[String; 2]>,
}

pub struct Places<'a> {
    moved: &'a BTreeMap<String, String>,
    projects: HashMap<&'a str, Spot>,
    folders: HashMap<&'a Path, Spot>,
}

impl Shelf {
    pub fn folders(&self) -> Vec<(String, Vec<PathBuf>)> {
        let of = |area: &Area| {
            let usual = area.folder.iter();
            let others = area.projects.iter().flat_map(|p| &p.folders);
            let others = others.filter(|f| Some(*f) != area.folder.as_ref());
            let all = usual.chain(others).filter(|f| f.is_dir());
            (area.name.clone(), all.cloned().collect())
        };
        self.areas.iter().map(of).collect()
    }
}

impl Places<'_> {
    pub fn of(&self, job: &Job) -> Option<Spot> {
        let by_hand = self.moved.get(&job.id);
        let by_hand = by_hand.and_then(|id| self.projects.get(id.as_str()));
        let by_folder = || self.folders.get(job.folder.as_deref()?);
        by_hand.or_else(by_folder).copied()
    }
}

fn new_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{next:x}", now_millis())
}

fn area(name: &str) -> Area {
    Area {
        id: new_id(),
        name: name.into(),
        folder: None,
        projects: Vec::new(),
    }
}

fn project(name: &str) -> Project {
    Project {
        id: new_id(),
        name: name.into(),
        folders: Vec::new(),
        open: false,
        loose: false,
        pinned: false,
        order: Vec::new(),
    }
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            areas: vec![area(to_user::AREA_WORK), area(to_user::AREA_PERSONAL)],
            area: 0,
            moved: BTreeMap::new(),
            sort: Sort::default(),
            pinned: Vec::new(),
            halves: None,
        }
    }
}

impl Shelf {
    pub fn repaired(mut self) -> Self {
        if self.areas.is_empty() {
            self.areas = Self::default().areas;
        }
        self.area = self.area.min(self.areas.len() - 1);
        self
    }

    pub fn current(&self) -> &Area {
        &self.areas[self.area]
    }

    /// Where a new job of the shown area starts: in the folder chosen for it, else in the last
    /// one used there.
    pub fn new_folder(&self, jobs: &[Job]) -> Option<PathBuf> {
        let area = self.current();
        if let Some(folder) = area.folder.as_ref().filter(|f| f.is_dir()) {
            return Some(folder.clone());
        }
        let places = self.places();
        let here = |job: &&Job| places.of(job).is_some_and(|spot| spot.0 == self.area);
        let mut used: Vec<_> = jobs.iter().filter(|job| job.folder.is_some()).collect();
        used.retain(here);
        used.sort_by_key(|job| std::cmp::Reverse(job.updated_at));
        let used = used.into_iter().filter_map(|job| job.folder.as_ref());
        let known = area.projects.iter().flat_map(|project| &project.folders);
        used.chain(known).find(|f| f.is_dir()).cloned()
    }

    pub fn places(&self) -> Places<'_> {
        let mut places = Places {
            moved: &self.moved,
            projects: HashMap::new(),
            folders: HashMap::new(),
        };
        for (a, area) in self.areas.iter().enumerate() {
            for (p, project) in area.projects.iter().enumerate() {
                places.projects.insert(&project.id, (a, p));
                for folder in &project.folders {
                    places.folders.insert(folder, (a, p));
                }
            }
        }
        places
    }

    pub fn find(&self, id: &str) -> Option<Spot> {
        self.areas.iter().enumerate().find_map(|(a, area)| {
            let p = area.projects.iter().position(|p| p.id == id)?;
            Some((a, p))
        })
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        let (a, p) = self.find(id)?;
        Some(&self.areas[a].projects[p])
    }

    pub fn project_mut(&mut self, id: &str) -> Option<&mut Project> {
        let (a, p) = self.find(id)?;
        Some(&mut self.areas[a].projects[p])
    }

    pub fn settle(&mut self, job: &Job) {
        if self.places().of(job).is_some() {
            return;
        }
        match &job.folder {
            Some(folder) => self.adopt(folder),
            None => {
                let project = self.loose(self.area);
                self.moved.insert(job.id.clone(), project);
            }
        }
    }

    pub fn folder_changed(&mut self, job: &Job) {
        let project = self.moved.get(&job.id).and_then(|id| self.project(id));
        if project.is_none_or(|p| p.loose) {
            self.moved.remove(&job.id);
        }
        self.settle(job);
    }

    fn adopt(&mut self, folder: &Path) {
        let repo = folder.ancestors().find(|f| f.join(".git").exists());
        let root = repo.unwrap_or(folder);
        let known = self.places().folders.get(root).copied();
        let owner = known.or_else(|| self.owner(root).filter(|_| repo.is_none()));
        if let Some((a, p)) = owner {
            self.areas[a].projects[p].folders.push(folder.into());
            return;
        }
        let name = root.file_name().unwrap_or(root.as_os_str());
        let mut new = project(&name.to_string_lossy());
        new.folders.push(root.into());
        if folder != root {
            new.folders.push(folder.into());
        }
        let area = self.nearest_area(root);
        self.areas[area].projects.insert(0, new);
    }

    /// A folder that contains other projects does not claim new subfolders.
    fn owner(&self, folder: &Path) -> Option<Spot> {
        let places = self.places();
        let home = dirs::home_dir().unwrap_or_default();
        let (parent, spot) = folder
            .ancestors()
            .skip(1)
            .take_while(|f| *f != home)
            .find_map(|f| Some((f, *places.folders.get(f)?)))?;
        let holds_others = places
            .folders
            .iter()
            .any(|(f, other)| *other != spot && f.starts_with(parent));
        (!holds_others).then_some(spot)
    }

    fn nearest_area(&self, folder: &Path) -> usize {
        let mut areas = self.areas.iter();
        if let Some(own) = areas.position(|a| a.folder.as_deref() == Some(folder)) {
            return own;
        }
        let home = dirs::home_dir().unwrap_or_default();
        let places = self.places();
        folder
            .ancestors()
            .skip(1)
            .take_while(|f| *f != home && f.parent().is_some())
            .find_map(|near| {
                let count = |area: &usize| {
                    let inside = places.folders.iter().filter(|(f, _)| f.starts_with(near));
                    inside.filter(|(_, spot)| spot.0 == *area).count()
                };
                let most = (0..self.areas.len()).max_by_key(count)?;
                (count(&most) > 0).then_some(most)
            })
            .unwrap_or(self.area)
    }

    fn loose(&mut self, area: usize) -> String {
        let projects = &mut self.areas[area].projects;
        if let Some(found) = projects.iter().find(|p| p.loose) {
            return found.id.clone();
        }
        let mut new = project(to_user::NO_FOLDER_PROJECT);
        new.loose = true;
        let id = new.id.clone();
        projects.push(new);
        id
    }

    pub fn move_job(&mut self, job: &str, project: &str) {
        if let Some(target) = self.project_mut(project) {
            target.open = true;
            self.moved.insert(job.into(), project.into());
        }
    }

    pub fn move_job_to_area(&mut self, job: &str, area: usize) {
        let project = self.loose(area);
        self.move_job(job, &project);
    }

    pub fn move_project(&mut self, id: &str, area: usize, onto: Option<&str>) {
        let Some((a, p)) = self.find(id).filter(|_| area < self.areas.len()) else {
            return;
        };
        let onto = onto.and_then(|onto| self.find(onto));
        let project = self.areas[a].projects.remove(p);
        let projects = &mut self.areas[area].projects;
        let at = onto.filter(|spot| spot.0 == area).map(|spot| spot.1);
        projects.insert(at.unwrap_or(projects.len()).min(projects.len()), project);
    }

    pub fn is_pinned(&self, job: &str) -> bool {
        self.pinned.iter().any(|id| id == job)
    }

    pub fn unpin(&mut self, job: &str) {
        self.pinned.retain(|id| id != job);
    }

    pub fn toggle_pin(&mut self, job: &str) {
        match self.is_pinned(job) {
            true => self.unpin(job),
            false => self.pinned.insert(0, job.into()),
        }
    }

    pub fn pin_at(&mut self, job: &str, onto: &str) {
        put_at(&mut self.pinned, job, onto);
    }

    pub fn set_order(&mut self, projects: &[String]) {
        self.sort = Sort::Manual;
        let place = |id: &str| projects.iter().position(|p| p == id);
        let area = self.area;
        self.areas[area]
            .projects
            .sort_by_key(|p| place(&p.id).unwrap_or(usize::MAX));
    }

    pub fn move_area(&mut self, id: &str, onto: &str) {
        let find = |id: &str| self.areas.iter().position(|a| a.id == id);
        if let (Some(from), Some(to)) = (find(id), find(onto)) {
            let shown = self.current().id.clone();
            let area = self.areas.remove(from);
            self.areas.insert(to, area);
            self.area = self.areas.iter().position(|a| a.id == shown).unwrap_or(0);
        }
    }

    pub fn add_project(&mut self) -> String {
        let new = project("");
        let id = new.id.clone();
        let area = self.area;
        self.areas[area].projects.insert(0, new);
        id
    }

    pub fn remove_project(&mut self, id: &str) {
        if let Some((a, p)) = self.find(id) {
            self.areas[a].projects.remove(p);
        }
    }

    pub fn add_area(&mut self) -> String {
        let new = area("");
        let id = new.id.clone();
        self.areas.push(new);
        self.area = self.areas.len() - 1;
        id
    }

    pub fn area_mut(&mut self, id: &str) -> Option<&mut Area> {
        self.areas.iter_mut().find(|a| a.id == id)
    }

    pub fn remove_area(&mut self, id: &str) {
        if self.areas.len() > 1 {
            self.areas.retain(|a| a.id != id);
            self.area = self.area.min(self.areas.len() - 1);
        }
    }
}

pub fn put_at(list: &mut Vec<String>, item: &str, onto: &str) {
    if let Some(at) = list.iter().position(|id| id == onto) {
        list.retain(|id| id != item);
        list.insert(at.min(list.len()), item.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, folder: Option<&str>) -> Job {
        let mut job = Job::new(id);
        job.id = id.into();
        job.folder = folder.map(PathBuf::from);
        job
    }

    fn home(shelf: &Shelf, job: &Job) -> (String, String) {
        let (a, p) = shelf.places().of(job).unwrap();
        let area = &shelf.areas[a];
        (area.name.clone(), area.projects[p].name.clone())
    }

    fn at(area: &str, project: &str) -> (String, String) {
        (area.into(), project.into())
    }

    #[test]
    fn folders_become_projects_next_to_their_neighbours() {
        let mut shelf = Shelf::default();
        let (all, web, api) = (
            job("a", Some("/w/is")),
            job("b", Some("/w/is/web")),
            job("c", Some("/w/is/api")),
        );
        shelf.settle(&web);
        shelf.settle(&all);
        shelf.area = 1;
        shelf.settle(&api);
        assert_eq!(home(&shelf, &all), at("İş", "is"));
        assert_eq!(home(&shelf, &web), at("İş", "web"));
        assert_eq!(home(&shelf, &api), at("İş", "api"));
        let inside = job("d", Some("/w/is/web/src"));
        shelf.settle(&inside);
        assert_eq!(home(&shelf, &inside), at("İş", "web"));
        let (far, loose) = (job("e", Some("/baska/oyun")), job("f", None));
        shelf.settle(&far);
        shelf.settle(&loose);
        assert_eq!(home(&shelf, &far), at("Kişisel", "oyun"));
        assert_eq!(home(&shelf, &loose), at("Kişisel", "Klasörsüz"));
    }

    #[test]
    fn what_the_user_moves_stays_where_it_was_put() {
        let mut shelf = Shelf::default();
        let (web, mut loose) = (job("a", Some("/w/web")), job("b", None));
        shelf.settle(&web);
        shelf.settle(&loose);
        let own = shelf.add_project();
        shelf.project_mut(&own).unwrap().name = "Benim".into();
        shelf.move_job("a", &own);
        shelf.settle(&web);
        shelf.folder_changed(&web);
        assert_eq!(home(&shelf, &web), at("İş", "Benim"));
        shelf.move_project(&own, 1, None);
        assert_eq!(home(&shelf, &web), at("Kişisel", "Benim"));
        loose.folder = Some("/w/web".into());
        shelf.folder_changed(&loose);
        assert_eq!(home(&shelf, &loose), at("İş", "web"));
        shelf.remove_project(&own);
        assert_eq!(home(&shelf, &web), at("İş", "web"));
        let saved = serde_json::to_string(&shelf).unwrap();
        assert_eq!(serde_json::from_str::<Shelf>(&saved).unwrap(), shelf);
    }
}
