// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The names sync services and operating systems give the files they add to a
//! folder: conflict copies, cloud placeholders, litter.
//!
//! Shared by the Scrivener importer, which sorts a foreign project's files with
//! it, and by the application itself, which looks beside an open project for a
//! version a sync service kept. Names only: whether the original a copy's name
//! points at exists, and whether the copy holds the same project, are the
//! caller's questions.

/// How a sync service or tool named its copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncScheme {
    /// Dropbox, Nextcloud, Seafile: `name (… conflicted copy 2016-03-22).ext`,
    /// in any language: the parenthesis holds a date.
    Dropbox,
    /// `name-conflicted-2018-02-14T09-31-27-0500.ext`.
    IsoConflicted,
    /// `name[Conflict].ext`, `name[Conflict 1].ext`.
    BracketConflict,
    /// Syncthing: `name.sync-conflict-<date>-<time>-<device>.ext`.
    Syncthing,
    /// Resilio: `name.Conflict.ext`.
    Resilio,
    /// ownCloud and older Nextcloud: `name_conflict-20151118-164607.ext`.
    OwnCloud,
    /// rclone bisync: `name.conflict1.ext`, `name.ext.conflict1`.
    Rclone,
    /// pCloud: `name [conflicted].ext`, `name [conflicted 2].ext`.
    PCloud,
    /// Synology Drive: `name_HOST_Dec-07-140200-2026_Conflict.ext`.
    Synology,
    /// A git merge leftover: `name.ext~HEAD`.
    GitMerge,
    /// `name (1).ext`.
    Numbered,
    /// `name_2.ext`.
    Underscore,
    /// `name 2.ext` (iCloud).
    SpaceNumber,
}

impl SyncScheme {
    /// Whether no writer would give a file such a name: the mark is a sync
    /// service's own. `Novel (1).skrib`, `Novel_2.skrib` and `Novel 2.skrib` are
    /// names a writer gives a second draft, and say nothing without more proof.
    pub fn is_unmistakable(self) -> bool {
        !matches!(
            self,
            SyncScheme::Numbered | SyncScheme::Underscore | SyncScheme::SpaceNumber
        )
    }
}

/// Files an operating system leaves in any folder.
pub fn is_os_litter(base: &str) -> bool {
    matches!(base, ".DS_Store" | "Icon\r")
        || base.eq_ignore_ascii_case("thumbs.db")
        || base.eq_ignore_ascii_case("desktop.ini")
}

/// Litter of any kind: the operating system's, AppleDouble halves, office lock
/// files, version control files.
pub fn is_litter(base: &str) -> bool {
    is_os_litter(base)
        || base.starts_with("._")
        || (base.starts_with(".~lock.") && base.ends_with('#'))
        || base.starts_with(".git")
        || base == ".svn"
        || base.starts_with(".hg")
}

/// A name-based cloud placeholder, and the name of the file it stands for:
/// `.name.icloud` (iCloud before macOS 14), `name.nextcloud`, `name.owncloud`.
pub fn placeholder_target(base: &str) -> Option<String> {
    if let Some(inner) = base
        .strip_prefix('.')
        .and_then(|rest| rest.strip_suffix(".icloud"))
        && !inner.is_empty()
    {
        return Some(inner.to_string());
    }
    for suffix in [".nextcloud", ".owncloud"] {
        if let Some(inner) = base.strip_suffix(suffix)
            && !inner.is_empty()
        {
            return Some(inner.to_string());
        }
    }
    None
}

