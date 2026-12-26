mod collect_cargo;
mod collect_git_repos;
mod collector;
pub use collector::*;

#[tokio::main]
async fn main() {
    collect_all().await;
}
