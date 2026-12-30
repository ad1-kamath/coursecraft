#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use coursecraft_course::Course;

use super::*;

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/format-folder-tests")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn hello() -> Course {
    Course::from_json(HELLO).expect("hello")
}

fn media() -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "images/badge.png".to_owned(),
            vec![0x89, b'P', b'N', b'G', 1],
        ),
        ("audio/chime.wav".to_owned(), b"RIFF-chime".to_vec()),
        ("fonts/lato.ttf".to_owned(), b"font".to_vec()),
    ]
}

fn sorted(mut items: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    items.sort();
    items
}

fn save(
    dir: &Path,
    course: &Course,
    media: &[(String, Vec<u8>)],
    record: &mut FolderRecord,
) -> SaveReport {
    save_project_folder(dir, course, media, record).expect("save folder")
}

#[test]
fn zip_to_folder_to_zip_round_trips() {
    let dir = scratch("round-trip").join("p.ccraft-folder");
    let zip = save_project(&hello(), &media()).expect("zip");
    let opened = open_project(&zip).expect("open zip");
    let mut record = FolderRecord::new();
    let report = save(&dir, &opened.course, &opened.media, &mut record);
    assert_eq!(report.written.len(), 4, "{report:?}");

    let folder = open_project_folder(&dir).expect("open folder");
    assert_eq!(folder.project.course, hello());
    assert_eq!(sorted(folder.project.media.clone()), sorted(media()));
    assert_eq!(folder.record, record);

    let again = save_project(&folder.project.course, &folder.project.media).expect("zip again");
    let reopened = open_project(&again).expect("reopen");
    assert_eq!(reopened.course, hello());
    assert_eq!(sorted(reopened.media), sorted(media()));
}

#[test]
fn layout_is_course_json_plus_media_and_nothing_else() {
    let dir = scratch("layout").join("p.ccraft-folder");
    save(&dir, &hello(), &media(), &mut FolderRecord::new());
    let mut names: Vec<String> = Vec::new();
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("read") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push(
                    path.strip_prefix(base)
                        .expect("prefix")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    walk(&dir, &dir, &mut names);
    names.sort();
    assert_eq!(
        names,
        vec![
            "course.json",
            "media/audio/chime.wav",
            "media/fonts/lato.ttf",
            "media/images/badge.png"
        ]
    );
    let text = std::fs::read_to_string(dir.join("course.json")).expect("read");
    assert!(text.ends_with("}\n") && !text.ends_with("\n\n"));
    assert!(!text.contains('\r'));
    assert!(
        text.contains("\n  \"schema_version\": 1"),
        "two-space indent"
    );
    assert!(is_project_folder(&dir));
}

#[test]
fn course_json_is_stable_between_saves() {
    let dir = scratch("stable").join("p.ccraft-folder");
    let mut course = hello();
    course.strings.insert("b".into(), "2".into());
    course.strings.insert("a".into(), "1".into());
    save(&dir, &course, &[], &mut FolderRecord::new());
    let first = std::fs::read(dir.join("course.json")).expect("read");
    let opened = open_project_folder(&dir).expect("open");
    let other = scratch("stable2").join("p.ccraft-folder");
    save(
        &other,
        &opened.project.course,
        &[],
        &mut FolderRecord::new(),
    );
    assert_eq!(
        first,
        std::fs::read(other.join("course.json")).expect("read")
    );
    let text = String::from_utf8(first).expect("utf8");
    assert!(text.find("\"a\": \"1\"") < text.find("\"b\": \"2\""));
}

#[test]
fn saving_twice_without_changes_writes_no_file() {
    let dir = scratch("twice").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);
    let stamp = |rel: &str| {
        std::fs::metadata(dir.join(rel))
            .expect("meta")
            .modified()
            .expect("mtime")
    };
    let before = (stamp("course.json"), stamp("media/audio/chime.wav"));
    std::thread::sleep(std::time::Duration::from_millis(30));
    let report = save(&dir, &hello(), &media(), &mut record);
    assert_eq!(report, SaveReport::default());
    assert_eq!(
        before,
        (stamp("course.json"), stamp("media/audio/chime.wav"))
    );

    // After a reopen the record comes from disk and gives the same answer.
    let mut reopened = open_project_folder(&dir).expect("open").record;
    assert_eq!(
        save(&dir, &hello(), &media(), &mut reopened),
        SaveReport::default()
    );
}

