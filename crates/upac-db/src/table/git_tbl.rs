use std::{fmt::Display, str::FromStr};

use serde::Serialize;
use welds::{
    WeldsModel,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    model_traits::PrimaryKeyValue,
    query::builder::QueryBuilder,
};

use crate::{
    HTTP_PREFIX, HTTPS_PREFIX,
    db_column_types::Ymdh,
    normalize_url,
    welds_extras::{CrudTable, MigraTable},
};

#[derive(
    Debug, Default, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, sqlx::Type,
)]
#[sqlx(transparent)]
pub struct GitRepoId(String);

impl GitRepoId {
    pub fn host(&self) -> String {
        self.0
            .split("/")
            .next()
            .expect("Must have first path segment")
            .to_string()
    }

    pub fn user(&self) -> String {
        self.0
            .split("/")
            .nth(1)
            .expect("Must have second path segment")
            .to_string()
    }

    pub fn name(&self) -> Option<String> {
        self.0.split("/").nth(2).map(|item| item.to_string())
    }

    pub fn sub_path(&self) -> Option<String> {
        self.0.splitn(4, "/").last().map(|item| item.to_string())
    }
}

impl Display for GitRepoId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for GitRepoId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if !s.starts_with(HTTP_PREFIX) && !s.starts_with(HTTPS_PREFIX) {
            return Err(format!(
                "Repo url {s} did not start with {HTTP_PREFIX} or {HTTPS_PREFIX}"
            ));
        }
        let normalized = normalize_url(s);
        let mut segments = normalized
            .splitn(2, "/")
            .filter(|item| !item.trim().is_empty());
        let (host, owner, rest) = (segments.next(), segments.next(), segments.next());
        let mut host = host.ok_or("Missing host")?.to_string();
        if host == "www.github.com" {
            host = "github.com".into();
        }
        let owner = owner.ok_or("Missing owner")?.to_string();
        let mut finalized = format!("{host}/{owner}");
        if let Some(valid_name) = rest {
            finalized.push('/');
            finalized.push_str(valid_name);
        }
        Ok(GitRepoId(finalized))
    }
}

#[derive(
    Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, WeldsModel,
)]
#[welds(table = "git_repos")]
pub struct GitRepoRow {
    #[welds(primary_key)]
    pub id: GitRepoId,

    pub date_created: Ymdh,
    pub date_pushed: Option<Ymdh>,
    pub date_updated: Ymdh,
    pub default_branch: String,
    pub description: Option<String>,
    pub forks: i32,
    pub homepage: Option<String>,
    pub is_archived: bool,
    pub stars: i32,
    pub topic_01: Option<String>,
    pub topic_02: Option<String>,
    pub topic_03: Option<String>,
    pub topic_04: Option<String>,
    pub topic_05: Option<String>,
    pub topic_06: Option<String>,
    pub topic_07: Option<String>,
    pub topic_08: Option<String>,
    pub topic_09: Option<String>,
    pub topic_10: Option<String>,
}

impl MigraTable<GitRepoRow> for GitRepoRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_id())
            .id(|c| c("id", Type::String))
            .column(|c| c("date_created", Type::Int))
            .column(|c| c("date_pushed", Type::Int).is_null())
            .column(|c| c("date_updated", Type::Int).create_index())
            .column(|c| c("default_branch", Type::String))
            .column(|c| c("description", Type::String).is_null())
            .column(|c| c("forks", Type::Int))
            .column(|c| c("homepage", Type::String).is_null())
            .column(|c| c("is_archived", Type::Bool))
            .column(|c| c("stars", Type::Int).create_index())
            .column(|c| c("topic_01", Type::String).is_null())
            .column(|c| c("topic_02", Type::String).is_null())
            .column(|c| c("topic_03", Type::String).is_null())
            .column(|c| c("topic_04", Type::String).is_null())
            .column(|c| c("topic_05", Type::String).is_null())
            .column(|c| c("topic_06", Type::String).is_null())
            .column(|c| c("topic_07", Type::String).is_null())
            .column(|c| c("topic_08", Type::String).is_null())
            .column(|c| c("topic_09", Type::String).is_null())
            .column(|c| c("topic_10", Type::String).is_null());

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }
}

impl CrudTable<GitRepoRow> for GitRepoRow {
    fn find_self(
        primary_key: <GitRepoRow as PrimaryKeyValue>::PrimaryKeyType,
    ) -> QueryBuilder<GitRepoRow> {
        GitRepoRow::where_col(|c| c.id.equal(primary_key.clone()))
    }

    fn find_primary_keys(
        primary_keys: &[<GitRepoRow as PrimaryKeyValue>::PrimaryKeyType],
    ) -> QueryBuilder<GitRepoRow> {
        GitRepoRow::all()
            .order_by_asc(|c| c.id)
            .where_col(|c| c.id.in_list(primary_keys))
    }
}
