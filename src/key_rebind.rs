use crate::models::{PlayerControlAction, PlayerControlKeys};
use crate::window::Window;
use adw::gdk;
use glib::clone;
use glib::prelude::Cast;
use glib::subclass::prelude::ObjectSubclassIsExt;
use gtk::prelude::{BoxExt, ButtonExt, EventControllerExt, ListBoxRowExt, WidgetExt};
use gtk::{EventControllerKey, glib};

const NO_KEY: &str = "None";

const FAILED_ONCECELL: &str = "Failed to set rebind button";

mod imp {
    use adw::subclass::prelude::AdwDialogImpl;
    use adw::subclass::prelude::WidgetClassExt;
    use glib::subclass::object::ObjectImplExt;
    use glib::subclass::prelude::{ObjectImpl, ObjectSubclass};
    use gtk::glib;
    use gtk::subclass::prelude::{
        CompositeTemplateClass, CompositeTemplateInitializingExt, WidgetImpl,
    };
    use gtk::{CompositeTemplate, ListBox, TemplateChild};
    use std::cell::{Cell, OnceCell, RefCell};

    use crate::models::PlayerControlAction;

    #[derive(Debug, Default, CompositeTemplate)]
    #[template(file = "resources/key-rebind.blp")]
    pub struct KeyRebind {
        #[template_child]
        pub actions_list: TemplateChild<ListBox>,
        #[template_child]
        pub reset_button: TemplateChild<gtk::Button>,

        pub play_button: OnceCell<gtk::Button>,
        pub next_song_button: OnceCell<gtk::Button>,
        pub prev_song_button: OnceCell<gtk::Button>,
        pub next_album_button: OnceCell<gtk::Button>,
        pub prev_album_button: OnceCell<gtk::Button>,
        pub seek_forward_button: OnceCell<gtk::Button>,
        pub seek_backward_button: OnceCell<gtk::Button>,

        pub capturing: Cell<bool>,
        pub capturing_button: RefCell<Option<gtk::Button>>,
        pub capturing_original_label: RefCell<Option<String>>,
        pub capturing_action_name: RefCell<Option<PlayerControlAction>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for KeyRebind {
        const NAME: &'static str = "KeyRebind";
        type Type = super::KeyRebind;
        type ParentType = adw::Dialog;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for KeyRebind {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }
    impl WidgetImpl for KeyRebind {}
    impl AdwDialogImpl for KeyRebind {}
}

glib::wrapper! {
    pub struct KeyRebind(ObjectSubclass<imp::KeyRebind>)
    @extends adw::Dialog, gtk::Widget,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl KeyRebind {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }

    pub fn init_reset_button<F: (Fn() -> PlayerControlKeys) + 'static>(&self, on_reset: F) {
        self.imp().reset_button.get().connect_clicked(clone!(
            #[weak(rename_to = rebind)]
            self,
            move |_| {
                let keys = on_reset();
                if let Some(b) = rebind.imp().play_button.get() {
                    set_button_label_to(b, get_starting_label(keys.play).as_str())
                }
                if let Some(b) = rebind.imp().next_song_button.get() {
                    set_button_label_to(b, get_starting_label(keys.next_song).as_str())
                }
                if let Some(b) = rebind.imp().prev_song_button.get() {
                    set_button_label_to(b, get_starting_label(keys.prev_song).as_str())
                }
                if let Some(b) = rebind.imp().next_album_button.get() {
                    set_button_label_to(b, get_starting_label(keys.next_album).as_str())
                }
                if let Some(b) = rebind.imp().prev_album_button.get() {
                    set_button_label_to(b, get_starting_label(keys.prev_album).as_str())
                }
                if let Some(b) = rebind.imp().seek_forward_button.get() {
                    set_button_label_to(b, get_starting_label(keys.seek_forwards).as_str())
                }
                if let Some(b) = rebind.imp().seek_backward_button.get() {
                    set_button_label_to(b, get_starting_label(keys.seek_backward).as_str())
                }
            }
        ));
    }