#[test]
fn only_changed_files_are_rewritten() {
    let dir = scratch("changed").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);
    let mut course = hello();
    course.title = "Another title".into();
    let mut items = media();
    items[1].1 = b"RIFF-new-chime".to_vec();
    let report = save(&dir, &course, &items, &mut record);
    assert_eq!(
        report.written,
        vec!["media/audio/chime.wav".to_owned(), "course.json".to_owned()]
    );
    assert!(report.deleted.is_empty());
}

#[test]
fn media_no_longer_used_is_removed_and_user_files_are_not() {
    let dir = scratch("unused").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);
    std::fs::create_dir_all(dir.join(".git")).expect("git");
    std::fs::write(dir.join(".git/HEAD"), "ref").expect("write");
    std::fs::write(dir.join(".gitattributes"), "media/** binary\n").expect("write");
    std::fs::write(dir.join("NOTES.md"), "mine").expect("write");
    std::fs::write(dir.join("media/mine.txt"), "added after the open").expect("write");

    let kept = vec![media().remove(0)];
    let report = save(&dir, &hello(), &kept, &mut record);
    assert_eq!(
        sorted(
            report
                .deleted
                .iter()
                .map(|d| (d.clone(), Vec::new()))
                .collect()
        ),
        vec![
            ("media/audio/chime.wav".to_owned(), Vec::new()),
            ("media/fonts/lato.ttf".to_owned(), Vec::new())
        ]
    );
    assert!(!dir.join("media/audio").exists(), "emptied folders go");
    assert!(dir.join("media/images/badge.png").is_file());
    assert!(dir.join(".git/HEAD").is_file());
    assert!(dir.join(".gitattributes").is_file());
    assert!(dir.join("NOTES.md").is_file());
    assert!(
        dir.join("media/mine.txt").is_file(),
        "a file the record never saw stays"
    );
    assert!(!record.files().contains_key("media/fonts/lato.ttf"));
}

#[test]
fn a_crash_before_course_json_keeps_the_old_course_and_all_its_media() {
    let dir = scratch("crash").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);
    let old = std::fs::read(dir.join("course.json")).expect("read");

    let mut course = hello();
    course.title = "New".into();
    let mut items = media();
    items.remove(0);
    items.push(("images/new.png".to_owned(), vec![9]));
    let fail = || Err(std::io::Error::other("power cut"));
    let hooks = SaveHooks {
        before_course_json: &fail,
        ..SaveHooks::default()
    };
    save_project_folder_with(&dir, &course, &items, &mut record, &hooks).expect_err("crash");
    assert_eq!(old, std::fs::read(dir.join("course.json")).expect("read"));
    for (path, bytes) in media() {
        assert_eq!(
            bytes,
            std::fs::read(dir.join("media").join(path)).expect("old media kept")
        );
    }
    let reopened = open_project_folder(&dir).expect("still opens");
    assert_eq!(reopened.project.course, hello());

    // A crash after course.json but before the deletes leaves extra files, never missing ones.
    let hooks = SaveHooks {
        before_delete: &fail,
        ..SaveHooks::default()
    };
    save_project_folder_with(&dir, &course, &items, &mut record, &hooks).expect_err("crash");
    let reopened = open_project_folder(&dir).expect("opens");
    assert_eq!(reopened.project.course.title, "New");
    assert!(dir.join("media/images/new.png").is_file());
}

#[test]
fn leftover_temp_files_are_ignored_on_open() {
    let dir = scratch("temp").join("p.ccraft-folder");
    save(&dir, &hello(), &media(), &mut FolderRecord::new());
    std::fs::write(dir.join("media/images/badge.png.ccraft-tmp"), "half").expect("write");
    let opened = open_project_folder(&dir).expect("open");
    assert_eq!(opened.project.media.len(), 3);
}

