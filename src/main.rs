#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod drives;
mod model;
mod scanner;
mod updater;
mod win32_ui;

fn main() {
    win32_ui::run();
}
