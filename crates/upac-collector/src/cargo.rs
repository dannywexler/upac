use std::{collections::HashMap, sync::LazyLock, time::Instant};

use fluent_io::{
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
};
use jiff::Timestamp;
use serde::{Deserialize, de::DeserializeOwned};
use upac_db::{cargo::CrateRow, git::GitRepoRow};

use crate::{CollectResult, CollectableResult, DATA_FOLDER, OUCH};

static CARGO_DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| DATA_FOLDER.folder("cargo"));

static CARGO_DUMP_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| CARGO_DATA_FOLDER.folder("dump"));

static CARGO_DUMP_FILE: LazyLock<FluentFile> = LazyLock::new(|| {
    FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "dump", "tar.gz")
});

const CARGO_DUMP_URL: &str = "https://static.crates.io/db-dump.tar.gz";

pub async fn collect_cargo() -> CollectResult {
    download_crates_dump().await?;
    extract_crates_dump()?;
    collect_crates()?;
    Ok(())
}

async fn download_crates_dump() -> CollectResult {
    let start = Instant::now();
    println!("download_crates_dump");
    CARGO_DUMP_FILE.download(CARGO_DUMP_URL).await.err_msg()?;
    println!(
        "download_crates_dump Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn extract_crates_dump() -> CollectResult {
    let start = Instant::now();
    println!("extract_crates_dump");
    CARGO_DUMP_FILE
        .archive_decompress(OUCH.clone(), CARGO_DUMP_FOLDER.clone())
        .err_msg()?;
    for csv_file in FluentFile::find_all(CARGO_DUMP_FOLDER.clone())
        .filter(|ff| ff.ext().is_some_and(|ext| ext == "csv"))
    {
        csv_file
            .move_to(&csv_file.with_folder(CARGO_DATA_FOLDER.clone()))
            .err_msg()?;
    }
    println!(
        "extract_crates_dump Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn load_csv<T: DeserializeOwned>(name: &str) -> CollectResult<Vec<T>> {
    let mut valid_items = vec![];
    for item in FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), name, "csv")
        .read_to_structs::<T>()
        .err_msg()?
    {
        match item {
            Ok(valid_item) => valid_items.push(valid_item),
            Err(invalid_item) => return Err(invalid_item.to_string()),
        }
    }
    Ok(valid_items)
}

fn collect_crates() -> CollectResult {
    // let mut crate_rows = vec![];
    let start = Instant::now();
    println!("collect_crates");
    let dump_crates = load_csv::<DumpCrate>("crates")?;
    let first_crate = dump_crates.first().unwrap();
    println!("{first_crate:#?}");
    let mut dump_crate_version_map =
        HashMap::<i64, DumpVersion>::with_capacity(dump_crates.len());
    let mut crate_all_time_downloads_map =
        HashMap::<i64, i64>::with_capacity(dump_crates.len());

    for dump_version in load_csv::<DumpVersion>("versions")? {
        *crate_all_time_downloads_map
            .entry(dump_version.crate_id)
            .or_default() += dump_version.downloads;

        if let Some(existing_version) = dump_crate_version_map.get(&dump_version.crate_id)
            && dump_version.updated_at < existing_version.updated_at
        {
            continue;
        }
        dump_crate_version_map.insert(dump_version.crate_id, dump_version.clone());
    }

    for (index, dump_crate) in dump_crates.iter().enumerate() {
        let matching_version = dump_crate_version_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let all_time_downloads = crate_all_time_downloads_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let has_library = matching_version
            .has_lib
            .as_ref()
            .is_some_and(|has_lib| has_lib == "t");

        let (category_1, category_2, category_3, category_4, category_5) =
            parse_5_multi_values(&matching_version.categories);

        let (keyword_1, keyword_2, keyword_3, keyword_4, keyword_5) =
            parse_5_multi_values(&matching_version.categories);

        let binary_names: Vec<_> = parse_multi_values(
            &matching_version.bin_names.clone().unwrap_or("{}".into()),
        )
        .collect();

        let documentation = if dump_crate.documentation != dump_crate.repository {
            dump_crate.documentation.clone()
        } else {
            None
        };

        let homepage = if dump_crate.homepage != dump_crate.repository {
            dump_crate.homepage.clone()
        } else {
            None
        };

        let maybe_git_repo_row = dump_crate
            .repository
            .as_ref()
            .map(|item| item.parse::<GitRepoRow>().ok())
            .flatten();
        let repository_id = if let Some(git_repo) = maybe_git_repo_row {
            Some(git_repo.id)
        } else {
            None
        };
        let crate_row = CrateRow {
            all_time_downloads: *all_time_downloads,
            category_1,
            category_2,
            category_3,
            category_4,
            category_5,
            date_created: dump_crate.created_at.into(),
            date_updated: dump_crate.updated_at.into(),
            description: dump_crate.description.clone(),
            documentation,
            has_binary: !binary_names.is_empty(),
            has_library,
            homepage,
            keyword_1,
            keyword_2,
            keyword_3,
            keyword_4,
            keyword_5,
            name: dump_crate.name.clone(),
            repository_id,
            version: matching_version.num.clone(),
        };
        // crate_rows.push(crate_row);
        if index % 40_000 == 0 {
            println!("Processed crate {index}");
            println!("{crate_row:#?}")
        }
    }

    println!(
        "collect_crates Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn parse_multi_values(to_parse: &str) -> impl Iterator<Item = String> {
    to_parse
        .trim_matches('{')
        .trim_matches('}')
        .split(",")
        .map(|item| item.to_string())
        .filter(|item| !item.is_empty())
}

fn parse_5_multi_values(
    to_parse: &str,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let mut pieces = parse_multi_values(to_parse);
    (
        pieces.next(),
        pieces.next(),
        pieces.next(),
        pieces.next(),
        pieces.next(),
    )
}

#[allow(unused)]
#[derive(Debug, Deserialize)]
struct DumpCrate {
    pub created_at: Timestamp,
    pub description: Option<String>,
    pub documentation: Option<String>,
    pub homepage: Option<String>,
    pub id: i64,
    pub name: String,
    pub repository: Option<String>,
    pub updated_at: Timestamp,
}

#[allow(unused)]
#[derive(Debug, Deserialize, Clone)]
struct DumpVersion {
    pub bin_names: Option<String>,
    pub categories: String,
    pub crate_id: i64,
    pub downloads: i64,
    pub features: String,
    pub has_lib: Option<String>, // "f" or "t"
    pub keywords: String,
    pub num: String,
    pub updated_at: Timestamp,
}