#[test]
fn unsafe_media_paths_are_refused_on_save() {
    let dir = scratch("unsafe-save").join("p.ccraft-folder");
    for bad in [
        "../x.png",
        "/abs.png",
        "a/../b.png",
        "c:/x.png",
        "a\\b.png",
        "x.ccraft-tmp",
    ] {
        let err = save_project_folder(
            &dir,
            &hello(),
            &[(bad.to_owned(), vec![1])],
            &mut FolderRecord::new(),
        )
        .expect_err(bad);
        assert_eq!(err, FormatError::UnsafePath(bad.to_owned()), "{bad}");
    }
    let dup = vec![("a.png".to_owned(), vec![1]), ("a.png".to_owned(), vec![2])];
    assert_eq!(
        save_project_folder(&dir, &hello(), &dup, &mut FolderRecord::new()),
        Err(FormatError::DuplicateEntry("a.png".to_owned()))
    );
}

#[cfg(unix)]
#[test]
fn symlinks_that_leave_the_folder_are_refused() {
    use std::os::unix::fs::symlink;
    let base = scratch("symlink");
    let dir = base.join("p.ccraft-folder");
    save(&dir, &hello(), &media(), &mut FolderRecord::new());
    let outside = base.join("secret.txt");
    std::fs::write(&outside, "secret").expect("write");

    symlink(&outside, dir.join("media/leak.txt")).expect("link");
    assert_eq!(
        open_project_folder(&dir).expect_err("file link out"),
        FormatError::UnsafePath("media/leak.txt".to_owned())
    );
    std::fs::remove_file(dir.join("media/leak.txt")).expect("rm");

    // A link to a file inside the folder is fine.
    symlink(
        dir.join("media/audio/chime.wav"),
        dir.join("media/again.wav"),
    )
    .expect("link");
    assert_eq!(
        open_project_folder(&dir)
            .expect("inside")
            .project
            .media
            .len(),
        4
    );
    std::fs::remove_file(dir.join("media/again.wav")).expect("rm");

    // A folder link is refused, and so is writing through one.
    let elsewhere = base.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("mkdir");
    symlink(&elsewhere, dir.join("media/linked")).expect("link");
    assert!(matches!(
        open_project_folder(&dir),
        Err(FormatError::UnsafePath(_))
    ));
    let mut record = FolderRecord::new();
    let err = save_project_folder(
        &dir,
        &hello(),
        &[("linked/x.png".to_owned(), vec![1])],
        &mut record,
    )
    .expect_err("write through link");
    assert_eq!(err, FormatError::UnsafePath("media/linked".to_owned()));
    assert!(!elsewhere.join("x.png").exists());
}

#[test]
fn a_too_big_folder_is_refused_like_the_zip() {
    let dir = scratch("limits").join("p.ccraft-folder");
    let items = vec![
        ("m1.png".to_owned(), vec![0u8; 60]),
        ("m2.png".to_owned(), vec![0u8; 60]),
        ("large.png".to_owned(), vec![0u8; 5000]),
    ];
    save(&dir, &hello(), &items, &mut FolderRecord::new());
    let zip = save_project(&hello(), &items).expect("zip");

    let cases = [
        Limits {
            max_entries: 3,
            ..Limits::default()
        },
        Limits {
            max_entry_bytes: 2000,
            ..Limits::default()
        },
        Limits {
            max_entry_bytes: 100_000,
            max_total_bytes: 3000,
            ..Limits::default()
        },
    ];
    for limits in cases {
        let from_zip = open_project_with_limits(&zip, limits).expect_err("zip refuses");
        let from_folder =
            open_project_folder_with_limits(&dir, limits).expect_err("folder refuses");
        match (&from_zip, &from_folder) {
            (FormatError::EntryTooLarge(_), FormatError::EntryTooLarge(_)) => {}
            _ => assert_eq!(from_zip, from_folder),
        }
        assert_eq!(
            from_zip.to_string().split(':').next(),
            from_folder.to_string().split(':').next()
        );
    }
}

