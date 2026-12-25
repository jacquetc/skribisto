// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The `app.identity` slot: who the running application is.
//!
//! Every other slot in the seam adds something *to* Skribisto. This one says what
//! Skribisto **is**: the `(qualifier, organization, application)` triple that
//! decides where settings live, and the display name the writer reads in window
//! titles, About and the Welcome screen.
//!
//! ## Why this exists
//!
//! An edition that does not register an identity of its own shares the community
//! build's config directory — and the config directory is what
//! [`crate::shell::open_registry::namespace`] hashes to decide which instances
//! belong to the same installation. Two editions with one config directory
//! therefore share **one single-instance election**: launch an extension build
//! while the community build is running and it exits in ~half a second, having
//! handed its project to a window with none of the extension in it. Verified
//! live, not inferred — the extension process is gone in 489 ms with an empty
//! log, and nothing anywhere reports that the writer did not get what they
//! double-clicked.
//!
//! Registering an identity moves the config directory, which moves the namespace,
//! which separates the elections.
//!
//! ## ⚠ The earliest-read slot in the seam
//!
//! Every registry here is a snapshot rather than a subscription, and this one is
//! read **earliest of all** — before `AppContext::new()`, before the first
//! window, at the top of [`crate::run`] where the election happens. Registering
//! after that point is worse than being ignored: the process has already elected,
//! bound a socket and resolved its settings under the *previous* identity, so a
//! late registration produces a half-migrated process rather than a no-op.
//!
//! Register on the main thread, before `run()`, like everything else.
//!
//! ## The family, and what it is deliberately for
//!
//! [`family_paths`] always resolves the **community** triple, whatever identity is
//! registered. Exactly one caller wants it —
//! [`crate::shell::open_registry::dir`] — and it wants it for a reason that took
//! a data-loss trace to find:
//!
//! `BackupRestoreViewModel::check_open_elsewhere` refuses to restore a backup over
//! a project another instance holds open, by reading the lock files in that
//! directory. Key the directory to the *edition* and the two builds stop seeing
//! each other, so: community holds `Novel.skrib` with unsaved edits → the
//! extension restores a backup over it → sees no peer → proceeds → community
//! autosaves its stale in-memory state back over the restored file. Silently.
//!
//! So the lock **directory** is family-shared and the primary **socket** is
//! per-edition: the editions can see one another's claims, and still elect
//! separately. See `open_registry`'s module docs for the naming that implements
//! it.
//!
//! This is also why `identity.rs` is the only module in the crate allowed to name
//! the literal triple — `tests::no_module_resolves_its_own_app_paths` walks the
//! source and fails on any other site. A module that resolves its own `AppPaths`
//! silently reads and writes the *community's* file while everything around it
//! uses the edition's, and half-migrated settings are worse than none.

use std::sync::{LazyLock, RwLock};

use teksilo::canvas::raster::RasterIcon;
use teksilo::canvas::svg::SvgIcon;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::res;
use teksilo::settings::AppPaths;
use teksilo::widgets::IconWidget;
use teksilo::widgets::primitives::icon_widget::IconMode;

pub use crate::shared::project_links::ProjectLinks;

/// The community edition's `directories` triple.
///
/// Also the default: a build that registers nothing behaves exactly as it did
/// before this module existed, byte for byte, which is what keeps the community
/// application unaffected by the seam.
pub const COMMUNITY_QUALIFIER: &str = "eu";
pub const COMMUNITY_ORGANIZATION: &str = "skribisto";
pub const COMMUNITY_APPLICATION: &str = "Skribisto";

/// Where the community edition asks whether a newer release exists.
///
/// A small static JSON file on the project's own site, generated from the
/// published releases by the website repository's `sync_release_data.py`. See
/// [`crate::updates`] for why this is not the GitHub API.
pub const COMMUNITY_UPDATE_FEED: &str = "https://www.skribisto.eu/updates/stable.json";

/// Who the About box names in its copyright line, unless an edition says otherwise.
pub const COMMUNITY_COPYRIGHT_HOLDER: &str = "Cyril Jacquet";

/// The first year of the About box's copyright line, unless an edition says
/// otherwise: the date of the repository's first commit, 2015-04-16.
pub const COMMUNITY_COPYRIGHT_SINCE: i32 = 2015;

/// The terms an edition is distributed under, as its About box states them.
///
/// **An identity registered with [`AppIdentity::new`] carries none**, for the
/// reason [`AppIdentity::update_feed`] is `None`: an edition links this crate as
/// a library, so a licence line compiled in here is compiled into that build
/// too, and a build under other terms told its reader it was released under the
/// GNU General Public License, with a link that opened the GPL's text. An
/// edition that declares nothing shows the copyright line alone.
#[derive(Clone, Copy, Debug)]
pub struct LicenceNotice {
    /// The sentence the About box prints. A function and not a string: the
    /// identity is registered before any locale is loaded, and the sentence is
    /// translated by the bundle of whoever declares it.
    pub statement: fn() -> LocalizedString,
    /// The full text behind **Read the license**, or `None` for an edition that
    /// ships no text, which gets no link.
    pub full_text: Option<LicenceText>,
}

impl PartialEq for LicenceNotice {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.statement, other.statement) && self.full_text == other.full_text
    }
}

