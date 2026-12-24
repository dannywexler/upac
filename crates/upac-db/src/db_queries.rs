#[derive(Debug, Default)]
pub struct UpkgQueryParams {
    pub search_term: Option<String>,
    pub page_num: Option<u8>,
}