#[test]
fn missing_and_damaged_course_json() {
    let dir = scratch("damaged").join("p.ccraft-folder");
    std::fs::create_dir_all(&dir).expect("mkdir");
    assert_eq!(
        open_project_folder(&dir).expect_err("none"),
        FormatError::MissingCourseJson
    );
    std::fs::write(dir.join("course.json"), "{ not json").expect("write");
    assert!(matches!(
        open_project_folder(&dir),
        Err(FormatError::CourseJson(_))
    ));
    std::fs::write(
        dir.join("course.json"),
        r#"{"schema_version": 9, "id": "x", "title": "T", "scenes": []}"#,
    )
    .expect("write");
    let message = open_project_folder(&dir).expect_err("newer").to_string();
    assert!(message.contains("newer CourseCraft"), "{message}");
}

#[test]
fn changed_files_notices_outside_edits_cheaply() {
    let dir = scratch("outside").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);
    assert!(changed_files(&dir, &mut record).is_empty());

    // Same bytes written again with a new time: not a change.
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(dir.join("media/fonts/lato.ttf"), b"font").expect("write");
    assert!(changed_files(&dir, &mut record).is_empty());

    // A teammate replaces a picture (different size) and deletes another file.
    std::fs::write(
        dir.join("media/images/badge.png"),
        b"a different, longer picture",
    )
    .expect("write");
    std::fs::remove_file(dir.join("media/audio/chime.wav")).expect("rm");
    // A brand-new file is not listed.
    std::fs::write(dir.join("media/new.png"), b"n").expect("write");
    assert_eq!(
        changed_files(&dir, &mut record),
        vec![
            "media/audio/chime.wav".to_owned(),
            "media/images/badge.png".to_owned()
        ]
    );
    // Saving heals a deleted file because the record check also stats it.
    let report = save(&dir, &hello(), &media(), &mut record);
    assert!(
        report.written.contains(&"media/audio/chime.wav".to_owned()),
        "{report:?}"
    );
    assert!(
        report
            .written
            .contains(&"media/images/badge.png".to_owned()),
        "{report:?}"
    );
}

#[test]
fn overwrite_replaces_a_same_size_file_changed_on_disk() {
    let dir = scratch("same-size").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &media(), &mut record);

    // A git checkout swaps the picture for different bytes of the same size.
    std::thread::sleep(std::time::Duration::from_millis(30));
    let path = dir.join("media/images/badge.png");
    std::fs::write(&path, [0x89, b'P', b'N', b'G', 2]).expect("write");
    assert_eq!(
        changed_files(&dir, &mut record),
        vec!["media/images/badge.png".to_owned()]
    );

    // The author chooses Overwrite: their picture goes back.
    let report = save(&dir, &hello(), &media(), &mut record);
    assert!(
        report
            .written
            .contains(&"media/images/badge.png".to_owned()),
        "{report:?}"
    );
    assert_eq!(
        std::fs::read(&path).expect("read"),
        vec![0x89, b'P', b'N', b'G', 1]
    );
}

