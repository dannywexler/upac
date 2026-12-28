use std::{fmt::Display, str::FromStr};

use salvo::oapi::ToSchema;
use serde::{Deserialize, Serialize};
use welds::{
    WeldsError, WeldsModel,
    exts::VecStateExt,
    migrations::{MigrationStep, TableState, create_table, types::Type},
    model_traits::PrimaryKeyValue,
    query::{
        builder::{ManualParam, QueryBuilder},
        clause::{AsFieldName, Basic, ClauseColVal, Text},
    },
};

use crate::{
    BulkUpsertOutcome, DbOp,
    db_column_types::Ymdh,
    db_connections::get_read_db_conn,
    db_queries::UpkgQueryParams,
    start_db_span,
    table::{
        cargo_tbl::CargoCrateInfo,
        git_tbl::{GitRepoId, GitRepoRow},
    },
    welds_extras::{CrudTable, MigraTable, OrderableNewType},
};

const ID_DELIMETER: &str = ":";

#[derive(Debug, Clone, Copy)]
pub enum UpkgPackageManager {
    Cargo,
}

impl Display for UpkgPackageManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            UpkgPackageManager::Cargo => "cargo",
        };
        f.write_str(label)
    }
}

impl FromStr for UpkgPackageManager {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let pms = [UpkgPackageManager::Cargo];
        for (idx, pm_label) in pms.iter().map(|pm| pm.to_string()).enumerate() {
            if s.starts_with(format!("{pm_label}{ID_DELIMETER}").as_str()) {
                return Ok(pms[idx]);
            }
        }
        Err(format!("Unknown package manager: {s}"))
    }
}

pub enum UpkgIdPieces {
    Cargo { crate_name: String },
}

impl From<UpkgId> for UpkgIdPieces {
    fn from(value: UpkgId) -> Self {
        let pkg_name = value.pkg_name();
        match value.pkg_manager() {
            UpkgPackageManager::Cargo => UpkgIdPieces::Cargo {
                crate_name: pkg_name,
            },
        }
    }
}

#[derive(
    Debug, Default, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, sqlx::Type,
)]
#[sqlx(transparent)]
pub struct UpkgId(String);

impl UpkgId {
    pub fn cargo(crate_name: impl AsRef<str>) -> Self {
        UpkgId(format!(
            "{}{}{}",
            UpkgPackageManager::Cargo,
            ID_DELIMETER,
            crate_name.as_ref()
        ))
    }

    pub fn pkg_manager(&self) -> UpkgPackageManager {
        self.0.parse::<UpkgPackageManager>().unwrap_or_else(|err| {
            panic!(
                "Must be able to parse upkg_id: {}\nGot error: {}",
                self.0, err
            )
        })
    }

    pub fn pkg_name(&self) -> String {
        self.0
            .split(ID_DELIMETER)
            .nth(1)
            .unwrap_or_else(|| {
                panic!(
                    "UpkgIds always has some text after {ID_DELIMETER}\nGot {}",
                    self.0
                )
            })
            .to_string()
    }

    pub fn pieces(&self) -> UpkgIdPieces {
        self.clone().into()
    }
}

impl Display for UpkgId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub trait FindableUpkgId {
    fn like(self, v: UpkgPackageManager) -> Box<ClauseColVal<UpkgId>>;
}

impl FindableUpkgId for Basic<UpkgId> {
    fn like(self, v: UpkgPackageManager) -> Box<ClauseColVal<UpkgId>> {
        let inner = format!("{v}{ID_DELIMETER}%");
        Text::<UpkgId>::new(self.colname(), self.fieldname()).like(UpkgId(inner))
    }
}

