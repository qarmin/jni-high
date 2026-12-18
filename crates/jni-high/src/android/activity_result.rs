//! Answers of activities and permission dialogs that an app without a Java class of its own (`NativeActivity`) never
//! hears: `onActivityResult` and `onRequestPermissionsResult` are methods of the activity.
//!
//! A 4 KB dex (`java/io/github/jni_high/ResultFragment.java`, rebuilt by `scripts/android_dex.sh`) with a view-less
//! fragment is loaded at run time through `load_dex` (so Android older than 8 takes its `DexClassLoader` fallback).
//! The fragment starts the activity or the dialog and calls back with the answer, which arrives on a channel.
//!
//! Limit: a fragment exists only while a request is open, but if the system kills the process in that time it restores
//! the fragment by its class name when the app comes back and the app's own class loader does not know the class: the
//! app crashes once on that start.

use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex, Once, PoisonError,
        atomic::{AtomicI32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
};

use crate::{
    AndroidContext, BridgeError, BridgeResult, android::permissions::PERMISSION_PREFIX, android_bridge,
    storage::tree_uri_path,
};

const FIRST_REQUEST_CODE: i32 = 0x2e10;
const REQUEST_CODES: i32 = 0x1000;
const ACTION_OPEN_DOCUMENT_TREE: &str = "android.intent.action.OPEN_DOCUMENT_TREE";
const LINE: char = '\n';
const GRANTED: char = '1';

android_bridge! {
    dex = include_bytes!("../../dex/result_fragment.dex"),

    class ResultFragment {
        java_name = "io.github.jni_high.ResultFragment",

        static fn launch_action(action: &str, request_code: i32);
        static fn ask_permissions(names: &str, request_code: i32);

        callback fn deliver_activity(request_code: i32, ok: bool, uri: Option<String>);
        callback fn deliver_permissions(request_code: i32, answers: String);
    }
}

/// What an activity started with `start_action_for_result` answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityOutcome {
    /// The user confirmed (`RESULT_OK`) and did not go back.
    pub ok: bool,
    /// `Intent.getData()` as text (the tree of a directory chooser, a document).
    pub uri: Option<String>,
}

/// What the user answered to a permission dialog: every permission by its full name and whether it is granted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOutcome {
    pub granted: Vec<(String, bool)>,
}

enum Pending {
    Activity(Sender<ActivityOutcome>),
    Permissions(Sender<PermissionOutcome>),
}

static PENDING: LazyLock<Mutex<HashMap<i32, Pending>>> = LazyLock::new(Mutex::default);
static NEXT_CODE: AtomicI32 = AtomicI32::new(0);
static HANDLERS: Once = Once::new();

fn install_handlers() {
    HANDLERS.call_once(|| {
        ResultFragment::set_deliver_activity(|code, ok, uri| {
            if let Some(Pending::Activity(sender)) = take(code) {
                let _ = sender.send(ActivityOutcome { ok, uri });
            }
        });
        ResultFragment::set_deliver_permissions(|code, answers| {
            if let Some(Pending::Permissions(sender)) = take(code) {
                let _ = sender.send(PermissionOutcome {
                    granted: parse_answers(&answers),
                });
            }
        });
    });
}

fn take(code: i32) -> Option<Pending> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).remove(&code)
}

fn register(pending: Pending) -> i32 {
    let code = FIRST_REQUEST_CODE + NEXT_CODE.fetch_add(1, Ordering::Relaxed).rem_euclid(REQUEST_CODES);
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(code, pending);
    code
}

fn parse_answers(answers: &str) -> Vec<(String, bool)> {
    answers
        .split(LINE)
        .filter_map(|line| line.rsplit_once('='))
        .map(|(name, flag)| (name.to_owned(), flag.starts_with(GRANTED)))
        .collect()
}

/// Starts the activity of the intent action `action` (no extras: `OPEN_DOCUMENT_TREE`, `OPEN_DOCUMENT`'s siblings)
/// and returns the channel its answer comes on, once the user has chosen or gone back. Block on `recv` from a worker
/// thread, never from the one that draws.
///
/// # Errors
///
/// A missing context, or Java refusing the call; the pending request is dropped then.
pub fn start_action_for_result(action: &str) -> BridgeResult<Receiver<ActivityOutcome>> {
    AndroidContext::current()?;
    let (sender, receiver) = channel();
    install_handlers();
    let code = register(Pending::Activity(sender));
    ResultFragment::launch_action(action, code).inspect_err(|_| {
        take(code);
    })?;
    Ok(receiver)
}

/// Shows the system directory chooser and waits for the answer: the tree's `content://` address, or `None` when the
/// user went back. Blocks, so call it from a worker thread. `storage::tree_uri_path` turns the address into a path.
///
/// # Errors
///
/// As `start_action_for_result`, and `NoAnswer` when the bridge was dropped before an answer.
pub fn pick_directory_uri() -> BridgeResult<Option<String>> {
    let outcome = start_action_for_result(ACTION_OPEN_DOCUMENT_TREE)?
        .recv()
        .map_err(|_| BridgeError::NoAnswer("the directory chooser"))?;
    Ok(outcome.uri.filter(|_| outcome.ok))
}

/// Like `pick_directory_uri`, as a path of the shared storage; `None` when the user went back or the address is no
/// tree of the storage.
///
/// # Errors
///
/// As `pick_directory_uri`.
pub fn pick_directory() -> BridgeResult<Option<std::path::PathBuf>> {
    Ok(pick_directory_uri()?.and_then(|uri| tree_uri_path(&uri)))
}

/// Asks for permissions (full names, or short ones such as `POST_NOTIFICATIONS`) and returns the channel the user's
/// answer comes on. A permission the manifest does not declare is answered as denied at once.
///
/// # Errors
///
/// As `start_action_for_result`.
pub fn request_permissions_for_result(names: &[&str]) -> BridgeResult<Receiver<PermissionOutcome>> {
    AndroidContext::current()?;
    let (sender, receiver) = channel();
    install_handlers();
    let code = register(Pending::Permissions(sender));
    let joined = names
        .iter()
        .map(|name| {
            if name.contains('.') {
                (*name).to_owned()
            } else {
                format!("{PERMISSION_PREFIX}{name}")
            }
        })
        .collect::<Vec<_>>()
        .join(&LINE.to_string());
    ResultFragment::ask_permissions(&joined, code).inspect_err(|_| {
        take(code);
    })?;
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_one_permission_per_line() {
        assert_eq!(
            parse_answers("android.permission.CAMERA=1\nandroid.permission.RECORD_AUDIO=0"),
            [
                ("android.permission.CAMERA".to_owned(), true),
                ("android.permission.RECORD_AUDIO".to_owned(), false)
            ]
        );
        assert!(parse_answers("").is_empty());
    }
}