#[test]
fn fnv1a_matches_the_known_vectors() {
    assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_save_that_could_not_be_opened_again_is_refused_before_writing() {
    let dir = scratch("save-limits").join("p.ccraft-folder");
    let items = vec![("big.png".to_owned(), vec![0u8; 50_000])];
    let hooks = SaveHooks {
        limits: Limits {
            max_entry_bytes: 40_000,
            ..Limits::default()
        },
        ..SaveHooks::default()
    };
    let err = save_project_folder_with(&dir, &hello(), &items, &mut FolderRecord::new(), &hooks)
        .expect_err("too big");
    assert_eq!(err, FormatError::EntryTooLarge("media/big.png".to_owned()));
    assert!(!dir.exists(), "nothing was written");

    let hooks = SaveHooks {
        limits: Limits {
            max_entries: 1,
            ..Limits::default()
        },
        ..SaveHooks::default()
    };
    let err = save_project_folder_with(&dir, &hello(), &items, &mut FolderRecord::new(), &hooks)
        .expect_err("too many");
    assert_eq!(err, FormatError::TooManyEntries);
}

#[test]
fn save_keeps_media_file_when_only_ascii_case_changes() {
    let dir = scratch("case-only-rename").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    save(
        &dir,
        &hello(),
        &[("Logo.png".to_owned(), vec![1, 2, 3])],
        &mut record,
    );
    assert!(dir.join("media/Logo.png").exists());

    save(
        &dir,
        &hello(),
        &[("logo.png".to_owned(), vec![4, 5, 6])],
        &mut record,
    );
    assert!(
        dir.join("media/logo.png").exists(),
        "logo.png should not be deleted by delete_unused"
    );
    assert_eq!(
        std::fs::read(dir.join("media/logo.png")).expect("read"),
        vec![4, 5, 6]
    );
}

#[test]
fn save_rejects_case_only_duplicate_media_names() {
    let dir = scratch("case-only-dup").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    let items = vec![
        ("Logo.png".to_owned(), vec![1, 2, 3]),
        ("logo.png".to_owned(), vec![4, 5, 6]),
    ];
    let err = save_project_folder_with(&dir, &hello(), &items, &mut record, &SaveHooks::default())
        .expect_err("case-only duplicate should be rejected");
    assert_eq!(err, FormatError::DuplicateEntry("logo.png".to_owned()));
}

#[test]
fn m52_b05_save_keeps_media_file_when_only_non_ascii_case_changes() {
    let base = scratch("non-ascii-case-rename");
    let dir = base.join("p.ccraft-folder");
    std::fs::write(base.join("Üprobe"), b"x").expect("probe");
    let non_ascii_case_insensitive = base.join("üprobe").exists();

    let mut record = FolderRecord::new();
    save(
        &dir,
        &hello(),
        &[("Über.png".to_owned(), vec![1, 2, 3])],
        &mut record,
    );
    assert!(dir.join("media/Über.png").exists());

    let report = save(
        &dir,
        &hello(),
        &[("über.png".to_owned(), vec![4, 5, 6])],
        &mut record,
    );
    if non_ascii_case_insensitive {
        assert!(
            report.deleted.is_empty(),
            "non-ASCII case-only rename must not report deletion on case-insensitive disk: {:?}",
            report.deleted
        );
    } else {
        assert_eq!(report.deleted, vec!["media/Über.png".to_owned()]);
    }
    assert!(
        dir.join("media/über.png").exists(),
        "über.png should not be deleted by delete_unused"
    );
    assert_eq!(
        std::fs::read(dir.join("media/über.png")).expect("read"),
        vec![4, 5, 6]
    );
    assert!(!record.files().contains_key("media/Über.png"));
    assert!(record.files().contains_key("media/über.png"));
    let opened = open_project_folder(&dir).expect("open folder");
    assert_eq!(opened.project.media.len(), 1);
    assert_eq!(opened.project.media[0].0.to_lowercase(), "über.png");
    assert_eq!(opened.project.media[0].1, vec![4, 5, 6]);
}

#[test]
fn m52_b05_save_rejects_non_ascii_case_only_duplicate_media_names() {
    let dir = scratch("non-ascii-case-dup").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    let items = vec![
        ("Über.png".to_owned(), vec![1, 2, 3]),
        ("über.png".to_owned(), vec![4, 5, 6]),
    ];
    let err = save_project_folder_with(&dir, &hello(), &items, &mut record, &SaveHooks::default())
        .expect_err("non-ASCII case-only duplicate should be rejected");
    assert_eq!(err, FormatError::DuplicateEntry("über.png".to_owned()));
}

#[test]
fn m52_b05_save_keeps_media_on_nfc_nfd_alias() {
    let base = scratch("nfc-nfd-alias");
    let dir = base.join("p.ccraft-folder");
    std::fs::write(base.join("\u{00DC}probe"), b"x").expect("probe");
    let aliases_nfc_nfd = base.join("u\u{0308}probe").exists();

    let mut record = FolderRecord::new();
    let bytes = vec![1, 2, 3, 4];
    save(
        &dir,
        &hello(),
        &[("\u{00DC}ber.png".to_owned(), bytes.clone())],
        &mut record,
    );

    let report = save(
        &dir,
        &hello(),
        &[("u\u{0308}ber.png".to_owned(), bytes.clone())],
        &mut record,
    );
    if aliases_nfc_nfd {
        assert!(
            report.deleted.is_empty(),
            "NFC/NFD alias must not be deleted on aliasing disk: {:?}",
            report.deleted
        );
    } else {
        assert_eq!(report.deleted, vec!["media/\u{00DC}ber.png".to_owned()]);
    }
    assert!(
        dir.join("media/u\u{0308}ber.png").exists(),
        "NFD media file must survive on disk"
    );
    assert!(!record.files().contains_key("media/\u{00DC}ber.png"));
    assert!(record.files().contains_key("media/u\u{0308}ber.png"));
    let opened = open_project_folder(&dir).expect("open folder");
    assert_eq!(opened.project.media.len(), 1);
    assert_eq!(opened.project.media[0].1, bytes);
}

#[test]
fn m52_b05_unused_internal_symlink_to_wanted_file_is_still_deleted() {
    let dir = scratch("unused-internal-symlink").join("p.ccraft-folder");
    let mut record = FolderRecord::new();
    let bytes = vec![7, 8, 9];
    save(
        &dir,
        &hello(),
        &[("kept.png".to_owned(), bytes.clone())],
        &mut record,
    );
    let link = dir.join("media/alias.png");
    if !try_symlink(&dir.join("media/kept.png"), &link, false) {
        eprintln!("skipped: this OS refused to create a file symlink");
        return;
    }
    let mut opened = open_project_folder(&dir).expect("open folder with internal symlink");
    assert_eq!(opened.project.media.len(), 2);

    let report = save(
        &dir,
        &hello(),
        &[("kept.png".to_owned(), bytes.clone())],
        &mut opened.record,
    );
    assert_eq!(report.deleted, vec!["media/alias.png".to_owned()]);
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(
        std::fs::read(dir.join("media/kept.png")).expect("read"),
        bytes
    );
}

/// Make a symlink on any OS. False when the OS refuses (Windows without
/// developer mode or admin rights), so the test skips instead of failing.
fn try_symlink(target: &Path, link: &Path, dir: bool) -> bool {
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        if dir {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
        } else {
            std::os::windows::fs::symlink_file(target, link).is_ok()
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link, dir);
        false
    }
}