#[derive(
    Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, WeldsModel,
)]
#[welds(table = "upkgs")]
#[welds(BelongsTo(git_repo, GitRepoRow, "repository_id"))]
pub struct UpkgRow {
    #[welds(primary_key)]
    pub upkg_id: UpkgId,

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
    pub date_created: Option<Ymdh>,
    pub date_updated: Ymdh,
    pub description: Option<String>,
    pub documentation_url: Option<String>,
    pub has_binary: bool,
    pub homepage_url: Option<String>,
    pub is_library: bool,
    pub keyword_01: Option<String>,
    pub keyword_02: Option<String>,
    pub keyword_03: Option<String>,
    pub keyword_04: Option<String>,
    pub keyword_05: Option<String>,
    pub keyword_06: Option<String>,
    pub keyword_07: Option<String>,
    pub keyword_08: Option<String>,
    pub keyword_09: Option<String>,
    pub keyword_10: Option<String>,
    pub repository_id: Option<GitRepoId>,
    pub version: String,

    // Cargo-specific columns
    pub cargo_all_time_downloads: Option<i64>,
    pub cargo_recent_downloads: Option<i64>,
}

impl UpkgRow {
    pub async fn bulk_upsert_cargo_crates(
        found_crates: Vec<UpkgRow>,
    ) -> Result<BulkUpsertOutcome, WeldsError> {
        let all_existing_items = Self::find_all_cargo_crates().await?;
        let mut sorted_crates = found_crates;
        sorted_crates.sort_by_key(|c| c.upkg_id.clone());
        Self::zz_bulk_upsert(all_existing_items, sorted_crates).await
    }

    async fn find_all_cargo_crates() -> Result<Vec<UpkgRow>, WeldsError> {
        let span = start_db_span(
            DbOp::BulkGet,
            Self::table_name(),
            "that are cargo crates. Found {db.bulk_get.found_rows}",
        );
        let all_existing_items = UpkgRow::all()
            .order_by_asc(|c| c.upkg_id)
            .where_col(|c| c.upkg_id.like(UpkgPackageManager::Cargo))
            .run(&get_read_db_conn().await)
            .await?
            .into_inners();
        span.db_attr("bulk_get.found_rows", all_existing_items.len());
        Ok(all_existing_items)
    }
}

impl MigraTable<UpkgRow> for UpkgRow {
    fn migration_create(_state: &TableState) -> welds::errors::Result<MigrationStep> {
        let tbl = create_table(Self::table_id())
            .id(|c| c("upkg_id", Type::String))
            .column(|c| c("binary_01", Type::String).is_null())
            .column(|c| c("binary_02", Type::String).is_null())
            .column(|c| c("binary_03", Type::String).is_null())
            .column(|c| c("binary_04", Type::String).is_null())
            .column(|c| c("binary_05", Type::String).is_null())
            .column(|c| c("binary_06", Type::String).is_null())
            .column(|c| c("binary_07", Type::String).is_null())
            .column(|c| c("binary_08", Type::String).is_null())
            .column(|c| c("binary_09", Type::String).is_null())
            .column(|c| c("binary_10", Type::String).is_null())
            .column(|c| c("date_created", Type::Int).is_null())
            .column(|c| c("date_updated", Type::Int).create_index())
            .column(|c| c("description", Type::String).is_null())
            .column(|c| c("documentation_url", Type::String).is_null())
            .column(|c| c("has_binary", Type::Bool))
            .column(|c| c("homepage_url", Type::String).is_null())
            .column(|c| c("is_library", Type::Bool))
            .column(|c| c("keyword_01", Type::String).is_null())
            .column(|c| c("keyword_02", Type::String).is_null())
            .column(|c| c("keyword_03", Type::String).is_null())
            .column(|c| c("keyword_04", Type::String).is_null())
            .column(|c| c("keyword_05", Type::String).is_null())
            .column(|c| c("keyword_06", Type::String).is_null())
            .column(|c| c("keyword_07", Type::String).is_null())
            .column(|c| c("keyword_08", Type::String).is_null())
            .column(|c| c("keyword_09", Type::String).is_null())
            .column(|c| c("keyword_10", Type::String).is_null())
            .column(|c| c("repository_id", Type::String).is_null())
            .column(|c| c("version", Type::String))
            .column(|c| c("cargo_all_time_downloads", Type::IntBig).is_null())
            .column(|c| {
                c("cargo_recent_downloads", Type::IntBig)
                    .is_null()
                    .create_index()
            });

        Ok(MigrationStep::new(
            format!("create_{}", Self::table_name()).leak(),
            tbl,
        ))
    }
}

