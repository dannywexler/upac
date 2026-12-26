use std::{
    fmt::Display,
    str::FromStr,
    sync::LazyLock,
    time::{Duration, Instant},
};

use fluent_io::{fetch::headers::ResponseHeaders, url::Hurl};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use upac_db::{
    table::git_tbl::{GitRepoId, GitRepoRow},
    welds_extras::CrudTable,
};
use upac_fetching::{
    fetch_manager::FetchableItem,
    fetching::{FetchItOptions, GITHUB_API, fetch_it_with_options},
};
use upac_tracing::humanize_nanos;

static GITHUB_API_HURL: LazyLock<Hurl> = LazyLock::new(|| {
    Hurl::parse_string(GITHUB_API).expect("Github api must be a valid Hurl")
});

const GITHUB_HOST: &str = "github.com";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RawGithubRepoInfo {
    pub archived: bool,
    pub created_at: Timestamp,
    pub default_branch: String,
    pub description: Option<String>,
    pub forks_count: i32,
    pub full_name: String, // 'user_name/repo_name'
    pub homepage: Option<String>,
    pub pushed_at: Timestamp,
    pub stargazers_count: i32,
    pub topics: Vec<String>,
    pub updated_at: Timestamp,
}

impl From<RawGithubRepoInfo> for GitRepoRow {
    fn from(gr: RawGithubRepoInfo) -> Self {
        let combined_id = format!("https://{}/{}", GITHUB_HOST, gr.full_name);
        let id = combined_id.parse::<GitRepoId>().unwrap_or_else(|err_msg| {
            panic!("Must be able to parse {combined_id} as a valid GitRepoId\nGot error {err_msg}")
        });

        GitRepoRow {
            date_created: gr.created_at.into(),
            date_pushed: Some(gr.pushed_at.into()),
            date_updated: gr.updated_at.into(),
            default_branch: gr.default_branch,
            description: gr.description,
            forks: gr.forks_count,
            homepage: gr.homepage.filter(|hp| !hp.is_empty()),
            id,
            is_archived: gr.archived,
            stars: gr.stargazers_count,
            topic_01: gr.topics.get(0).cloned(),
            topic_02: gr.topics.get(1).cloned(),
            topic_03: gr.topics.get(2).cloned(),
            topic_04: gr.topics.get(3).cloned(),
            topic_05: gr.topics.get(4).cloned(),
            topic_06: gr.topics.get(5).cloned(),
            topic_07: gr.topics.get(6).cloned(),
            topic_08: gr.topics.get(7).cloned(),
            topic_09: gr.topics.get(8).cloned(),
            topic_10: gr.topics.get(9).cloned(),
        }
    }
}

#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub enum FetchableGitHost {
    Github,
}

impl FetchableGitHost {
    pub fn to_api_hurl(&self) -> Hurl {
        match self {
            FetchableGitHost::Github => GITHUB_API_HURL.clone(),
        }
    }
}

impl Display for FetchableGitHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let msg = match self {
            FetchableGitHost::Github => GITHUB_HOST,
        };
        f.write_str(msg)
    }
}

impl FromStr for FetchableGitHost {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == GITHUB_HOST {
            Ok(FetchableGitHost::Github)
        } else {
            Err(format!("Git host {s} is not currently supported"))
        }
    }
}

#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct GithubUser(String);

impl TryFrom<GitRepoId> for GithubUser {
    type Error = String;

    fn try_from(git_repo_id: GitRepoId) -> Result<Self, Self::Error> {
        let fetchablehost = git_repo_id.host().parse::<FetchableGitHost>()?;
        match fetchablehost {
            FetchableGitHost::Github => Ok(GithubUser(git_repo_id.user())),
        }
    }
}

impl Display for GithubUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct GithubUserReposResponse {
    body: Vec<RawGithubRepoInfo>,
    response_headers: ResponseHeaders,
}

impl FetchableItem for GithubUser {
    async fn fetch_item(&self) -> Option<Timestamp> {
        let mut page = 1;
        loop {
            let mut hurl = GITHUB_API_HURL.clone();
            hurl.add_path_segment("users")
                .add_path_segment(self.0.clone())
                .add_path_segment("repos")
                .add_query(format!(
                    "sort=updated&direction=asc&per_page=100&page={page}"
                ));
            println!("Fetching page {page} of github.com/{}", self.0);
            let start = Instant::now();
            let valid_response = fetch_it_with_options::<GithubUserReposResponse>(
                &hurl,
                FetchItOptions::new(Duration::from_hours(24)).include_response_headers(),
            )
            .await
            .map_err(|fetch_error| {
                println!("ERROR fetching github user {}", self.0);
                println!("{fetch_error}");
            })
            .ok()?;
            let found_repos = valid_response.body;
            println!(
                "Fetched page {page} of github.com/{}. Found {} repos in {}",
                self.0,
                found_repos.len(),
                humanize_nanos(start.elapsed().as_nanos() as u64)
            );
            let most_recently_updated = found_repos[found_repos.len() - 1].updated_at;

            tokio::spawn(async move {
                for found_repo in found_repos {
                    let full_name =
                        format!("github.com/{}", found_repo.full_name.clone());
                    let save_start = Instant::now();
                    GitRepoRow::upsert(found_repo)
                        .await
                        .unwrap_or_else(|err| panic!("Must be able to insert GitRepoRow {full_name}\nGot error: {err}"));
                    println!(
                        "Saved {full_name} to db in {}",
                        humanize_nanos(save_start.elapsed().as_nanos() as u64)
                    );
                }
            });

            if let Some(lnk) = valid_response.response_headers.custom_header("link")
                && lnk.contains(r#">; rel="next", <https://"#)
            {
                page += 1;
            } else {
                return Some(most_recently_updated);
            }
        }
    }
}
