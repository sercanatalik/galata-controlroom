//! galata-controlroom: the operator's control room for galata. Its first
//! section is the algos: how each one and its runner stand, what it has made
//! and done, and the switches that enable, disable, pause and resume it. Its
//! second is Squawk: the watcher's messages, spoken as they arrive.

mod algos;
mod dialog;
mod player;
mod room;
mod settings;
#[cfg(feature = "shot")]
mod shot;
mod squawk;
#[cfg(test)]
mod squawk_tests;
mod theme;
mod ui;
#[cfg(test)]
mod ui_tests;

use std::sync::Arc;

use galata_controlroom_core::address::Address;
use galata_controlroom_core::secrets::Secrets;
use galata_controlroom_core::store::Store;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Global, WindowBounds, WindowOptions, px, size};

/// The smallest the window may be, in points: the list beside one whole
/// detail column.
pub const MIN_WINDOW_WIDTH: f32 = 1080.;
pub const MIN_WINDOW_HEIGHT: f32 = 720.;
/// The window opens at this size unless `GALATA_CONTROLROOM_SIZE` says
/// otherwise.
pub const DEFAULT_WINDOW_WIDTH: f32 = 1380.;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 920.;

/// What every screen shares: the runtime that does the I/O, the app's
/// directory on disk, and where secrets are kept.
pub struct Core {
    /// HTTP runs here; GPUI's own executor only waits on what it sends back.
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub store: Store,
    /// Where the token is kept: the system keychain.
    pub secrets: Arc<dyn Secrets>,
    /// Where galata-markets answers, once connected in settings. Its token
    /// is read from `secrets` when needed, never kept here.
    pub markets_url: Option<Address>,
    /// Where the voice service answers, once set in settings: a service of
    /// its own, with a token of its own in `secrets`.
    pub voice_url: Option<Address>,
}

impl Global for Core {}

impl Core {
    pub fn get(cx: &App) -> &Core {
        cx.global::<Core>()
    }
}

/// The system keychain. A screenshot run keeps its secrets in memory, so it
/// can never read or change real ones.
fn secrets() -> Arc<dyn Secrets> {
    #[cfg(all(target_os = "macos", not(feature = "shot")))]
    {
        Arc::new(galata_controlroom_core::secrets::Keychain::new())
    }
    #[cfg(not(all(target_os = "macos", not(feature = "shot"))))]
    {
        #[allow(unused_mut)]
        let mut secrets = galata_controlroom_core::secrets::MemorySecrets::default();
        // A screenshot of what galata-markets serves is given its token for
        // the one run: `GALATA_CONTROLROOM_SHOT_MARKETS_TOKEN`.
        #[cfg(feature = "shot")]
        if let Ok(token) = std::env::var("GALATA_CONTROLROOM_SHOT_MARKETS_TOKEN") {
            use galata_controlroom_core::secrets::Secrets as _;
            let _ = secrets.set(galata_controlroom_core::secrets::MARKETS_TOKEN_NAME, &token);
        }
        Arc::new(secrets)
    }
}

/// `GALATA_CONTROLROOM_DIR` moves the app's directory, for development and
/// tests.
fn store() -> Store {
    match std::env::var_os("GALATA_CONTROLROOM_DIR") {
        Some(dir) => Store::at(dir),
        None => Store::default_location().expect("the system has an application data directory"),
    }
}

/// Give the running app its Dock icon.
///
/// A packaged app gets its icon from its bundle. This covers the app run as a
/// bare binary, and does no harm inside a bundle.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    const ICON: &[u8] = include_bytes!("../../../assets/icon.png");
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: called on the main thread with a valid image.
        unsafe {
            NSApplication::sharedApplication(main_thread).setApplicationIconImage(Some(&image))
        };
    }
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("galata-controlroom-io")
        .enable_all()
        .build()
        .expect("the I/O runtime starts");

    gpui_kit::application()
        .with_assets(theme::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::install(cx);
            #[cfg(target_os = "macos")]
            set_dock_icon();
            let store = store();
            let settings = store.settings();
            cx.set_global(Core {
                runtime: Arc::new(runtime),
                store,
                secrets: secrets(),
                markets_url: settings.markets_url,
                voice_url: settings.voice_url,
            });

            // `GALATA_CONTROLROOM_SIZE=1100x700` opens the window at another size.
            let (width, height) = std::env::var("GALATA_CONTROLROOM_SIZE")
                .ok()
                .and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                })
                .unwrap_or((DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT));
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            // A screenshot run draws offscreen: its window stays hidden and
            // takes no focus, so it cannot get in the way of other work.
            let quiet =
                cfg!(feature = "shot") && std::env::var_os("GALATA_CONTROLROOM_SHOT").is_some();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                show: !quiet,
                focus: !quiet,
                ..TitleBar::window_options()
            };
            let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| room::Room::new(window, cx))
            })
            .expect("the main window opens");
            #[cfg(feature = "shot")]
            shot::arm(window, cx);
            #[cfg(not(feature = "shot"))]
            let _ = window;
            if !quiet {
                cx.activate(true);
            }
        });
}
