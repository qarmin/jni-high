//! Choosing documents with the system chooser and reading them as ordinary files.
//!
//! The chooser answers with `content://` addresses, not paths, so every chosen document is copied (a `ContentResolver`
//! stream, done in Java) into a directory of the app, which the rest of the program opens like any other file.

use std::path::{Path, PathBuf};

use super::activity_result::{copy_document, start_pick_for_result};
use crate::{BridgeError, BridgeResult};

pub const ANY_MIME_TYPE: &str = "*/*";
const NO_ANSWER: &str = "the document chooser";

/// Shows the document chooser and returns the chosen documents as `content://` addresses (empty when the user went
/// back). Blocks until the user answers: a worker thread, never the one that draws.
///
/// # Errors
///
/// As `activity_result::start_pick_for_result`; `NoAnswer` when the bridge was dropped before an answer.
pub fn pick_uris(mime_type: &str, multiple: bool) -> BridgeResult<Vec<String>> {
    let outcome = start_pick_for_result(mime_type, multiple)?
        .recv()
        .map_err(|_| BridgeError::NoAnswer(NO_ANSWER))?;
    Ok(if outcome.ok { outcome.uris } else { Vec::new() })
}

/// `pick_uris`, then every document copied into `directory` (made when missing). A name that exists gets a number
/// ("photo (1).jpg"), so choosing twice never overwrites. Empty when the user went back.
///
/// # Errors
///
/// As `pick_uris`, and as `activity_result::copy_document` for the first document that cannot be read.
pub fn pick_files(mime_type: &str, multiple: bool, directory: &Path) -> BridgeResult<Vec<PathBuf>> {
    pick_uris(mime_type, multiple)?
        .iter()
        .map(|uri| copy_document(uri, directory))
        .collect()
}