impl Eq for LicenceNotice {}

impl LicenceNotice {
    /// The community edition's: the GNU General Public License, version 3, and
    /// its text as shipped with the source.
    pub fn community() -> Self {
        Self {
            statement: || tr!(about_license()),
            full_text: Some(LicenceText {
                name: "GNU General Public License, version 3",
                text: include_str!("../../../COPYING"),
            }),
        }
    }
}

/// A licence's full text, and the title it is shown under. Neither is
/// translated: they are legal text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LicenceText {
    pub name: &'static str,
    pub text: &'static str,
}

/// Who the running application is.
///
/// The triple follows the `directories` / `etcetera` convention and picks the
/// platform-native locations: on Linux the config directory is the *application*
/// name lowercased with spaces turned to hyphens (`"Skribisto Pro"` →
/// `~/.config/skribisto-pro`), on macOS it is `{qualifier}.{organization}.{application}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIdentity {
    pub qualifier: String,
    pub organization: String,
    pub application: String,
    /// What the writer sees. Defaults to `application`; override when the path
    /// name and the product name should differ.
    pub display_name: String,
    /// The basename of the installed desktop entry, which is also what a window
    /// announces itself as. Defaults to the triple; override when the installed
    /// entry is named something the triple does not spell.
    pub desktop_id: String,
    /// Where to ask whether a newer release of *this* edition exists, or `None`
    /// to never ask.
    ///
    /// **`None` is the default for a registered identity, and that is the point.**
    /// The update feed cannot be a bare constant in this crate: the commercial
    /// edition links `teksilo_ui` as a library, so a constant compiled in here
    /// would be compiled into that build too, and a paying reader would be sent
    /// to the community download page. Hanging it off the identity means an
    /// edition that declares who it is also declares where its releases live,
    /// with no second registration to forget, and an edition that says nothing
    /// stays silent instead of advertising somebody else's build.
    ///
    /// [`AppIdentity::community`] sets [`COMMUNITY_UPDATE_FEED`], so the
    /// community application is unaffected.
    pub update_feed: Option<String>,
    /// Where this edition sends a reader who leaves the application: its website,
    /// its chat, its issue tracker. Empty for a registered identity, for the
    /// reason [`AppIdentity::update_feed`] is `None`; see
    /// [`crate::shared::project_links`]. A surface whose link is unset is not
    /// built.
    pub links: ProjectLinks,
    /// Who the About box names after the ©. Defaults to
    /// [`COMMUNITY_COPYRIGHT_HOLDER`]: the code every edition is built on is his.
    pub copyright_holder: String,
    /// The first year of that line. Defaults to [`COMMUNITY_COPYRIGHT_SINCE`].
    pub copyright_since: i32,
    /// The terms this edition is under, or `None` to state none. See
    /// [`LicenceNotice`].
    pub licence: Option<LicenceNotice>,
}

/// An application name as the filesystem and the desktop spell it: lowercased,
/// with spaces turned to hyphens.
///
/// This is the normalisation `directories` already applies to the Linux config
/// directory (`"Skribisto Pro"` → `~/.config/skribisto-pro`), reused for the
/// desktop entry's last element so that the two cannot disagree about what the
/// edition is called.
fn path_name(application: &str) -> String {
    application.to_lowercase().replace(' ', "-")
}

impl AppIdentity {
    /// A new identity whose display name is its application name.
    pub fn new(
        qualifier: impl Into<String>,
        organization: impl Into<String>,
        application: impl Into<String>,
    ) -> Self {
        let application = application.into();
        let qualifier = qualifier.into();
        let organization = organization.into();
        Self {
            desktop_id: format!("{qualifier}.{organization}.{}", path_name(&application)),
            qualifier,
            organization,
            display_name: application.clone(),
            application,
            update_feed: None,
            links: ProjectLinks::default(),
            copyright_holder: COMMUNITY_COPYRIGHT_HOLDER.to_string(),
            copyright_since: COMMUNITY_COPYRIGHT_SINCE,
            licence: None,
        }
    }

    /// Declare where this edition publishes its releases.
    ///
    /// The value must be an `https` URL of a JSON document in the shape
    /// [`crate::updates::feed`] parses. Without it the edition never checks; see
    /// [`AppIdentity::update_feed`].
    #[must_use]
    pub fn with_update_feed(mut self, url: impl Into<String>) -> Self {
        self.update_feed = Some(url.into());
        self
    }

    /// Declare where this edition sends a reader who leaves the application.
    ///
    /// Each unset field removes the surface that would use it; see
    /// [`ProjectLinks`].
    #[must_use]
    pub fn with_links(mut self, links: ProjectLinks) -> Self {
        self.links = links;
        self
    }

    /// Override who the About box's copyright line names.
    #[must_use]
    pub fn with_copyright_holder(mut self, holder: impl Into<String>) -> Self {
        self.copyright_holder = holder.into();
        self
    }

    /// Override the first year of the About box's copyright line.
    #[must_use]
    pub fn with_copyright_since(mut self, year: i32) -> Self {
        self.copyright_since = year;
        self
    }

