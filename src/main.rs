mod album;
mod album_item;
mod artist;
mod artist_list;
mod discography_view;
mod key_rebind;
mod marquee;
mod marquee_dock;
mod models;
mod mpris;
mod music_controller;
mod music_loading;
mod smooth_scrolled_window;
mod song;
mod utils;
mod wave_generator;
mod waveform;
mod window;

use gtk::{
    gio::prelude::{ApplicationExt, ApplicationExtManual},
    glib,
    prelude::GtkWindowExt,
};

const APP_ID: &str = "io.binarysystem.phonon";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    let win = window::Window::new(app);
    win.present();
}
