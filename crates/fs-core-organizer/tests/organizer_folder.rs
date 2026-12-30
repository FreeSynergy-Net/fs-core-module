//! Rows of the folder a made module gets: it is judged BEFORE `make`, and every refusal has its own word. A refused folder makes nothing.
//!
//! Pattern: Table of rows - one row per refusal of `FolderRule::check`, then the same through `link_all` with a counting organizer.

#![cfg(unix)]

#[allow(dead_code)]
mod linked_fakes;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use fs_connection_local::Handler;
use fs_core_organizer::{
    FolderRefused, FolderRule, LinkAllRefused, OrganizeRefused, Organizer, Serves, Start, link_all,
};
use fs_core_value::{CheckedName as _, ModuleName};
use linked_fakes::{Quiet, Rule, data_root, name};

fn rule(root: &Path) -> FolderRule<'_> {
    FolderRule {
        node: fs_os_unix_peer::this_node(),
        data_root: root,
    }
}

fn mode(path: &Path, bits: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).expect("chmod");
}

fn folder(root: &Path, mode_bits: u32) -> PathBuf {
    let path = root.join("tasks");
    std::fs::create_dir(&path).expect("folder");
    mode(&path, mode_bits);
    path
}

/// F-1: a private folder below the data root passes.
#[test]
fn f1_a_private_folder_below_the_root_passes() {
    let root = data_root();
    let path = folder(root.path(), 0o700);
    assert_eq!(rule(root.path()).check(&path), Ok(()));
}

/// F-2: a relative path and a `..` part are refused as not absolute.
#[test]
fn f2_a_path_that_is_not_plain_is_refused() {
    let root = data_root();
    let r = rule(root.path());
    assert_eq!(r.check(Path::new("tasks")), Err(FolderRefused::NotAbsolute));
    assert_eq!(
        r.check(&root.path().join("..").join("tasks")),
        Err(FolderRefused::NotAbsolute)
    );
}

/// F-3: a folder outside the data root, and the data root itself, are refused.
#[test]
fn f3_a_folder_outside_the_root_is_refused() {
    let root = data_root();
    let other = data_root();
    let outside = folder(other.path(), 0o700);
    let r = rule(root.path());
    assert_eq!(r.check(&outside), Err(FolderRefused::OutsideRoot));
    assert_eq!(r.check(root.path()), Err(FolderRefused::OutsideRoot));
}

/// F-4: a missing folder is refused with its own word.
#[test]
fn f4_a_missing_folder_is_refused() {
    let root = data_root();
    assert_eq!(
        rule(root.path()).check(&root.path().join("tasks")),
        Err(FolderRefused::Missing)
    );
}

/// F-5: a file, a link to a folder, and a link on the way are not a folder.
#[test]
fn f5_a_file_and_a_link_are_not_a_folder() {
    let root = data_root();
    let r = rule(root.path());
    std::fs::write(root.path().join("file"), b"x").unwrap();
    assert_eq!(
        r.check(&root.path().join("file")),
        Err(FolderRefused::NotAFolder)
    );
    let real = folder(root.path(), 0o700);
    std::os::unix::fs::symlink(&real, root.path().join("link")).unwrap();
    assert_eq!(
        r.check(&root.path().join("link")),
        Err(FolderRefused::NotAFolder)
    );
    // a link on the way: root/way -> root/tasks, folder root/way/inner
    std::fs::create_dir(real.join("inner")).unwrap();
    mode(&real.join("inner"), 0o700);
    std::os::unix::fs::symlink(&real, root.path().join("way")).unwrap();
    assert_eq!(
        r.check(&root.path().join("way").join("inner")),
        Err(FolderRefused::NotAFolder)
    );
}