    /// Declare the terms this edition is distributed under. Without it the About
    /// box states none; see [`LicenceNotice`].
    #[must_use]
    pub fn with_licence(mut self, licence: LicenceNotice) -> Self {
        self.licence = Some(licence);
        self
    }

    /// Override the user-visible name, leaving the paths alone.
    #[must_use]
    pub fn with_display_name(mut self, name: impl Into<String>) -> Self {
        self.display_name = name.into();
        self
    }

    /// Override the desktop entry's basename, leaving everything else alone.
    ///
    /// The default derives it from the triple, which is exactly what the
    /// community edition installs. Reach for this when the installed entry is
    /// named something the triple does not spell (a Flatpak whose application id
    /// was chosen before the triple was, say). The value has to match the
    /// installed `.desktop` file **exactly**, minus the extension: the desktop
    /// matches on equality, not on resemblance, and a near miss is
    /// indistinguishable from setting nothing at all.
    #[must_use]
    pub fn with_desktop_id(mut self, id: impl Into<String>) -> Self {
        self.desktop_id = id.into();
        self
    }

    /// The community edition's identity — the default when nothing is registered.
    pub fn community() -> Self {
        Self::new(
            COMMUNITY_QUALIFIER,
            COMMUNITY_ORGANIZATION,
            COMMUNITY_APPLICATION,
        )
        .with_update_feed(COMMUNITY_UPDATE_FEED)
        .with_links(ProjectLinks::community())
        .with_licence(LicenceNotice::community())
    }

    /// Whether this *is* the community identity (all three path fields), which is
    /// what decides whether a first-run import is offered and whether the primary
    /// socket carries an edition suffix.
    ///
    /// Compares the path triple only: a build that renamed itself in the title bar
    /// but kept the community's directories is still the community installation as
    /// far as settings and the election are concerned, and treating it otherwise
    /// would offer it an import from itself.
    pub fn is_community(&self) -> bool {
        self.qualifier == COMMUNITY_QUALIFIER
            && self.organization == COMMUNITY_ORGANIZATION
            && self.application == COMMUNITY_APPLICATION
    }

    /// This identity's OS directories, or `None` where no home directory is
    /// detectable (the same degraded case `AppPaths::new` reports).
    pub fn app_paths(&self) -> Option<AppPaths> {
        AppPaths::new(&self.qualifier, &self.organization, &self.application)
    }

    /// A short, filesystem-safe discriminator for this identity.
    ///
    /// **Six hex characters, and the length is load-bearing.** This lands in the
    /// primary socket's file name, which on macOS lives under the per-user
    /// runtime directory, `/var/folders/<2>/<30>/T/eu.skribisto.Skribisto/<namespace>/`
    /// (see `open_registry::dir`), and a Unix domain socket's `sun_path` holds only
    /// 104 bytes on Darwin. A readable suffix (`primary-skribisto-pro`) pushes that
    /// path to 109 and
    /// `bind()` fails with `ENAMETOOLONG`, which does not crash: it degrades
    /// silently to `Standalone`, so single instance simply never engages and
    /// nobody finds out. `open_registry::tests::the_macos_socket_path_fits_in_sun_path`
    /// pins the budget for both leaf kinds.
    pub fn slug(&self) -> String {
        let key = format!(
            "{}.{}.{}",
            self.qualifier, self.organization, self.application
        );
        blake3::hash(key.as_bytes()).to_hex()[..6].to_string()
    }
}

static IDENTITY: LazyLock<RwLock<Option<AppIdentity>>> = LazyLock::new(|| RwLock::new(None));

/// Declare who this application is. Call **before** [`crate::run`], on the main
/// thread.
///
/// Registering twice replaces the earlier identity. The returned handle restores
/// the previous one on drop, which matters in tests and is inert in an
/// application, where the identity outlives the process.
///
/// ⚠ **Handles are scope guards: drop them in reverse.** This slot is not
/// namespaced, so a handle's drop writes a value back rather than removing a key
/// of its own. Two live registrations dropped in *registration* order therefore
/// leave the second one's displaced value, the first edition's, installed after
/// both handles are gone. Nothing reports it; it leaks into whatever runs next,
/// which in practice means the next test. The same is true of
/// [`register_brand_mark`].
pub fn register(identity: AppIdentity) -> IdentityHandle {
    let mut slot = IDENTITY.write().unwrap_or_else(|e| e.into_inner());
    let previous = slot.replace(identity);
    IdentityHandle { previous }
}

/// Restores the previous identity when dropped.
#[derive(Debug)]
pub struct IdentityHandle {
    previous: Option<AppIdentity>,
}

impl Drop for IdentityHandle {
    fn drop(&mut self) {
        let mut slot = IDENTITY.write().unwrap_or_else(|e| e.into_inner());
        *slot = self.previous.take();
    }
}

/// The running identity — the community one when nothing has registered.
pub fn current() -> AppIdentity {
    IDENTITY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(AppIdentity::community)
}

/// This edition's config and data directories. **The only way any module in this
/// crate should resolve them.**
pub fn app_paths() -> Option<AppPaths> {
    current().app_paths()
}

