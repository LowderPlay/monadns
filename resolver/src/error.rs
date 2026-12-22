#[derive(Debug, thiserror::Error)]
pub enum InitialSyncFailed {
    #[error("List saved, sync failed: {0}")]
    List(#[source] anyhow::Error),
    #[error("Source saved, sync failed: {0}")]
    Source(#[source] anyhow::Error),
}

#[derive(Debug, thiserror::Error)]
#[error("Record not found")]
pub struct RecordNotFound;

#[derive(Debug, thiserror::Error)]
#[error("nft {0}")]
pub struct NftFailure(pub String);
