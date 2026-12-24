use jiff::Timestamp;
use salvo::oapi::ToSchema;
use serde::{Deserialize, Serialize};
use welds::dataset::DataAccessGuard;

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

    pub binary_01: Option<String>,
    pub binary_02: Option<String>,
    pub binary_03: Option<String>,
    pub binary_04: Option<String>,
    pub binary_05: Option<String>,
    pub binary_06: Option<String>,
    pub binary_07: Option<String>,
    pub binary_08: Option<String>,
    pub binary_09: Option<String>,
    pub binary_10: Option<String>,
    pub category_1: Option<String>,
    pub category_2: Option<String>,
    pub category_3: Option<String>,
    pub category_4: Option<String>,
    pub category_5: Option<String>,
    pub date_created: Ymdh,
    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation_url: Option<String>,
    pub has_binary: bool,
    pub homepage_url: Option<String>,
    pub keyword_1: Option<String>,
    pub keyword_2: Option<String>,
    pub keyword_3: Option<String>,
    pub keyword_4: Option<String>,
    pub keyword_5: Option<String>,
    pub repository_id: Option<GitRepoId>,
    pub version: String,

    pub all_time_downloads: i64,
    pub is_library: bool,
    pub recent_downloads: i64,
}

impl From<CargoCrateRow> for UpkgRow {
    fn from(crat: CargoCrateRow) -> Self {
        let CargoCrateRow {
            all_time_downloads,
            binary_01,
            binary_02,
            binary_03,
            binary_04,
            binary_05,
            binary_06,
            binary_07,
            binary_08,
            binary_09,
            binary_10,
            category_1,
            category_2,
            category_3,
            category_4,
            category_5,
            date_created,
            date_updated,
            description,
            documentation_url,
            has_binary,
            homepage_url,
            is_library,
            keyword_1,
            keyword_2,
            keyword_3,
            keyword_4,
            keyword_5,
            name,
            recent_downloads,
            repository_id,
            version,
        } = crat;
        Self {
            upkg_id: UpkgId::cargo(name),
            binary_01,
            binary_02,
            binary_03,
            binary_04,
            binary_05,
            binary_06,
            binary_07,
            binary_08,
            binary_09,
            binary_10,
            date_created: Some(date_created),
            date_updated,
            description,
            documentation_url,
            has_binary,
            homepage_url,
            is_library,
            keyword_01: keyword_1,
            keyword_02: keyword_2,
            keyword_03: keyword_3,
            keyword_04: keyword_4,
            keyword_05: keyword_5,
            keyword_06: category_1,
            keyword_07: category_2,
            keyword_08: category_3,
            keyword_09: category_4,
            keyword_10: category_5,
            repository_id,
            version,

            cargo_all_time_downloads: Some(all_time_downloads),
            cargo_recent_downloads: Some(recent_downloads),
        }
    }
}

#[serde_with::skip_serializing_none]
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
pub struct CargoCrateInfo {
    // TODO pub git_repo: Option<GitRepoInfo>,
    pub all_time_downloads: i64,
    pub binaries: Vec<String>,
    pub categories: Vec<String>,
    #[salvo(schema(value_type = String, format = DateTime))]
    pub date_created: Timestamp,
    #[salvo(schema(value_type = String, format = DateTime))]
    pub date_updated: Timestamp,
    #[salvo(schema(value_type = String, required = false))]
    pub description: Option<String>,
    #[salvo(schema(value_type = String, required = false))]
    pub documentation_url: Option<String>,
    pub has_binary: bool,
    #[salvo(schema(value_type = String, required = false))]
    pub homepage_url: Option<String>,
    pub is_library: bool,
    pub keywords: Vec<String>,
    pub name: String,
    pub recent_downloads: i64,
    pub version: String,
}

impl From<DataAccessGuard<'_, UpkgRow>> for CargoCrateInfo {
    fn from(ur: DataAccessGuard<'_, UpkgRow>) -> Self {
        let all_time_downloads = ur
            .cargo_all_time_downloads
            .expect("Must have all_time_downloads");

        let binaries: Vec<String> = [
            ur.binary_01.clone(),
            ur.binary_02.clone(),
            ur.binary_03.clone(),
            ur.binary_04.clone(),
            ur.binary_05.clone(),
            ur.binary_06.clone(),
            ur.binary_07.clone(),
            ur.binary_08.clone(),
            ur.binary_09.clone(),
            ur.binary_10.clone(),
        ]
        .into_iter()
        .filter_map(|item| {
            if let Some(bin) = item {
                return Some(bin);
            }
            None
        })
        .collect();

        let categories: Vec<String> = [
            ur.keyword_06.clone(),
            ur.keyword_07.clone(),
            ur.keyword_08.clone(),
            ur.keyword_09.clone(),
            ur.keyword_10.clone(),
        ]
        .into_iter()
        .filter_map(|item| {
            if let Some(bin) = item {
                return Some(bin);
            }
            None
        })
        .collect();

        let keywords: Vec<String> = [
            ur.keyword_01.clone(),
            ur.keyword_02.clone(),
            ur.keyword_03.clone(),
            ur.keyword_04.clone(),
            ur.keyword_05.clone(),
        ]
        .into_iter()
        .filter_map(|item| {
            if let Some(bin) = item {
                return Some(bin);
            }
            None
        })
        .collect();

        let recent_downloads = ur
            .cargo_recent_downloads
            .expect("Must have recent_downloads");

        CargoCrateInfo {
            all_time_downloads,
            binaries,
            categories,
            date_created: ur.date_created.expect("Must have date_created").into(),
            date_updated: ur.date_updated.into(),
            description: ur.description.clone(),
            documentation_url: ur.documentation_url.clone(),
            has_binary: ur.has_binary,
            homepage_url: ur.homepage_url.clone(),
            is_library: ur.is_library,
            keywords,
            name: ur.upkg_id.pkg_name(),
            recent_downloads,
            version: ur.version.clone(),
        }
    }
}
