mod artist_list;
mod window;
mod music_loading;
mod models;
mod smooth_scrolled_window;
mod artist;
mod utils;
mod discography_view;

use gtk::{
    gio::prelude::{ApplicationExt, ApplicationExtManual},
    glib,
    prelude::GtkWindowExt,
};

const APP_ID: &str = "io.binarysystem.phonos";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    let win = window::Window::new(app);
    win.present();
}