#[test]
fn media_folder_symlink_that_leaves_the_folder_is_refused() {
    let base = scratch("media-symlink");
    let dir = base.join("p");
    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).expect("outside");
    std::fs::write(outside.join("secret.txt"), b"secret").expect("secret");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &[], &mut record);
    let _ = std::fs::remove_dir_all(dir.join("media"));
    if !try_symlink(&outside, &dir.join("media"), true) {
        eprintln!("skipped: this OS refused to create a directory symlink");
        return;
    }
    let result = open_project_folder(&dir);
    assert!(
        matches!(result, Err(FormatError::UnsafePath(_))),
        "a media/ symlink to an outside folder must be refused: {result:?}"
    );
}

#[test]
fn media_walk_stops_at_the_entry_limit() {
    let dir = scratch("walk-limit").join("p");
    let many: Vec<(String, Vec<u8>)> = (0..12).map(|i| (format!("f{i}.bin"), vec![1])).collect();
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &many, &mut record);
    let limits = Limits {
        max_entries: 5,
        ..Limits::default()
    };
    assert!(matches!(
        open_project_folder_with_limits(&dir, limits),
        Err(FormatError::TooManyEntries)
    ));
}

#[test]
fn planted_temp_symlink_is_not_written_through() {
    let base = scratch("tmp-symlink");
    let dir = base.join("p");
    let victim = base.join("victim.txt");
    std::fs::write(&victim, b"precious").expect("victim");
    let mut record = FolderRecord::new();
    save(&dir, &hello(), &[], &mut record);
    let mut changed = hello();
    changed.title = "Changed title".to_owned();
    let tmp = dir.join(format!("{COURSE_FILE}.ccraft-tmp"));
    if !try_symlink(&victim, &tmp, false) {
        eprintln!("skipped: this OS refused to create a file symlink");
        return;
    }
    save(&dir, &changed, &[], &mut record);
    assert_eq!(
        std::fs::read(&victim).expect("victim"),
        b"precious",
        "the file the temp symlink pointed at must not be overwritten"
    );
    let reopened = open_project_folder(&dir).expect("reopen");
    assert_eq!(reopened.project.course.title, "Changed title");
}

