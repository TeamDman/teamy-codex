#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveThreadsArchiveFilter {
    NonArchived,
    Archived,
    All,
}
