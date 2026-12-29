//! What agents were refused lately, and what the user has allowed for good.
use crate::texts::to_user;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Refusals worth showing.
const KEPT: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permit {
    /// A host commands may reach from the sandbox.
    Site(String),
    /// `server/tool`, with any input.
    Tool(String),
    Read(String),
    Write(String),
    /// Exactly this command.
    Command(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refused {
    pub permit: Permit,
    pub agent: String,
    /// Title of the job it happened in.
    pub job: String,
    pub reason: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Permits {
    /// Newest first.
    pub refused: Vec<Refused>,
    pub allowed: Vec<Permit>,
}

impl Permits {
    pub fn load(root: &Path) -> Self {
        let bytes = fs::read(root.join("izinler.json")).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let file = root.join("izinler.json");
        let temp = file.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)
            .with_context(|| to_user::not_written(&temp))?;
        fs::rename(&temp, &file).with_context(|| to_user::not_written(&file))
    }

    pub fn allows(&self, permit: &Permit) -> bool {
        self.allowed.contains(permit)
    }

    pub fn sites(&self) -> Vec<&str> {
        let sites = self.allowed.iter().filter_map(|permit| match permit {
            Permit::Site(host) => Some(host.as_str()),
            _ => None,
        });
        sites.collect()
    }

    /// The same thing refused again only moves up.
    pub fn refuse(&mut self, refused: Refused) {
        if self.allows(&refused.permit) {
            return;
        }
        self.refused.retain(|r| r.permit != refused.permit);
        self.refused.insert(0, refused);
        self.refused.truncate(KEPT);
    }

    pub fn allow(&mut self, permit: &Permit) {
        self.refused.retain(|r| r.permit != *permit);
        if !self.allows(permit) {
            self.allowed.push(permit.clone());
        }
    }

    pub fn forget(&mut self, permit: &Permit) {
        self.allowed.retain(|p| p != permit);
    }
}

/// Hosts the sandbox kept a command from, as Claude reports them after its output.
pub fn refused_sites(output: &str) -> Vec<String> {
    let Some((_, report)) = output.rsplit_once("<sandbox_violations>") else {
        return Vec::new();
    };
    let mut sites = Vec::new();
    for line in report.lines() {
        let place = line.trim().strip_prefix("deny network-outbound ");
        let place = place.and_then(|rest| rest.split_whitespace().next());
        let Some((host, _port)) = place.and_then(|place| place.rsplit_once(':')) else {
            continue;
        };
        let host = host.to_lowercase();
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
        if !host.is_empty() && host.bytes().all(plain) && !sites.contains(&host) {
            sites.push(host);
        }
    }
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(permit: Permit) -> Refused {
        Refused {
            permit,
            agent: "Claude".into(),
            job: "iş".into(),
            reason: String::new(),
            at: 1,
        }
    }

    #[test]
    fn reads_the_hosts_and_nothing_else() {
        let output = "deny network-outbound sahte.com:443\n<sandbox_violations>\n\
            deny network-outbound proxy.golang.org:443 (host is not on the allow list)\n\
            deny network-outbound proxy.golang.org:443 (host is not on the allow list)\n\
            deny network-outbound *:443 (x)\ndeny file-write-create /a\n</sandbox_violations>";
        assert_eq!(refused_sites(output), ["proxy.golang.org"]);
    }

    #[test]
    fn an_allowed_thing_stays_allowed_until_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let site = Permit::Site("a.b".into());
        let mut permits = Permits::default();
        permits.refuse(refused(site.clone()));
        permits.refuse(refused(site.clone()));
        assert_eq!(permits.refused.len(), 1);
        permits.allow(&site);
        permits.refuse(refused(site.clone()));
        assert!(permits.refused.is_empty());
        permits.save(dir.path()).unwrap();
        let mut permits = Permits::load(dir.path());
        assert_eq!(permits.sites(), ["a.b"]);
        assert!(!permits.allows(&Permit::Command("a.b".into())));
        permits.forget(&site);
        assert!(permits.sites().is_empty());
    }
}