/// Tell the application builder who is running: everything it keeps on disk (the
/// settings store, the windows' places, the notifications, the inspector's state) is
/// then in the directories [`app_paths`] names, the ones the start-up read.
///
/// **The only way this crate should identify the builder.** A triple written out
/// there gave the community's `general.toml` to write whoever was running, while the
/// start-up read a registered identity's own.
///
/// # Panics
///
/// Where no home directory is detectable, as the builder itself does: without one
/// there is nowhere to keep the settings.
#[must_use]
pub(crate) fn identify(
    builder: teksilo::app::TeksiloAppBuilder,
) -> teksilo::app::TeksiloAppBuilder {
    let id = current();
    builder.application(&id.qualifier, &id.organization, &id.application)
}

/// Where this edition asks whether a newer release exists, or `None` when it
/// never asks. See [`AppIdentity::update_feed`].
pub fn update_feed() -> Option<String> {
    current().update_feed
}

/// Where this edition sends a reader who leaves the application. See
/// [`AppIdentity::links`].
pub fn links() -> ProjectLinks {
    current().links
}

/// The **community** directories, whatever edition is running.
///
/// One caller, one reason: the cross-instance open registry, so that every
/// edition installed on a machine shares one lock directory and can see what the
/// others hold open. See the module docs for the data-loss trace that requires
/// it, and `open_registry`'s for how the elections stay separate anyway.
pub fn family_paths() -> Option<AppPaths> {
    AppIdentity::community().app_paths()
}

/// Who the About box's copyright line names. See [`AppIdentity::copyright_holder`].
pub fn copyright_holder() -> String {
    current().copyright_holder
}

/// The first year of that line. See [`AppIdentity::copyright_since`].
pub fn copyright_since() -> i32 {
    current().copyright_since
}

/// The terms the running edition is under, or `None` when it states none. See
/// [`LicenceNotice`].
pub fn licence() -> Option<LicenceNotice> {
    current().licence
}

/// What the writer sees. Product names are **data**, never translated — the same
/// rule that keeps entity titles on `lit!`.
pub fn display_name() -> String {
    current().display_name
}

/// The identity a desktop matches this application's windows against: the
/// basename of the installed desktop entry, and the `app_id` every window sends.
///
/// **A window that sends none has no desktop identity at all.** On Wayland there
/// is no `WM_CLASS` to fall back to, so the shell cannot tie the toplevel to its
/// `.desktop` file: it shows a separate, unnamed entry in the dash and in
/// Alt+Tab carrying the generic fallback icon, however many icons were
/// installed, and the portals attribute the application's notifications to
/// nothing. `StartupWMClass` does not rescue it: GNOME reads that key for X11
/// windows only.
///
/// It hides easily, which is most of why it went unnoticed here: on X11 winit
/// falls back to the executable's own name and KWin falls back the same way, so
/// a KDE session looked correct throughout while a GNOME one did not. Verified
/// on this machine rather than assumed. KWin reported `resourceClass=skribisto`
/// with an empty `desktopFileName`, which is the fallback working, not the match.
///
/// Under Flatpak the value is load-bearing in a second way: the sandbox expects
/// the toplevel id to equal the Flatpak application id
/// (`eu.skribisto.skribisto`), which the derived default already spells.
pub fn desktop_id() -> String {
    current().desktop_id
}

/// Whether the running build is the community edition.
pub fn is_community() -> bool {
    current().is_community()
}

// ---------------------------------------------------------------------------
// The brand mark
// ---------------------------------------------------------------------------

/// The artwork the writer reads as *which application this is*: the mark in the
/// Launcher and project title bars, and the big one over the Welcome screen's
/// sidebar.
///
/// Both variants are exactly what [`teksilo::res!`] produces, so a mark is one
/// line at the call site and is checked when the edition is compiled rather than
/// when a writer launches it: a PNG that is not one, or an SVG the icon renderer
/// would draw as nothing, fails the build instead of leaving a hole where the
/// logo goes.
#[derive(Clone, Copy)]
pub enum BrandMark {
    /// A decoded raster image: `res!("….png")`, or a static `res!("….webp")`.
    Raster(&'static RasterIcon),
    /// A parsed vector icon: `res!("….svg")`.
    Vector(&'static SvgIcon),
}

impl BrandMark {
    /// The community edition's mark, and the default when nothing is registered.
    ///
    /// Public because "which mark is the stock one" is a question an edition can
    /// legitimately ask: a first-run window offering to import from the
    /// community installation shows both.
    ///
    /// The expression form of `res!` expands to a function-local `LazyLock`, so
    /// the PNG is decoded **once for the process** here, and every call hands back
    /// the same address. It used to be decoded three times, once per draw site.
    #[must_use]
    pub fn community() -> Self {
        Self::Raster(res!("../../resources/icons/skribisto.png"))
    }

    /// This mark as a widget, `size` dp on a side.
    ///
    /// **[`IconMode::FullColor`] is set here, and that is most of why this method
    /// exists.** An `IconWidget` is `Tintable` by default: it treats the artwork
    /// as an alpha mask and paints the whole of it in one theme colour, which
    /// turns a brand mark into a flat silhouette. At 25 dp in a title bar that
    /// looks deliberate, so it is the kind of mistake that ships. Three call
    /// sites each remembering the same builder call are three chances to lose the
    /// colours; one method is none.
    #[must_use]
    pub fn widget(self, size: f32) -> IconWidget {
        match self {
            // `from_raster` takes the size directly; `from_svg_icon` defaults to
            // the viewBox and needs `icon_size` to be told otherwise.
            Self::Raster(icon) => IconWidget::from_raster(icon, size),
            Self::Vector(icon) => IconWidget::from_svg_icon(icon).icon_size(size),
        }
        .mode(IconMode::FullColor)
    }
}

/// Two marks are the same mark when they are the same resource.
///
/// `res!` hands back a process-wide `LazyLock`, so every call to one site yields
/// one address and pointer identity is exactly the question worth asking. The
/// alternative, comparing the decoded images, is a quarter-megabyte memcmp to
/// answer "is this the same `res!` call", and it would call two different
/// resources equal whenever someone shipped the same artwork twice.
impl PartialEq for BrandMark {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Raster(a), Self::Raster(b)) => std::ptr::eq(*a, *b),
            (Self::Vector(a), Self::Vector(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}

impl Eq for BrandMark {}

impl std::fmt::Debug for BrandMark {
    /// Deliberately not derived: `RasterIcon`'s own `Debug` prints its decoded
    /// pixel buffer, which for a 256×256 mark is a quarter of a megabyte of
    /// integers in the middle of whatever was being logged.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Raster(icon) => {
                write!(f, "BrandMark::Raster({}×{})", icon.width(), icon.height())
            }
            Self::Vector(_) => f.write_str("BrandMark::Vector"),
        }
    }
}

