use anyhow::Result;
use gpui::{AppContext as _, AssetSource, Menu, MenuItem, SharedString, WindowOptions, px, size};
use gpui_component::Root;
use gpui_component_assets::Assets;
use protide_core::scripting::trust::TrustStore;
use protide_core::sync::{SyncConfig, SyncEngine};
use protide_ui::panels::{RequestHistory, ScriptTrust};
use protide_ui::{
    MainWindow, Quit, SaveRequest, SendRequest, ShowAbout, ShowHelp, StartSync, ToggleConsole,
    ToggleDocs, ToggleMockServer, ToggleSidebar, register_keybindings,
};
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/protide-logo.png");

/// The bundled logo as the window icon; a decode failure only costs the icon.
fn load_app_icon() -> Option<Arc<image::RgbaImage>> {
    let img = image::load_from_memory(APP_ICON_PNG)
        .inspect_err(|e| tracing::warn!("could not decode the app icon: {e}"))
        .ok()?;
    Some(Arc::new(img.to_rgba8()))
}

/// Lucide icons (ISC) gpui-component-assets lacks, served at `icons/<name>.svg`.
macro_rules! bundled_icons {
    ($($name:literal),+) => {
        &[$((
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../assets/icons/", $name, ".svg")),
        )),+]
    };
}

const ICONS: &[(&str, &[u8])] = bundled_icons!(
    "braces",
    "grip-vertical",
    "history",
    "inbox",
    "key-round",
    "pencil",
    "square",
    "trash-2"
);

/// gpui-component's bundled assets (icons, fonts) plus Protide's own logo and
/// icons, so the UI can reference them by path without reaching into this
/// crate's `assets/`.
struct ProtideAssets;

impl AssetSource for ProtideAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == protide_ui::LOGO_ASSET_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_PNG)));
        }
        if let Some((_, bytes)) = ICONS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(
            ICONS
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        Ok(paths)
    }
}

/// macOS takes the Dock and app switcher icon from the `.app` bundle's
/// `CFBundleIconFile` (see `packaging/macos/`), and `WindowOptions::icon` is
/// X11 only, so an unbundled binary (`cargo run`) shows the generic executable
/// icon unless we hand the image to NSApplication ourselves.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(APP_ICON_PNG);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

fn main() -> Result<()> {
    // Default to info level; override with RUST_LOG=debug cargo run
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    gpui_platform::application()
        .with_assets(ProtideAssets)
        .run(|cx| {
            #[cfg(target_os = "macos")]
            set_dock_icon();

            gpui_component::init(cx);

            cx.text_system()
                .add_fonts(vec![
                    std::borrow::Cow::Borrowed(
                        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
                    ),
                    std::borrow::Cow::Borrowed(
                        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf").as_slice(),
                    ),
                    std::borrow::Cow::Borrowed(
                        include_bytes!("../assets/fonts/JetBrainsMono-Italic.ttf").as_slice(),
                    ),
                    std::borrow::Cow::Borrowed(
                        include_bytes!("../assets/fonts/JetBrainsMono-BoldItalic.ttf").as_slice(),
                    ),
                ])
                .expect("Failed to load JetBrains Mono fonts");

            protide_ui::theme::init(cx);
            register_keybindings(cx);

            cx.set_menus([
                Menu::new("Protide").items([
                    MenuItem::action("About Protide", ShowAbout),
                    MenuItem::separator(),
                    MenuItem::action("Quit Protide", Quit),
                ]),
                Menu::new("Request").items([
                    MenuItem::action("Send Request", SendRequest),
                    MenuItem::action("Save Request", SaveRequest),
                ]),
                Menu::new("View").items([
                    MenuItem::action("Toggle Sidebar", ToggleSidebar),
                    MenuItem::action("Toggle Mock Server", ToggleMockServer),
                    MenuItem::action("Toggle Console", ToggleConsole),
                    MenuItem::action("Toggle API Explorer", ToggleDocs),
                ]),
                Menu::new("Help").items([MenuItem::action("Keyboard Shortcuts", ShowHelp)]),
            ]);

            cx.set_global(RequestHistory::new());
            cx.set_global(ScriptTrust(TrustStore::app_default()));

            let window_options = WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: size(px(1400.0), px(900.0)),
                })),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Protide".into()),
                    // macOS draws its own titlebar on top of ours unless this is
                    // transparent; opaque here means two stacked title bars.
                    appears_transparent: true,
                    // Vertically centered in the title bar; the lights are 12px tall.
                    traffic_light_position: Some(gpui::point(
                        px(9.0),
                        px((protide_ui::theme::sizes::TITLE_BAR - 12.0) / 2.0),
                    )),
                }),
                window_decorations: Some(gpui::WindowDecorations::Client),
                app_id: Some("protide".into()),
                icon: load_app_icon(),
                ..Default::default()
            };

            let start_sync: StartSync = Rc::new(|sync_folder| {
                let saved = protide_ui::session::load_group_secret();
                let mut engine = SyncEngine::new(SyncConfig {
                    sync_folder,
                    ..SyncConfig::lan(
                        dirs::config_dir().map(|d| d.join("protide").join("node_id")),
                        saved,
                    )
                });
                // A node without a saved group just started its own: keep it.
                if saved.is_none()
                    && let Some(secret) = engine.config().group_secret
                {
                    protide_ui::session::save_group_secret(&secret);
                }
                // A backend that fails to start reports it on the event
                // stream, where the console shows it.
                engine.init();
                engine
            });

            cx.open_window(window_options, |window, cx| {
                let view = cx.new(|cx| MainWindow::build(window, cx, start_sync));
                cx.new(|cx| Root::new(view, window, cx).window_shadow_size(gpui::px(0.0)))
            })
            .expect("Failed to open main window");
        });

    Ok(())
}
