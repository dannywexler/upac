use serde::Serialize;

use crate::{
    db_column_types::Ymdh,
    table::{
        git_tbl::GitRepoId,
        upkg_tbl::{UpkgId, UpkgRow},
    },
};

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct CargoCrateRow {
    pub name: String,

    pub date_updated: Ymdh,
    pub date_created: Ymdh,
    pub description: Option<String>,
    pub documentation_url: Option<String>,
    pub homepage_url: Option<String>,
    pub repository_id: Option<GitRepoId>,
    pub version: String,
    pub has_binary: bool,

    pub all_time_downloads: i64,
    pub is_library: bool,
    pub recent_downloads: i64,
}

impl From<CargoCrateRow> for UpkgRow {
    fn from(crat: CargoCrateRow) -> Self {
        let CargoCrateRow {
            name,
            date_updated,
            date_created,
            description,
            documentation_url,
            homepage_url,
            repository_id,
            version,
            has_binary,
            all_time_downloads,
            is_library,
            recent_downloads,
        } = crat;
        Self {
            upkg_id: UpkgId::cargo(name),
            date_created: Some(date_created),
            date_updated,
            description,
            documentation_url,
            has_binary,
            homepage_url,
            is_library,
            repository_id,
            version,

            cargo_all_time_downloads: Some(all_time_downloads),
            cargo_recent_downloads: Some(recent_downloads),
        }
    }
}

// #[derive(Debug)]
// pub struct CargoCrateInfo {
//     pub name: String,
//
//     pub all_time_downloads: i64,
//     pub binaries: Vec<String>,
//     pub date_created: Timestamp,
//     pub date_updated: Timestamp,
//     pub description: Option<String>,
//     pub documentation_url: Option<String>,
//     // pub git_repo: Option<GitRepoRow>,
//     pub has_binary: bool,
//     pub homepage_url: Option<String>,
//     pub is_library: bool,
//     pub keywords: Vec<String>,
//     pub recent_downloads: i64,
//     pub version: String,
// }
