//! What companion mode can do on this computer: `cargo run --example companion_probe -- [part of a title]`.
//!
//! Without a title it prints what the system allows and which windows could be shared. With one
//! it also reads the first window whose title has it, and says how much each program tells about
//! itself. It changes nothing.

#![allow(clippy::print_stdout)]

use std::time::Instant;

use vizier_app::companion::{
    outline,
    platform::{Do, this_system},
};

fn main() {
    let desktop = this_system();
    println!("{:#?}", desktop.can());
    let windows = match desktop.windows() {
        Ok(windows) => windows,
        Err(e) => return println!("no list of windows: {e:?}"),
    };
    let wanted = std::env::args().nth(1).map(|t| t.to_lowercase());
    for window in &windows {
        println!("{:<20} {}", window.app, window.title);
    }
    let Some(wanted) = wanted else { return };
    let Some(window) = windows.iter().find(|w| w.title.to_lowercase().contains(&wanted)) else {
        return println!("no window with {wanted:?} in its title");
    };
    let start = Instant::now();
    match desktop.read(window.handle, None, outline::MAX_READ) {
        Ok(reading) => {
            let count = |action: Do| reading.nodes.iter().filter(|n| n.actions.contains(&action)).count();
            println!(
                "\n{:?}: {} controls in {:?}; {} to press, {} to type in",
                window.title,
                reading.nodes.len(),
                start.elapsed(),
                count(Do::Press),
                count(Do::SetText)
            );
            println!("{}", outline::outline(&reading, 1, 3_000, true).text);
        }
        Err(e) => println!("\nnot read: {e:?}"),
    }
    let start = Instant::now();
    match desktop.picture(window.handle) {
        Ok(p) => println!("picture {}x{} in {:?}", p.width, p.height, start.elapsed()),
        Err(e) => println!("no picture: {e:?}"),
    }
}
