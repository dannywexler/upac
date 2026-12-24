#[derive(Debug, Default)]
pub struct UpkgQueryParams {
    pub search_term: Option<String>,
    pub page_num: Option<u8>,
    pub days_ago_updated: Option<u16>,
    pub min_recent_downloads: Option<u32>,
}
