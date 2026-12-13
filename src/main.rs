#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod games;
mod gfx;
mod platform;
mod rng;
mod save;
mod ui;

use std::time::Instant;
use winit::event_loop::EventLoop;

use crate::app::App;
use crate::platform::AppEvent;
use crate::platform::win::SingleInstanceGuard;

fn main() {
    let launch_instant = Instant::now();
    let args: Vec<String> = std::env::args().collect();

    #[cfg(debug_assertions)]
    if let Some(pos) = args.iter().position(|a| a == "--dump-all") {
        let dir = args.get(pos + 1).map(String::as_str).unwrap_or("dump_out");
        app::dump_all_states(std::path::Path::new(dir)).expect("dump all states");
        return;
    }

    if let Some(pos) = args.iter().position(|a| a == "--pick-image") {
        let hwnd = args
            .get(pos + 1)
            .and_then(|s| s.parse::<isize>().ok())
            .unwrap_or(0);
        std::process::exit(platform::image_import::run_pick_image(hwnd));
    }

    if let Some(pos) = args.iter().position(|a| a == "--import-image") {
        let code = match args.get(pos + 1) {
            Some(p) => platform::image_import::run_import_image(std::path::Path::new(p)),
            None => 1,
        };
        std::process::exit(code);
    }

    let start_hidden = args.iter().any(|a| a == "--hidden");

    let Some(_instance_guard) = SingleInstanceGuard::acquire() else {
        return;
    };

    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .expect("build event loop");
    let proxy = event_loop.create_proxy();

    let mut app = App::new(launch_instant, start_hidden, proxy);
    event_loop.run_app(&mut app).expect("run app");
}