/// A decorated file name and the name it decorates, when `base` has the shape
/// of a sync copy. Whether the original exists is the caller's question.
pub fn conflict_original(base: &str) -> Option<(SyncScheme, String)> {
    let (stem, ext) = split_ext(base);
    // Dropbox: "stem (… conflicted copy 2016-03-22).ext", localised: the
    // parenthesis holds a date whatever the language.
    if let Some(open) = stem.rfind(" (")
        && stem.ends_with(')')
    {
        let inner = &stem[open + 2..stem.len() - 1];
        if contains_iso_date(inner) {
            return Some((SyncScheme::Dropbox, format!("{}{ext}", &stem[..open])));
        }
    }
    // "stem-conflicted-2018-02-14T09-31-27-0500.ext"
    if let Some(at) = stem.find("-conflicted-") {
        let rest = &stem[at + "-conflicted-".len()..];
        if starts_with_iso_date(rest) && rest.as_bytes().get(10) == Some(&b'T') && at > 0 {
            return Some((SyncScheme::IsoConflicted, format!("{}{ext}", &stem[..at])));
        }
    }
    // "stem[Conflict].ext", "stem[Conflict 1].ext"
    if let Some(open) = stem.rfind("[Conflict")
        && stem.ends_with(']')
        && open > 0
    {
        let inner = &stem[open + "[Conflict".len()..stem.len() - 1];
        if inner.is_empty() || (inner.starts_with(' ') && is_digits(&inner[1..])) {
            return Some((
                SyncScheme::BracketConflict,
                format!("{}{ext}", &stem[..open]),
            ));
        }
    }
    // Syncthing: "stem.sync-conflict-20240101-101010-ABCDEF7.ext"
    if let Some(at) = stem.find(".sync-conflict-")
        && at > 0
    {
        let rest = &stem[at + ".sync-conflict-".len()..];
        let parts: Vec<&str> = rest.splitn(3, '-').collect();
        if parts.len() == 3
            && parts[0].len() == 8
            && is_digits(parts[0])
            && parts[1].len() == 6
            && is_digits(parts[1])
            && !parts[2].is_empty()
            && parts[2]
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Some((SyncScheme::Syncthing, format!("{}{ext}", &stem[..at])));
        }
    }
    // Resilio: "stem.Conflict.ext"
    if let Some(inner) = stem.strip_suffix(".Conflict")
        && !inner.is_empty()
    {
        return Some((SyncScheme::Resilio, format!("{inner}{ext}")));
    }
    // ownCloud: "stem_conflict-20151118-164607.ext"
    if let Some(at) = stem.rfind("_conflict-")
        && at > 0
        && is_stamp(&stem[at + "_conflict-".len()..], &[8, 6])
    {
        return Some((SyncScheme::OwnCloud, format!("{}{ext}", &stem[..at])));
    }
    // rclone bisync: "stem.conflict1.ext" and "stem.ext.conflict1"
    if let Some(n) = ext.strip_prefix(".conflict")
        && is_digits(n)
        && !stem.is_empty()
        && !stem.starts_with('.')
    {
        return Some((SyncScheme::Rclone, stem.to_string()));
    }
    if let Some((inner, mark)) = stem.rsplit_once('.')
        && let Some(n) = mark.strip_prefix("conflict")
        && is_digits(n)
        && !inner.is_empty()
    {
        return Some((SyncScheme::Rclone, format!("{inner}{ext}")));
    }
    // pCloud: "stem [conflicted].ext", "stem [conflicted 2].ext"
    if let Some(open) = stem.rfind(" [conflicted")
        && stem.ends_with(']')
        && open > 0
    {
        let inner = &stem[open + " [conflicted".len()..stem.len() - 1];
        if inner.is_empty() || (inner.starts_with(' ') && is_digits(&inner[1..])) {
            return Some((SyncScheme::PCloud, format!("{}{ext}", &stem[..open])));
        }
    }
    // Synology Drive: "stem_HOST_Dec-07-140200-2026_Conflict.ext"
    if let Some(body) = stem.strip_suffix("_Conflict")
        && let Some((rest, stamp)) = body.rsplit_once('_')
        && let Some((original, host)) = rest.rsplit_once('_')
        && !original.is_empty()
        && !host.is_empty()
        && is_synology_stamp(stamp)
    {
        return Some((SyncScheme::Synology, format!("{original}{ext}")));
    }
    // git: "name.ext~HEAD", "name.ext~0a9cefd9…"
    if let Some(tilde) = base.rfind('~') {
        let tail = &base[tilde + 1..];
        let hex =
            tail.len() >= 7 && tail.len() <= 40 && tail.chars().all(|c| c.is_ascii_hexdigit());
        if (tail == "HEAD" || hex) && tilde > 0 {
            return Some((SyncScheme::GitMerge, base[..tilde].to_string()));
        }
    }
    // "stem (1).ext"
    if let Some(open) = stem.rfind(" (")
        && stem.ends_with(')')
        && open > 0
        && is_digits(&stem[open + 2..stem.len() - 1])
    {
        return Some((SyncScheme::Numbered, format!("{}{ext}", &stem[..open])));
    }
    // "stem_2.ext" and "stem 2.ext": only with an extension, as the prototype
    // measured them; a bare "Chapter_2" is a name, not a copy.
    if !ext.is_empty() {
        if let Some(under) = stem.rfind('_')
            && under > 0
            && is_digits(&stem[under + 1..])
        {
            return Some((SyncScheme::Underscore, format!("{}{ext}", &stem[..under])));
        }
        if let Some(space) = stem.rfind(' ')
            && space > 0
            && is_digits(&stem[space + 1..])
        {
            return Some((SyncScheme::SpaceNumber, format!("{}{ext}", &stem[..space])));
        }
    }
    None
}