/// F-6: a folder others can enter, read or write is refused (only 0700 passes).
#[test]
fn f6_a_folder_wider_than_0700_is_refused() {
    for bits in [0o750, 0o755, 0o770, 0o777, 0o701] {
        let root = data_root();
        let path = folder(root.path(), bits);
        assert_eq!(
            rule(root.path()).check(&path),
            Err(FolderRefused::TooOpen),
            "mode {bits:o}"
        );
    }
}

/// Counts how often its module is made.
struct Counting {
    key: ModuleName,
    made: Arc<AtomicU32>,
}

impl Organizer for Counting {
    fn key(&self) -> &ModuleName {
        &self.key
    }
    fn needs(&self) -> &[ModuleName] {
        &[]
    }
}

impl Serves<()> for Counting {
    fn make(&self, _: &Start) -> Result<Box<dyn Handler<()> + Send>, OrganizeRefused> {
        self.made.fetch_add(1, Ordering::SeqCst);
        Err(OrganizeRefused("counted"))
    }
}

/// F-7: a refused folder stops the set BEFORE `make`: the organizer is never asked, and the refusal names the module and the word.
#[test]
fn f7_a_refused_folder_makes_nothing() {
    let root = data_root();
    let made = Arc::new(AtomicU32::new(0));
    let organizer: Box<dyn Serves<()>> = Box::new(Counting {
        key: name("tasks"),
        made: Arc::clone(&made),
    });
    let wide = folder(root.path(), 0o755);
    let refused = link_all(
        vec![organizer],
        &|_| wide.clone(),
        &rule(root.path()),
        &|| Rule,
        &|| Box::new(Quiet),
    )
    .err()
    .expect("refused");
    assert!(
        matches!(&refused, LinkAllRefused::Folder { why: FolderRefused::TooOpen, name } if name.as_str() == "tasks"),
        "{refused:?}"
    );
    assert_eq!(made.load(Ordering::SeqCst), 0);
}

/// F-8: the node's refusals map to their own words: another owner is `other-owner`, an open mode is `too-open`, a part the family does
/// not have (or any word not known) is `unlookable`, never a pass. The node's parts are sealed, so the mapping is read directly.
#[test]
fn f8_the_refusals_of_the_node_have_their_own_words() {
    use fs_core_os::{AwayReason, Refusal, RefusedReason};
    let word = |refusal| FolderRefused::of_refusal(refusal).word();
    assert_eq!(
        word(Refusal::Refused(RefusedReason::NotOwner)),
        "other-owner"
    );
    assert_eq!(
        word(Refusal::Refused(RefusedReason::NotPrivate)),
        "too-open"
    );
    assert_eq!(
        word(Refusal::Refused(RefusedReason::WritableByOthers)),
        "too-open"
    );
    assert_eq!(word(Refusal::Refused(RefusedReason::Gone)), "missing");
    assert_eq!(word(Refusal::Away(AwayReason::NotAnswered)), "unlookable");
}

/// F-9: the data root must be a trusted path of the node: a link as the data root is refused before anything below it counts, and the
/// refusals of the trusted-path rule have their own word (an answer that is no clear refusal is `unlookable`).
#[test]
fn f9_the_data_root_must_be_a_trusted_path() {
    use fs_core_os::{AwayReason, Refusal, RefusedReason};
    let root = data_root();
    let real = root.path().join("real");
    std::fs::create_dir(&real).expect("real root");
    mode(&real, 0o700);
    let link = root.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("link");
    let inside = real.join("tasks");
    std::fs::create_dir(&inside).expect("folder");
    mode(&inside, 0o700);
    assert_eq!(rule(&real).check(&inside), Ok(()));
    assert_eq!(
        rule(&link).check(&link.join("tasks")),
        Err(FolderRefused::DataRootUntrusted)
    );
    let word = |refusal| FolderRefused::of_trusted_path(refusal).word();
    assert_eq!(
        word(Refusal::Refused(RefusedReason::WritableByOthers)),
        "data-root-untrusted"
    );
    assert_eq!(word(Refusal::Away(AwayReason::NotAnswered)), "unlookable");
}
