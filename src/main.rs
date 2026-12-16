// Hide the console window on Windows (release builds only)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use slint::{ComponentHandle, PhysicalPosition, TimerMode};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, Rect, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

const REPO_OWNER: &str = "Zofylon-Official";
const REPO_NAME: &str = "data_mine_app";

/// Returns Ok(true) if a newer version was downloaded and installed.
fn check_and_update() -> Result<bool, Box<dyn std::error::Error>> {
    let status = self_update::backends::github::Update::configure()
        .repo_owner(REPO_OWNER)
        .repo_name(REPO_NAME)
        .bin_name("init_app")
        .target("x86_64-pc-windows-msvc")
        .asset_identifier(".zip")
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .current_version(self_update::cargo_crate_version!())
        .build()?
        .update()?;
    Ok(status.is_updated())
}

/// Background thread: check shortly after start, then every 6 hours.
fn start_updater(exe_path: PathBuf) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        loop {
            match check_and_update() {
                Ok(true) => {
                    let exe = exe_path.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        let _ = std::process::Command::new(exe).spawn(); // relaunch new version
                        let _ = slint::quit_event_loop();
                    });
                    break;
                }
                Ok(false) => {}
                Err(e) => eprintln!("update check failed: {e}"),
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

/// Monitor rectangle (x, y, w, h) containing the point, else the primary monitor.
fn monitor_rect(px: f64, py: f64) -> (f64, f64, f64, f64) {
    let displays = display_info::DisplayInfo::all().unwrap_or_default();
    let found = displays
        .iter()
        .find(|d| {
            let (x, y) = (d.x as f64, d.y as f64);
            px >= x && px < x + d.width as f64 && py >= y && py < y + d.height as f64
        })
        .or_else(|| displays.iter().find(|d| d.is_primary))
        .or(displays.first());

    match found {
        Some(d) => (d.x as f64, d.y as f64, d.width as f64, d.height as f64),
        None => (0.0, 0.0, 1920.0, 1080.0),
    }
}

fn build_tray() -> TrayIcon {
    // Solid indigo square; replace with a real image later.
    let rgba: Vec<u8> = (0..32 * 32).flat_map(|_| [0x63, 0x66, 0xf1, 0xff]).collect();
    let icon = Icon::from_rgba(rgba, 32, 32).unwrap();

    TrayIconBuilder::new()
        .with_tooltip("My Tray App")
        .with_icon(icon)
        .build()
        .unwrap()
}

/// Show the About window in the middle of the primary monitor.
fn show_centered(win: &AboutWindow) {
    win.show().unwrap();
    win.window().set_minimized(false); // restore if it was minimized

    let (mx, my, mw, mh) = monitor_rect(0.0, 0.0);
    let size = win.window().size(); // physical pixels
    let x = mx + (mw - size.width as f64) / 2.0;
    let y = my + (mh - size.height as f64) / 2.0;
    win.window()
        .set_position(PhysicalPosition::new(x as i32, y as i32));
}

/// Show the panel next to the tray icon (above it when the taskbar is at the bottom).
fn show_panel_at(panel: &PanelWindow, rect: Rect) {
    panel.show().unwrap();

    let scale = panel.window().scale_factor() as f64;
    let (pw, ph) = (250.0 * scale, 450.0 * scale);
    let margin = 8.0 * scale;

    let (ix, iy) = (rect.position.x, rect.position.y);
    let (iw, ih) = (rect.size.width as f64, rect.size.height as f64);

    let (mx, my, mw, mh) = monitor_rect(ix, iy);

    let x = (ix + iw / 2.0 - pw / 2.0).clamp(mx + margin, mx + mw - pw - margin);
    let y = if iy > my + mh / 2.0 {
        iy - ph - margin
    } else {
        iy + ih + margin
    };

    panel
        .window()
        .set_position(PhysicalPosition::new(x as i32, y as i32));
}

fn main() -> Result<(), slint::PlatformError> {
    let about = AboutWindow::new()?;
    let panel = PanelWindow::new()?;

    // ---------- About window handlers ----------

    // Close: just hide (app keeps running in the tray)
    {
        let weak = about.as_weak();
        about.on_close_clicked(move || {
            if let Some(w) = weak.upgrade() {
                w.hide().unwrap();
            }
        });
    }

    // Minimize
    {
        let weak = about.as_weak();
        about.on_minimize_clicked(move || {
            if let Some(w) = weak.upgrade() {
                w.window().set_minimized(true);
            }
        });
    }

    // Drag the frameless window by its top bar
    {
        let weak = about.as_weak();
        about.on_drag_moved(move |dx, dy| {
            if let Some(w) = weak.upgrade() {
                let scale = w.window().scale_factor();
                let pos = w.window().position();
                w.window().set_position(PhysicalPosition::new(
                    pos.x + (dx * scale) as i32,
                    pos.y + (dy * scale) as i32,
                ));
            }
        });
    }

    // Submit the business details form
    {
        let weak = about.as_weak();
        about.on_submit(move || {
            if let Some(w) = weak.upgrade() {
                let name = w.get_full_name().to_string();
                let business = w.get_business().to_string();
                let email = w.get_email().to_string();
                let phone = w.get_phone().to_string();
                let kind = w.get_business_type().to_string();
                let city = w.get_city().to_string();

                // The .slint file only checks for empty values
                if !email.contains('@') {
                    w.set_status_ok(false);
                    w.set_status_text("Please enter a valid email address.".into());
                    return;
                }

                // TODO: send the data to your server/API here
                println!("{name} | {business} | {email} | {phone} | {kind} | {city}");

                w.set_status_ok(true);
                w.set_status_text("Details uploaded successfully.".into());

                // Clear the form
                w.set_full_name("".into());
                w.set_business("".into());
                w.set_email("".into());
                w.set_phone("".into());
                w.set_business_type("".into());
                w.set_city("".into());
            }
        });
    }

    // ---------- Panel handlers ----------

    // "Control Panel" row -> hide panel, show About centred
    {
        let (p, a) = (panel.as_weak(), about.as_weak());
        panel.on_open_control(move || {
            if let Some(p) = p.upgrade() {
                p.hide().unwrap();
            }
            if let Some(a) = a.upgrade() {
                show_centered(&a);
            }
        });
    }

    // Quit row
    panel.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    // Esc key
    {
        let p = panel.as_weak();
        panel.on_dismiss(move || {
            if let Some(p) = p.upgrade() {
                p.hide().unwrap();
            }
        });
    }

    // ---------- Tray ----------

    // Create the tray icon once the event loop is running
    let tray_holder: Rc<RefCell<Option<TrayIcon>>> = Rc::new(RefCell::new(None));
    {
        let holder = tray_holder.clone();
        slint::Timer::single_shot(Duration::from_millis(0), move || {
            *holder.borrow_mut() = Some(build_tray());
        });
    }

    // Poll tray clicks inside Slint's event loop
    let poll = slint::Timer::default();
    let panel_t = panel.clone_strong();
    poll.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                if panel_t.window().is_visible() {
                    panel_t.hide().unwrap();
                } else {
                    show_panel_at(&panel_t, rect);
                }
            }
        }
    });

    // ---------- Auto-update ----------
    let exe_path = std::env::current_exe().expect("exe path"); // capture BEFORE any update
    start_updater(exe_path);

    // Keep running even when no window is visible
    slint::run_event_loop_until_quit()
}