use welds::WeldsModel;

use crate::{db_column_types::Ymdh, welds_extras::numeric_newtype_column};

#[derive(Debug, WeldsModel)]
pub struct GitRepoRow {
    custom_host: Option<String>,
    date_created: Ymdh,
    date_fetched: Ymdh,
    date_updated: Ymdh,
    default_branch: String,
    host_is_codeberg: bool,
    host_is_github: bool,
    host_is_gitlab: bool,
    id: GitRepoId,
    name: String,
    owner: String,
}

numeric_newtype_column!(GitRepoId, i64);