impl CrudTable<UpkgRow> for UpkgRow {
    fn find_self(
        primary_key: <UpkgRow as PrimaryKeyValue>::PrimaryKeyType,
    ) -> QueryBuilder<UpkgRow> {
        UpkgRow::where_col(|c| c.upkg_id.equal(primary_key.clone()))
    }

    fn find_primary_keys(
        primary_keys: &[<UpkgRow as PrimaryKeyValue>::PrimaryKeyType],
    ) -> QueryBuilder<UpkgRow> {
        UpkgRow::all()
            .order_by_asc(|c| c.upkg_id)
            .where_col(|c| c.upkg_id.in_list(primary_keys))
    }

    fn skip_text_search_columns() -> Vec<String> {
        [
            "binary_01",
            "binary_02",
            "binary_03",
            "binary_04",
            "binary_05",
            "binary_06",
            "binary_07",
            "binary_08",
            "binary_09",
            "binary_10",
            "documentation_url",
            "homepage_url",
            "repository_id",
            "version",
        ]
        .iter()
        .map(|item| item.to_string())
        .collect()
    }
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(tag = "package_type")]
pub enum UpkgInfo {
    CargoCrate(CargoCrateInfo),
}

impl UpkgInfo {
    async fn get_any(upkg_id: UpkgId) -> Result<Option<UpkgInfo>, WeldsError> {
        let upkg_data_set = UpkgRow::find_self(upkg_id)
            .include(|r| r.git_repo)
            .limit(1)
            .run(&get_read_db_conn().await)
            .await?;

        let upkg_row = match upkg_data_set.get(0) {
            Some(row) => row,
            None => return Ok(None),
        };

        let info = match upkg_row.upkg_id.pkg_manager() {
            UpkgPackageManager::Cargo => UpkgInfo::CargoCrate(upkg_row.into()),
        };

        Ok(Some(info))
    }

    pub async fn get_cargo_crate(
        crate_name: impl AsRef<str>,
    ) -> Result<Option<CargoCrateInfo>, WeldsError> {
        if let Some(item) = Self::get_any(UpkgId::cargo(crate_name)).await? {
            match item {
                UpkgInfo::CargoCrate(cargo_crate_info) => {
                    return Ok(Some(cargo_crate_info));
                }
            }
        }
        Ok(None)
    }

    pub async fn find_any(upk_qp: UpkgQueryParams) -> Result<Vec<UpkgInfo>, WeldsError> {
        let mut qb = UpkgRow::all()
            .order_by_desc(|c| c.cargo_recent_downloads)
            .order_by_desc(|c| c.date_updated);

        if let Some(days_ago) = upk_qp.days_ago_updated {
            let min_updated = Ymdh::now().offset_days(-(days_ago as i32));
            qb = qb.where_col(|c| c.date_updated.gt(min_updated));
        }

        if let Some(min_recent_dls) = upk_qp.min_recent_downloads {
            qb = qb.where_col(|c| c.cargo_recent_downloads.gt(min_recent_dls as i64));
        }

        if let Some(search_term) = upk_qp.search_term {
            let term = format!("%{}%", search_term);
            let mut params = ManualParam::new();
            let skip_cols = UpkgRow::skip_text_search_columns();
            let sql = UpkgRow::all_text_search_columns()
                .iter()
                .filter(|item| !skip_cols.contains(item))
                .map(|item| {
                    params.push_mut(term.clone());
                    format!("$.{item} LIKE ?")
                })
                .collect::<Vec<_>>()
                .join(" OR ");
            let sql = format!("({sql})").leak();
            qb = qb.where_manual2(sql, params);
        };

        let results: Vec<_> = qb
            .include(|r| r.git_repo)
            .limit(20)
            .run(&get_read_db_conn().await)
            .await?
            .iter()
            .map(|upkg_row| match upkg_row.upkg_id.pkg_manager() {
                UpkgPackageManager::Cargo => UpkgInfo::CargoCrate(upkg_row.into()),
            })
            .collect();
        Ok(results)
    }
}