    #[allow(clippy::expect_used)]
    pub fn init_buttons<F: Fn(PlayerControlAction, gdk::Key) + 'static>(
        &self,
        win: &Window,
        on_rebind: F,
    ) {
        let keys = &win.imp().player_control_keys.borrow();

        let mut starting_label = get_starting_label(keys.play);
        let (mut row, mut button) = make_key_row(
            "media-playback-start-symbolic",
            "Toggle Play / Pause",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::Play);
        self.imp().play_button.set(button).expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.seek_forwards);
        (row, button) = make_key_row(
            "media-seek-forward-symbolic",
            "Seek ahead",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::SeekForwards);
        self.imp()
            .seek_forward_button
            .set(button)
            .expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.seek_backward);
        (row, button) = make_key_row(
            "media-seek-backward-symbolic",
            "Seek backward",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::SeekBackwards);
        self.imp()
            .seek_backward_button
            .set(button)
            .expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.next_song);
        (row, button) = make_key_row(
            "media-skip-forward-symbolic",
            "Next Song",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::NextSong);
        self.imp()
            .next_song_button
            .set(button)
            .expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.prev_song);
        (row, button) = make_key_row(
            "media-skip-backward-symbolic",
            "Previous Song",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::PreviousSong);
        self.imp()
            .prev_song_button
            .set(button)
            .expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.next_album);
        (row, button) = make_key_row("edit-redo-symbolic", "Next Album", starting_label.as_str());
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::NextAlbum);
        self.imp()
            .next_album_button
            .set(button)
            .expect(FAILED_ONCECELL);

        starting_label = get_starting_label(keys.prev_album);
        (row, button) = make_key_row(
            "edit-undo-symbolic",
            "Previous Album",
            starting_label.as_str(),
        );
        self.imp().actions_list.get().append(&row);
        self.connect_capture(&button, PlayerControlAction::PreviousAlbum);
        self.imp()
            .prev_album_button
            .set(button)
            .expect(FAILED_ONCECELL);

        let key_controller = EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);

        let obj = self.clone();
        key_controller.connect_key_pressed(move |_, keyval, _keycode, _modifier| {
            let imp = obj.imp();
            if !imp.capturing.get() {
                return glib::Propagation::Proceed;
            }
            if keyval == gdk::Key::Escape {
                obj.exit_capture_mode();
                return glib::Propagation::Stop;
            }

            let key_string = match keyval.name() {
                Some(s) => s.to_string(),
                None => {
                    eprintln!("Failed to get gdk keyval's name");
                    imp.capturing_original_label
                        .borrow_mut()
                        .replace(String::from(NO_KEY));
                    return glib::Propagation::Stop;
                }
            };

            if let Some(action_name) = imp.capturing_action_name.borrow().clone() {
                on_rebind(action_name, keyval);
            }

            obj.process_conflicts(key_string.as_str(), &on_rebind);

            imp.capturing_original_label
                .borrow_mut()
                .replace(key_string);
            obj.exit_capture_mode();
            glib::Propagation::Stop
        });
        self.add_controller(key_controller);
    }

    pub fn exit_capture_mode(&self) {
        self.set_rebind_button_label();
        self.imp().capturing_button.borrow_mut().take();
        self.imp().capturing_original_label.borrow_mut().take();
        self.imp().capturing.set(false);
    }

    pub fn connect_capture(&self, button: &gtk::Button, action_name: PlayerControlAction) {
        let obj = self.clone();
        let button_clone = button.clone();
        let action_name_clone = action_name.clone();

        button.connect_clicked(move |button| {
            let imp = obj.imp();

            if imp.capturing.get() {
                return;
            }

            let original_label = get_button_label(button).unwrap_or_else(|| NO_KEY.to_string());

            // Start capture mode
            imp.capturing.set(true);
            *imp.capturing_button.borrow_mut() = Some(button_clone.clone());
            *imp.capturing_original_label.borrow_mut() = Some(original_label);
            *imp.capturing_action_name.borrow_mut() = Some(action_name_clone.clone());
            if let Some(child) = button_clone.child()
                && let Some(label) = child.downcast_ref::<gtk::Label>()
            {
                label.set_text("…");
            }
        });
    }

    pub fn set_rebind_button_label(&self) {
        let button = match self.imp().capturing_button.borrow().clone() {
            Some(button) => button,
            None => {
                eprintln!("Failed to borrow capturing_button");
                return;
            }
        };

        let orig = match self.imp().capturing_original_label.borrow().clone() {
            Some(label) => label,
            None => {
                eprintln!("Failed to borrow capturing_original_label");
                return;
            }
        };

        let child = match button.child() {
            Some(child) => child,
            None => {
                eprintln!("Failed to get KeyRebind button label");
                return;
            }
        };

        if let Some(label) = child.downcast_ref::<gtk::Label>() {
            label.set_text(&orig);
        } else {
            eprintln!("Failed to downcast KeyRebind button label");
        }
    }

    fn process_conflicts<F: Fn(PlayerControlAction, gdk::Key)>(&self, label: &str, on_rebind: F) {
        unset_conflict_button(
            self.imp().play_button.get(),
            label,
            PlayerControlAction::Play,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().next_song_button.get(),
            label,
            PlayerControlAction::NextSong,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().prev_song_button.get(),
            label,
            PlayerControlAction::PreviousSong,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().next_album_button.get(),
            label,
            PlayerControlAction::NextAlbum,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().prev_album_button.get(),
            label,
            PlayerControlAction::PreviousAlbum,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().seek_forward_button.get(),
            label,
            PlayerControlAction::SeekForwards,
            &on_rebind,
        );
        unset_conflict_button(
            self.imp().seek_backward_button.get(),
            label,
            PlayerControlAction::SeekBackwards,
            &on_rebind,
        );
    }
}

