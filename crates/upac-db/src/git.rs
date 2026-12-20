use std::str::FromStr;

use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    query::builder::QueryBuilder,
};

use crate::{
    db_column_types::Ymdh,
    welds_extras::{MigraTable, numeric_newtype_column},
};

const HTTP: &str = "http://";
const HTTPS: &str = "http://";

#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, WeldsModel)]
#[welds(table = "git_repos")]
pub struct GitRepoRow {
    #[welds(primary_key)]
    pub id: GitRepoId,

    pub custom_host: Option<String>,
    pub date_created: Option<Ymdh>,
    pub date_fetched: Option<Ymdh>,
    pub date_updated: Option<Ymdh>,
    pub default_branch: Option<String>,
    pub host_is_codeberg: bool,
    pub host_is_github: bool,
    pub host_is_gitlab: bool,
    pub name: Option<String>,
    pub owner: String,
}

impl MigraTable<GitRepoRow, GitRepoId> for GitRepoRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_name())
            .id(|c| c("id", Type::IntBig))
            .column(|c| c("custom_host", Type::String).is_null())
            .column(|c| c("date_created", Type::Int).is_null())
            .column(|c| c("date_fetched", Type::Int).is_null())
            .column(|c| c("date_updated", Type::Int).is_null())
            .column(|c| c("default_branch", Type::String).is_null())
            .column(|c| c("host_is_codeberg", Type::Bool))
            .column(|c| c("host_is_github", Type::Bool))
            .column(|c| c("host_is_gitlab", Type::Bool))
            .column(|c| c("name", Type::String).is_null())
            .column(|c| c("owner", Type::String));

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }

    fn find_self(primary_key: GitRepoId) -> QueryBuilder<GitRepoRow> {
        GitRepoRow::where_col(|col| col.id.equal(primary_key))
    }
}

numeric_newtype_column!(GitRepoId, i64);

impl GitRepoId {
    pub fn new(
        host: impl AsRef<str>,
        owner: impl AsRef<str>,
        name: Option<String>,
    ) -> Self {
        let joined = [
            host.as_ref(),
            owner.as_ref(),
            name.unwrap_or("".into()).as_str(),
        ]
        .map(|item| item.trim_matches('/'))
        .join("/");
        let rhash = rapidhash::v3::rapidhash_v3(joined.as_bytes());
        GitRepoId(rhash as i64)
    }
}

impl FromStr for GitRepoRow {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut normalized = s
            .trim()
            .trim_start_matches(HTTP)
            .trim_start_matches(HTTPS)
            .trim_end_matches(".git")
            .trim_end_matches("/")
            .splitn(2, "/");
        let (host, owner, name) =
            (normalized.next(), normalized.next(), normalized.next());
        let mut host = host.ok_or("Missing host")?.to_string();
        if host == "www.github.com" {
            host = "github.com".into();
        }
        let owner = owner.ok_or("Missing owner")?.to_string();
        let name = name.map(|item| item.to_string());
        let id = GitRepoId::new(host.clone(), owner.clone(), name.clone());
        let mut custom_host: Option<String> = None;
        let mut host_is_codeberg = false;
        let mut host_is_github = false;
        let mut host_is_gitlab = false;
        if host == "github.com" {
            host_is_github = true;
        } else if host == "gitlab.com" {
            host_is_gitlab = true;
        } else if host == "codeberg.org" {
            host_is_codeberg = true
        } else {
            custom_host = Some(host);
        }
        Ok(GitRepoRow {
            custom_host,
            date_created: None,
            date_fetched: None,
            date_updated: None,
            default_branch: None,
            host_is_codeberg,
            host_is_github,
            host_is_gitlab,
            id,
            name,
            owner,
        })
    }
}