static BRAND_MARK: RwLock<Option<BrandMark>> = RwLock::new(None);

/// Declare the mark this application shows. Call **before** [`crate::run`], on
/// the main thread, beside [`register`].
///
/// ## Read late, unlike the identity beside it
///
/// [`register`] feeds the single-instance election and is read before
/// `AppContext` exists; this slot is read when a **window is built**, which is
/// as late as anything in the seam gets. That makes a late registration merely
/// ignored, the windows already built keeping the old mark, rather than the
/// half-migrated process a late [`register`] produces. Register both before
/// `run` anyway: it is the one moment at which every window is still unbuilt.
///
/// They are two slots and not one field because of that gap in read times, and
/// because the mark drags `teksilo::widgets` in behind it, which is nothing the
/// election path should have to link. An edition wanting its own face opens
/// **both** doors; opening only this one leaves the writer the community's name
/// under someone else's logo.
///
/// ## Not namespaced, and replace-wins
///
/// Like [`register`], and for the same reason: there is one mark, so there is
/// nothing per-extension to key. The later call wins outright and the earlier
/// caller is told nothing. This is a door for an *edition*, not for a plug-in.
///
/// The returned handle restores the previous mark on drop, which matters in
/// tests and is inert in an application, where the mark outlives the process.
/// Being a replace slot, it is a scope guard: see [`register`] for what dropping
/// two of them in the wrong order leaves behind.
pub fn register_brand_mark(mark: BrandMark) -> BrandMarkHandle {
    let mut slot = BRAND_MARK.write().unwrap_or_else(|e| e.into_inner());
    let previous = slot.replace(mark);
    BrandMarkHandle { previous }
}

/// Restores the previous brand mark when dropped.
#[derive(Debug)]
pub struct BrandMarkHandle {
    previous: Option<BrandMark>,
}

impl Drop for BrandMarkHandle {
    fn drop(&mut self) {
        let mut slot = BRAND_MARK.write().unwrap_or_else(|e| e.into_inner());
        *slot = self.previous.take();
    }
}

/// The running edition's mark, or the community one when nothing has registered.
///
/// **The only way any module in this crate should draw the application's own
/// logo.** A site that keeps embedding `skribisto.png` itself renders the
/// community mark under every other edition, in a title bar, silently;
/// `tests::no_module_draws_its_own_brand_mark` walks the source for exactly that.
pub fn brand_mark() -> BrandMark {
    BRAND_MARK
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_else(BrandMark::community)
}

