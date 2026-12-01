mod color;
mod math;
mod network;
mod renderer;

#[path = "../chess/board.rs"]
mod board;

#[path = "../chess/pieces.rs"]
mod pieces;

#[path = "../chess/ui.rs"]
mod ui;

mod platform {
    #[cfg(target_os = "windows")]
    pub mod windows;

    #[cfg(target_os = "linux")]
    pub mod linux;
}

fn main() {
    #[cfg(target_os = "windows")]
    platform::windows::run();

    #[cfg(target_os = "linux")]
    platform::linux::run();
}
