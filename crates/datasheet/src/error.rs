use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OpenError {
    #[error("The file is not a readable document.")]
    Invalid,
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LoadError {
    #[error("The address is empty.")]
    Empty,
    #[error("Only web addresses and local file paths are supported.")]
    Unsupported,
    #[error("{0}")]
    Failed(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RenderError {
    #[error("That page is out of range.")]
    PageOutOfRange,
    #[error("{0}")]
    Failed(String),
}

/// Page storage read or write failure for the browser datasheet cache.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PageStoreError {
    /// Plain detail from the page storage layer.
    #[error("{0}")]
    Message(String),
}

/// Why a browser datasheet cache operation failed.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum BrowserCacheError {
    /// The page storage layer reported a read or write failure.
    #[error(transparent)]
    Store(#[from] PageStoreError),
    /// The link failed datasheet cache gate rules.
    #[error("That datasheet link cannot be saved in the cache.")]
    LinkNotStorable,
    /// The bytes failed PDF validation before storage.
    #[error("{0}")]
    RejectedPdf(String),
    /// The PDF exceeds the configured raw byte cap before encoding.
    #[error("That PDF is too large to cache (limit about {raw_max} bytes of PDF).")]
    PdfTooLarge {
        /// Largest raw PDF size the cache accepts, in bytes.
        raw_max: u64,
    },
    /// LRU eviction could not make room for this PDF beside the others.
    #[error("That PDF does not fit in the datasheet cache with the other saved files.")]
    DoesNotFitInCache,
    /// Serializing or parsing the datasheet index JSON failed.
    #[error("Could not encode the datasheet index.")]
    EncodeIndex,
    /// A blob remove during eviction failed and the store was restored.
    #[error("Could not free space in the datasheet cache.")]
    FreeSpaceFailed,
    /// Writing encoded PDF bytes to page storage failed.
    #[error("Could not store the datasheet bytes.")]
    BlobWriteFailed,
    /// Writing the datasheet index after a successful blob write failed.
    #[error("Could not update the datasheet index.")]
    IndexUpdateFailed,
    /// Cached base64 did not decode to bytes.
    #[error("Cached datasheet bytes are not valid.")]
    InvalidCachedBytes,
    /// Design recovery plus this PDF would not survive the next browser save.
    #[error("The open design is too large to keep a saved datasheet copy in page storage.")]
    CannotPersistWithRecovery,
}