/// `Mon-DD-HHMMSS-YYYY`, as Synology Drive stamps a conflict.
fn is_synology_stamp(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 4
        && parts[0].len() == 3
        && parts[0].bytes().all(|b| b.is_ascii_alphabetic())
        && parts[1].len() == 2
        && is_digits(parts[1])
        && parts[2].len() == 6
        && is_digits(parts[2])
        && parts[3].len() == 4
        && is_digits(parts[3])
}

/// Whether `s` is groups of digits of the lengths given, joined by `-`, and nothing else.
pub fn is_stamp(s: &str, lengths: &[usize]) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == lengths.len()
        && parts
            .iter()
            .zip(lengths)
            .all(|(part, len)| part.len() == *len && is_digits(part))
}

/// `name` split before its last `.`, the dot kept with the extension. A leading
/// dot is part of the stem.
pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(dot) => (&name[..dot], &name[dot..]),
    }
}

pub fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `YYYY-MM-DD` at the start of `s`.
pub fn starts_with_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}

/// `YYYY-MM-DD` anywhere in `s`.
pub fn contains_iso_date(s: &str) -> bool {
    s.char_indices()
        .any(|(i, _)| s.is_char_boundary(i) && starts_with_iso_date(&s[i..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_service_s_copy_names_its_original() {
        for (copy, scheme) in [
            (
                "Novel (conflicted copy 2026-12-07 140200).skrib",
                SyncScheme::Dropbox,
            ),
            (
                "Novel (Ana's conflicted copy 2016-03-22).skrib",
                SyncScheme::Dropbox,
            ),
            (
                "Novel (SFConflict ana@example.org 2015-03-07-11-30-28).skrib",
                SyncScheme::Dropbox,
            ),
            (
                "Novel-conflicted-2018-02-14T09-31-27-0500.skrib",
                SyncScheme::IsoConflicted,
            ),
            ("Novel[Conflict].skrib", SyncScheme::BracketConflict),
            ("Novel[Conflict 2].skrib", SyncScheme::BracketConflict),
            (
                "Novel.sync-conflict-20240101-101010-ABCDEF7.skrib",
                SyncScheme::Syncthing,
            ),
            ("Novel.Conflict.skrib", SyncScheme::Resilio),
            ("Novel_conflict-20151118-164607.skrib", SyncScheme::OwnCloud),
            ("Novel.conflict1.skrib", SyncScheme::Rclone),
            ("Novel.skrib.conflict2", SyncScheme::Rclone),
            ("Novel [conflicted].skrib", SyncScheme::PCloud),
            ("Novel [conflicted 3].skrib", SyncScheme::PCloud),
            (
                "Novel_ATELIER_Dec-07-140200-2026_Conflict.skrib",
                SyncScheme::Synology,
            ),
            ("Novel.skrib~HEAD", SyncScheme::GitMerge),
            ("Novel (1).skrib", SyncScheme::Numbered),
            ("Novel_2.skrib", SyncScheme::Underscore),
            ("Novel 2.skrib", SyncScheme::SpaceNumber),
        ] {
            assert_eq!(
                conflict_original(copy),
                Some((scheme, "Novel.skrib".to_string())),
                "{copy}"
            );
        }
    }

    #[test]
    fn a_writer_s_own_names_are_not_copies_or_not_unmistakably() {
        for name in [
            "Novel.skrib",
            "Novel (draft).skrib",
            "Novel conflict.skrib",
            "Novel_conflict-notes.skrib",
            "Novel.conflict.skrib",
            "Novel [conflicted two].skrib",
            "My_Great_Novel_Conflict.skrib",
            ".conflict1",
        ] {
            assert_eq!(conflict_original(name), None, "{name}");
        }
        // Shapes a writer gives a second draft are recognised but prove nothing.
        for name in ["Novel (2).skrib", "Novel_2.skrib", "Novel 2.skrib"] {
            let (scheme, _) = conflict_original(name).unwrap();
            assert!(!scheme.is_unmistakable(), "{name}");
        }
        let (scheme, _) =
            conflict_original("Novel (conflicted copy 2026-12-07 140200).skrib").unwrap();
        assert!(scheme.is_unmistakable());
    }

    #[test]
    fn placeholders_and_litter() {
        assert_eq!(
            placeholder_target(".Novel.skrib.icloud").as_deref(),
            Some("Novel.skrib")
        );
        assert_eq!(
            placeholder_target("Novel.skrib.nextcloud").as_deref(),
            Some("Novel.skrib")
        );
        assert_eq!(placeholder_target("Novel.skrib"), None);
        assert!(is_litter(".DS_Store"));
        assert!(is_litter("._Novel.skrib"));
        assert!(is_litter(".~lock.Novel.odt#"));
        assert!(!is_litter("Novel.skrib"));
    }
}