fn get_starting_label(key: gdk::Key) -> String {
    if key == gdk::Key::VoidSymbol {
        return NO_KEY.to_string();
    }

    match key.name() {
        Some(label) => label.to_string(),
        None => NO_KEY.to_string(),
    }
}

fn unset_conflict_button<F: Fn(PlayerControlAction, gdk::Key)>(
    rebind_button: Option<&gtk::Button>,
    label: &str,
    action: PlayerControlAction,
    on_rebind: F,
) {
    if let Some(button) = rebind_button
        && let Some(l) = get_button_label(button)
        && l == label
    {
        on_rebind(action, gdk::Key::VoidSymbol);
        set_button_label_to(button, "None");
    }
}

pub fn set_button_label_to(button: &gtk::Button, text: &str) {
    let child = match button.child() {
        Some(child) => child,
        None => {
            eprintln!("Failed to get KeyRebind button label");
            return;
        }
    };

    if let Some(label) = child.downcast_ref::<gtk::Label>() {
        label.set_text(text);
    } else {
        eprintln!("Failed to downcast KeyRebind button label");
    }
}

pub fn get_button_label(button: &gtk::Button) -> Option<String> {
    let child = match button.child() {
        Some(child) => child,
        None => {
            eprintln!("Failed to get KeyRebind button label");
            return None;
        }
    };

    if let Some(label) = child.downcast_ref::<gtk::Label>() {
        return Some(label.text().to_string());
    } else {
        eprintln!("Failed to downcast KeyRebind button label");
    }

    None
}

fn make_key_row(icon_name: &str, label: &str, button_label: &str) -> (adw::ActionRow, gtk::Button) {
    let row = adw::ActionRow::builder()
        .activatable(false)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .build();

    let header = gtk::Box::builder()
        .focusable(false)
        .orientation(gtk::Orientation::Horizontal)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .build();

    header.add_css_class("header");
    header.add_css_class("horizontal");

    // Icon box
    let icon_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let icon_image = gtk::Image::new();
    icon_image.set_icon_name(Some(icon_name));
    icon_image.set_halign(gtk::Align::Fill);
    icon_box.append(&icon_image);

    // Label box
    let label_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .margin_start(10)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    label_box.set_css_classes(&["title", "vertical"]);

    let label_label = gtk::Label::new(Some(label));
    label_label.set_halign(gtk::Align::Fill);
    label_box.append(&label_label);

    // Suffix button box
    let suffix_box = gtk::Box::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Fill)
        .hexpand(true)
        .orientation(gtk::Orientation::Horizontal)
        .build();
    suffix_box.set_css_classes(&["suffixes", "horizontal"]);

    let button = gtk::Button::builder()
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Center)
        .build();
    button.set_css_classes(&["text-button"]);
    let button_label_widget = gtk::Label::new(Some(button_label));
    button.set_child(Some(&button_label_widget));
    suffix_box.append(&button);

    header.append(&icon_box);
    header.append(&label_box);
    header.append(&suffix_box);

    row.set_child(Some(&header));
    (row, button)
}