/// Serialize a test that registers an identity.
///
/// The identity is process-wide and `cargo test` runs in parallel, so a test that
/// registers one races every test that reads it — including tests in *other*
/// modules (`open_registry`'s socket naming, the migration's offer conditions).
/// One lock for the whole crate, not one per test module, or those modules race
/// each other instead.
///
/// Learned from the lifecycle and settings registries, whose first drafts failed
/// intermittently for exactly this reason and read as flakes rather than as test
/// cross-talk.
#[cfg(test)]
pub(crate) fn lock_for_test() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole compatibility promise of this module: a build that registers
    /// nothing is byte-for-byte the application that existed before it.
    /// A mark of the *other* variant, so registering one also proves an edition
    /// may hand in a vector where the community edition ships a raster.
    fn a_test_mark() -> BrandMark {
        BrandMark::Vector(res!("assets/icons/welcome/info.svg"))
    }

    /// The same compatibility promise [`the_default_identity_is_the_community_one`]
    /// makes about the paths: a build that registers nothing draws exactly what it
    /// drew before this slot existed.
    #[test]
    fn the_default_brand_mark_is_the_community_one() {
        let _serial = lock_for_test();
        assert_eq!(brand_mark(), BrandMark::community());
    }

    #[test]
    fn a_registered_brand_mark_replaces_the_community_one() {
        let _serial = lock_for_test();
        let _h = register_brand_mark(a_test_mark());
        assert_eq!(brand_mark(), a_test_mark());
        assert_ne!(brand_mark(), BrandMark::community());
    }

    #[test]
    fn dropping_the_handle_restores_the_previous_brand_mark() {
        let _serial = lock_for_test();
        {
            let _h = register_brand_mark(a_test_mark());
            assert_eq!(brand_mark(), a_test_mark());
        }
        assert_eq!(brand_mark(), BrandMark::community());
    }

    /// The mark and the name are two slots read at two different moments, so an
    /// edition can move one without the other. Nothing stops that, and it is what
    /// makes a community build renameable in the title bar, but it does mean
    /// neither registration may quietly reset the other.
    #[test]
    fn the_mark_and_the_identity_are_independent() {
        let _serial = lock_for_test();
        let _mark = register_brand_mark(a_test_mark());
        assert_eq!(display_name(), "Skribisto");
        assert!(is_community());

        let _id = register(AppIdentity::new("eu", "acme", "acme-writer"));
        assert_eq!(
            brand_mark(),
            a_test_mark(),
            "registering an identity must not disturb the mark"
        );
    }

    /// A vector mark is sized by `icon_size`, a raster one by `from_raster`; both
    /// go through one method so that neither can be built without
    /// `IconMode::FullColor`. Construction only, and deliberately shallow: an
    /// `IconWidget` publishes neither its mode nor its size, so whether the
    /// artwork actually keeps its colours is a question only a rendered window
    /// can answer. What this test is for is the pair: a mark of either variant
    /// reaches `widget` without panicking on the size it is handed.
    #[test]
    fn both_variants_build_a_widget() {
        let _serial = lock_for_test();
        let _raster = BrandMark::community().widget(25.0);
        let _vector = a_test_mark().widget(60.0);
    }

    /// **The drift guard, for the mark.** Every module must draw the application
    /// logo through [`brand_mark`]; none may embed the community PNG itself.
    ///
    /// A site that keeps its own `res!("…/skribisto.png")` does not fail loudly.
    /// It renders the *community* mark in an edition's title bar, beside that
    /// edition's own name, and it looks like artwork rather than like a bug, so
    /// it survives review and ships. A directory walk rather than a fixed list,
    /// for the reason [`no_module_resolves_its_own_app_paths`] uses one: the case
    /// worth catching is a draw site added in a file nobody thought to check.
    #[test]
    fn no_module_draws_its_own_brand_mark() {
        use std::path::{Path, PathBuf};

        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }

        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);

        let mut offenders = Vec::new();
        for file in files {
            // This module *is* the one draw site, so it necessarily contains the
            // scanner's own needle.
            if file.file_name().is_some_and(|n| n == "identity.rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            for (index, _) in text.match_indices("skribisto.png") {
                let line = text[..index].matches('\n').count() + 1;
                offenders.push(format!("{}:{line}", file.display()));
            }
        }

        assert!(
            offenders.is_empty(),
            "these sites embed the community brand mark instead of going through \
             `identity::brand_mark()`, so they would draw the community logo under \
             any other edition:\n  {}\n\n\
             Draw it with `crate::identity::brand_mark().widget(size)`, which also \
             sets `IconMode::FullColor` so the artwork keeps its own colours \
             instead of being tinted flat.",
            offenders.join("\n  ")
        );
    }

    #[test]
    fn the_default_identity_is_the_community_one() {
        let _serial = lock_for_test();
        let id = current();
        assert_eq!(id.qualifier, "eu");
        assert_eq!(id.organization, "skribisto");
        assert_eq!(id.application, "Skribisto");
        assert_eq!(id.display_name, "Skribisto");
        assert!(id.is_community());
    }

    /// The licence follows the links and the update feed: the community's is the
    /// community's, and an edition that declares nothing claims nothing, least of
    /// all somebody else's terms.
    #[test]
    fn an_edition_does_not_inherit_the_community_licence() {
        let _serial = lock_for_test();
        assert_eq!(licence(), Some(LicenceNotice::community()));
        assert_eq!(copyright_since(), 2015);

        let _h = register(AppIdentity::new("eu", "acme", "acme-writer"));
        assert_eq!(licence(), None);

        let own = LicenceNotice {
            statement: || lit!("All rights reserved."),
            full_text: None,
        };
        let _h = register(
            AppIdentity::new("eu", "acme", "acme-writer")
                .with_licence(own)
                .with_copyright_since(2026),
        );
        assert_eq!(licence(), Some(own));
        assert_eq!(copyright_since(), 2026);
    }

    #[test]
    fn a_registered_identity_moves_the_paths_and_the_name() {
        let _serial = lock_for_test();
        let community = app_paths().expect("a home directory is detectable in tests");
        let _h = register(AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro"));

        assert_eq!(display_name(), "Skribisto Pro");
        assert!(!is_community());
        let edition = app_paths().expect("the edition resolves paths too");
        assert_ne!(
            edition.config_dir(),
            community.config_dir(),
            "an edition that registered its own identity must not share the community config dir \
             — that shared directory is what makes the two builds share one election"
        );
    }

    /// The windows keep their settings where the start-up reads them, whoever is
    /// running. The builder used to be given the community's triple outright, so under a
    /// registered identity one `general.toml` was read and another written.
    #[test]
    fn the_builder_keeps_its_files_in_the_running_identity_s_directories() {
        let _serial = lock_for_test();
        let of_the_builder = || {
            let builder = identify(teksilo::app::TeksiloAppBuilder::new());
            let paths = builder.configured_app_paths().expect("it is identified");
            (
                paths.config_file("general"),
                paths.data_file("window_state"),
            )
        };
        let of_the_start_up = || {
            let paths = app_paths().expect("a home directory is detectable in tests");
            (
                paths.config_file("general"),
                paths.data_file("window_state"),
            )
        };
        let community = of_the_builder();
        assert_eq!(community, of_the_start_up());
        let literal = AppPaths::new("eu", "skribisto", "Skribisto").expect("a home directory");
        assert_eq!(community.0, literal.config_file("general"));
        assert_eq!(community.1, literal.data_file("window_state"));

        let _h = register(AppIdentity::new("eu", "acme", "Acme Writer"));
        assert_eq!(of_the_builder(), of_the_start_up());
        assert_ne!(of_the_builder(), community);
    }

    /// `family_paths` is the exception that makes the cross-edition overwrite
    /// guard work; if it ever started following the registered identity, two
    /// editions would stop seeing each other's open projects.
    #[test]
    fn family_paths_ignore_the_registered_identity() {
        let _serial = lock_for_test();
        let community = family_paths().expect("a home directory is detectable in tests");
        let _h = register(AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro"));
        assert_eq!(
            family_paths().map(|p| p.config_dir().to_path_buf()),
            Some(community.config_dir().to_path_buf()),
            "the family directories must stay put, or the editions stop sharing a lock directory"
        );
    }

    #[test]
    fn dropping_the_handle_restores_the_previous_identity() {
        let _serial = lock_for_test();
        {
            let _h = register(AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro"));
            assert_eq!(display_name(), "Skribisto Pro");
        }
        assert_eq!(display_name(), "Skribisto");
        assert!(is_community());
    }

    /// The links follow the edition, which is the whole point of hanging them
    /// here: an edition that says nothing must not send its readers to the
    /// community tracker.
    #[test]
    fn the_links_follow_the_registered_identity() {
        let _serial = lock_for_test();
        assert_eq!(links(), ProjectLinks::community());
        {
            let _h = register(AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro"));
            assert_eq!(links(), ProjectLinks::default());
        }
        let own = ProjectLinks {
            issues: Some("https://example.org/issues".to_string()),
            ..ProjectLinks::default()
        };
        let _h = register(
            AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro").with_links(own.clone()),
        );
        assert_eq!(links(), own);
    }

    /// The display name is allowed to differ from the path name — a product can
    /// be "Skribisto Pro" on screen and `skribisto-pro` on disk.
    #[test]
    fn a_display_name_can_differ_from_the_application_name() {
        let id = AppIdentity::new("eu", "acme", "acme-writer").with_display_name("Acme Writer");
        assert_eq!(id.application, "acme-writer");
        assert_eq!(id.display_name, "Acme Writer");
    }

    /// Renaming only the title bar leaves the installation alone: same
    /// directories, same election, and no first-run import offered from itself.
    #[test]
    fn a_renamed_community_build_is_still_the_community_installation() {
        let id = AppIdentity::community().with_display_name("My Build");
        assert!(id.is_community());
    }

    #[test]
    fn distinct_identities_get_distinct_slugs() {
        let a = AppIdentity::community().slug();
        let b = AppIdentity::new("eu", "skribisto-pro", "Skribisto Pro").slug();
        assert_ne!(a, b);
        assert_eq!(
            a.len(),
            6,
            "the macOS sun_path budget depends on this length"
        );
        assert_eq!(b.len(), 6);
        assert!(b.chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// A slug is derived from the path triple alone, so two builds that differ
    /// only in what they call themselves on screen still elect together — which
    /// is the same claim `a_renamed_community_build_is_still_the_community_installation`
    /// makes about the directories.
    #[test]
    fn the_slug_ignores_the_display_name() {
        assert_eq!(
            AppIdentity::community().slug(),
            AppIdentity::community()
                .with_display_name("Something Else")
                .slug()
        );
    }

    /// **The drift guard.** Every module must resolve its directories through
    /// [`app_paths`] (or, for the one caller that needs it, [`family_paths`]);
    /// none may call `AppPaths::new` itself, nor `TeksiloAppBuilder::application`,
    /// which calls it on the triple it is given ([`identify`] does it for the
    /// builder), nor write the community's triple out for anything else to resolve.
    ///
    /// A site that keeps its own literal does not fail loudly — it silently reads
    /// and writes the *community's* file while every module around it uses the
    /// edition's, which is a half-migrated install and worse than no migration at
    /// all. This is not hypothetical: collapsing the original sites, a 23rd in
    /// `view_models/new_work.rs` was missed by a hand-built file list and only
    /// this walk found it.
    ///
    /// A directory walk rather than a fixed list, for the same reason
    /// `settings_keys`' key-drift test uses one: the case worth catching is a call
    /// added in a file nobody thought to check.
    #[test]
    fn no_module_resolves_its_own_app_paths() {
        use std::path::{Path, PathBuf};

        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }

        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);

        let mut offenders = Vec::new();
        for file in files {
            // This module *defines* the identity, so it is the one place allowed to
            // name a triple — and it necessarily contains the scanner's own needle.
            if file.file_name().is_some_and(|n| n == "identity.rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            // `for_testing` / `from_dirs` are fine; only what resolves a triple
            // through the OS decides which installation's files we touch.
            for resolver in ["AppPaths::new(", ".application(", "::application("] {
                for (index, _) in text.match_indices(resolver) {
                    let line = text[..index].matches('\n').count() + 1;
                    offenders.push(format!("{}:{line} ({resolver}…)", file.display()));
                }
            }
            // The triple may be laid out over several lines, so it is looked for
            // without its spaces.
            let packed: String = text.split_whitespace().collect();
            let triple = format!(
                "{COMMUNITY_QUALIFIER:?},{COMMUNITY_ORGANIZATION:?},{COMMUNITY_APPLICATION:?}"
            );
            if packed.contains(&triple) {
                offenders.push(format!("{} (the community triple)", file.display()));
            }
        }

        assert!(
            offenders.is_empty(),
            "these sites resolve their own directories instead of going through \
             `identity::app_paths()`, so they would keep reading the community \
             installation's files under any other edition:\n  {}\n\n\
             The application builder is identified by `identity::identify`.\n\n\
             If a site genuinely needs the community directories whatever edition is \
             running — today only `open_registry::dir`, so that the editions share one \
             lock directory and can see each other's open projects — use \
             `identity::family_paths()` and say why at the call site.",
            offenders.join("\n  ")
        );
    }

    /// The derived desktop id must name the entry the project actually installs.
    ///
    /// Asserting the string alone would pass just as happily if
    /// `resources/unix/applications/` were renamed tomorrow, and a desktop id
    /// that names no installed entry is precisely the failure this whole field
    /// exists to prevent: it is not an error, it just quietly matches nothing.
    /// So the test reads the shipped file instead of a literal.
    #[test]
    fn the_community_desktop_id_names_the_installed_entry() {
        use std::path::Path;

        let id = AppIdentity::community().desktop_id;
        assert_eq!(id, "eu.skribisto.skribisto");

        // `CARGO_MANIFEST_DIR` is `crates/teksilo_ui`; the packaging resources
        // live at the repository root.
        let entry = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/unix/applications")
            .join(format!("{id}.desktop"));

        assert!(
            entry.is_file(),
            "the derived desktop id `{id}` names no installed entry at {}. \
             A window announcing an id no `.desktop` file carries matches \
             nothing and reports nothing: the shell simply shows the fallback \
             icon, exactly as it did when no id was sent at all. Either the \
             entry was renamed, in which case follow it here, or the triple \
             changed, in which case rename the entry (and the Flatpak id, and \
             the MIME and metainfo files beside it, which all share the name).",
            entry.display()
        );
    }

    /// An edition gets its own id for free, and can still spell one out.
    #[test]
    fn an_edition_derives_or_overrides_its_desktop_id() {
        let derived = AppIdentity::new("eu", "skribisto", "Skribisto Pro");
        assert_eq!(
            derived.desktop_id, "eu.skribisto.skribisto-pro",
            "the last element follows the same lowercase-and-hyphenate rule as \
             the Linux config directory, so the two cannot disagree"
        );

        let overridden = derived.with_desktop_id("com.example.writer");
        assert_eq!(overridden.desktop_id, "com.example.writer");
        assert_eq!(
            overridden.application, "Skribisto Pro",
            "overriding the desktop id must not move the config directory"
        );
    }

    /// Every window in the process announces the same application.
    ///
    /// A walk rather than a list of the four known sites, for the same reason
    /// [`no_module_resolves_its_own_app_paths`] uses one: the case to catch is
    /// the *fifth* window, added later in a file nobody thought to check. It
    /// costs nothing to set and there is no visible symptom when it is missed.
    /// The window simply stops being this application on someone else's desktop.
    #[test]
    fn every_window_announces_its_app_id() {
        use std::path::{Path, PathBuf};

        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }

        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&src, &mut files);

        let mut offenders = Vec::new();
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            // Counted per file rather than parsed as a builder chain: every
            // window this crate builds is one `WindowConfig::new()` in a file of
            // its own, so the counts answer the question without a parser that
            // would itself need testing.
            let configs = text.matches("WindowConfig::new()").count();
            let announced = text.matches(".app_id(").count();
            if configs > announced {
                offenders.push(format!(
                    "{} ({configs} window(s), {announced} .app_id call(s))",
                    file.display()
                ));
            }
        }

        assert!(
            offenders.is_empty(),
            "these files build a window that sends no `app_id`, so on Wayland it \
             has no desktop identity at all: an unnamed dash and Alt+Tab entry \
             with the fallback icon, and unattributed notifications:\n  {}\n\n\
             Add `.app_id(crate::identity::desktop_id())` to the builder. Do not \
             write the id out: an edition registers its own identity, and a \
             hardcoded `eu.skribisto.skribisto` would claim to be the community \
             build under every one of them.",
            offenders.join("\n  ")
        );
    }
}
