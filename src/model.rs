use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub encoding: String,
    pub archive: String,
    pub root: u64,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveMember {
    pub id: String,
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alias {
    pub scope: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub kind: String,
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    pub aliases: Vec<Alias>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    #[serde(rename = "sourceID")]
    pub source_id: String,
    #[serde(rename = "parentID")]
    pub parent_id: String,
    pub title: String,
    pub folder: String,
    pub filename: String,
    pub hidden: bool,
    pub content: Content,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partial {
    pub id: String,
    #[serde(rename = "sourceID")]
    pub source_id: String,
    pub title: String,
    pub content: Content,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteImageBinding {
    pub scope: String,
    #[serde(rename = "imageID")]
    pub image_id: String,
    #[serde(rename = "resourceAlias")]
    pub resource_alias: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bindings {
    pub pages: BTreeMap<String, String>,
    pub partials: BTreeMap<String, String>,
    #[serde(rename = "siteImages")]
    pub site_images: Vec<SiteImageBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub owner: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Site {
    pub title: String,
    pub url: String,
    #[serde(rename = "homePageID")]
    pub home_page_id: String,
    #[serde(rename = "customCode")]
    pub custom_code: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub site: Site,
    pub pages: Vec<Page>,
    pub partials: Vec<Partial>,
    pub resources: Vec<Resource>,
    pub archives: Vec<ArchiveMember>,
    pub bindings: Bindings,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub phase: &'static str,
    pub completed: usize,
    pub total: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub pages: usize,
    pub partials: usize,
    pub resources: usize,
    pub images: usize,
    pub archives: usize,
    pub warnings: Vec<Warning>,
}

impl Manifest {
    pub fn report(&self) -> Report {
        Report {
            pages: self.pages.len(),
            partials: self.partials.len(),
            resources: self.resources.len(),
            images: self.resources.iter().filter(|r| r.kind == "image").count(),
            archives: self.archives.len(),
            warnings: self.warnings.clone(),
        }
    }
}