#[test]
fn case_only_media_rename_leaves_one_file() {
    let base = scratch("case-rename");
    let dir = base.join("p");
    std::fs::write(base.join("Probe"), b"x").expect("probe");
    let case_sensitive = !base.join("probe").exists();
    let mut record = FolderRecord::new();
    save(
        &dir,
        &hello(),
        &[("Logo.png".to_owned(), b"one".to_vec())],
        &mut record,
    );
    save(
        &dir,
        &hello(),
        &[("logo.png".to_owned(), b"two".to_vec())],
        &mut record,
    );
    let names: Vec<String> = std::fs::read_dir(dir.join("media"))
        .expect("media")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "one media file must remain: {names:?}");
    if case_sensitive {
        assert_eq!(names, ["logo.png"]);
    }
    let reopened = open_project_folder(&dir).expect("reopen");
    assert_eq!(reopened.project.media.len(), 1);
    let mut record = reopened.record.clone();
    save(&dir, &hello(), &reopened.project.media, &mut record);
}

#[test]
fn folder_checks_json_round_trips_removes_when_empty_and_ignores_hostile() {
    use coursecraft_course::{CHECKS_FILE, MAX_CHECKS_BYTES};

    let dir = scratch("checks_json");
    let mut course = hello();
    course.scenes[0].slides[0].title.clear();
    let slide_id = course.scenes[0].slides[0].id.clone();
    let mut record = FolderRecord::new();

    save(&dir, &course, &[], &mut record);
    assert!(!dir.join(CHECKS_FILE).exists());
    let base_course_json = std::fs::read(dir.join(COURSE_FILE)).expect("course.json");

    let finding = course
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "slide-title" && f.slide.as_deref() == Some(slide_id.as_str()))
        .expect("slide-title finding");
    course
        .accepted_checks
        .push(coursecraft_course::accepted_check_for(&course, &finding));
    save(&dir, &course, &[], &mut record);
    assert!(dir.join(CHECKS_FILE).is_file());
    assert_eq!(
        std::fs::read(dir.join(COURSE_FILE)).expect("course.json after"),
        base_course_json
    );

    let opened = open_project_folder(&dir).expect("reopen");
    assert_eq!(opened.project.course.accepted_checks.len(), 1);
    assert_eq!(
        opened.project.course.accepted_checks[0].check,
        "slide-title"
    );

    // Clearing accepted checks removes checks.json from the folder on save.
    let mut empty = opened.project.course;
    empty.accepted_checks.clear();
    let mut record = opened.record;
    save(&dir, &empty, &[], &mut record);
    assert!(!dir.join(CHECKS_FILE).exists());

    // Broken or oversized checks.json never stops opening the folder.
    std::fs::write(dir.join(CHECKS_FILE), b"{broken").expect("write broken");
    let opened = open_project_folder(&dir).expect("opens with broken checks.json");
    assert!(opened.project.course.accepted_checks.is_empty());

    std::fs::write(dir.join(CHECKS_FILE), vec![b' '; MAX_CHECKS_BYTES + 1]).expect("write huge");
    let opened = open_project_folder(&dir).expect("opens with huge checks.json");
    assert!(opened.project.course.accepted_checks.is_empty());

    #[cfg(unix)]
    {
        let outside = dir.with_file_name("outside_checks.json");
        std::fs::write(
            &outside,
            br#"{"schema_version":1,"accepted":[{"check":"slide-title","fingerprint":"abcd"}]}"#,
        )
        .expect("write outside");
        let _ = std::fs::remove_file(dir.join(CHECKS_FILE));
        if std::os::unix::fs::symlink(&outside, dir.join(CHECKS_FILE)).is_ok() {
            let opened = open_project_folder(&dir).expect("opens with escaping symlink");
            assert!(opened.project.course.accepted_checks.is_empty());
        }
        let _ = std::fs::remove_file(&outside);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
