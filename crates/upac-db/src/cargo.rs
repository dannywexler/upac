use welds::WeldsModel;

use crate::db_column_types::Ymdh;
use crate::git::GitRepoId;

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
pub struct CrateRow {
    pub all_time_downloads: i64,
    pub category_1: Option<String>,
    pub category_2: Option<String>,
    pub category_3: Option<String>,
    pub category_4: Option<String>,
    pub category_5: Option<String>,
    pub date_created: Ymdh,
    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation: Option<String>,
    pub has_binary: bool,
    pub has_library: bool,
    pub homepage: Option<String>,
    pub keyword_1: Option<String>,
    pub keyword_2: Option<String>,
    pub keyword_3: Option<String>,
    pub keyword_4: Option<String>,
    pub keyword_5: Option<String>,
    pub name: String,
    pub recent_downloads: i64,
    pub repository_id: Option<GitRepoId>,
    pub version: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
pub struct CrateNameToBinaryNameRow {
    pub crate_name: String,
    pub binary_name: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
pub struct CrateNameToFeaturesRow {
    pub crate_name: String,
    pub feature_key: String,
    pub feature_value: Option<String>,
}
