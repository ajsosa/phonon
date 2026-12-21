project('Phonon', 'rust', version: '0.1.0', meson_version: '>= 1.12.1')

gnome = import('gnome')

dependency('gtk4', version: '>= 4.24.2')
dependency('libadwaita-1', version: '>= 1.10.0')
dependency('gstreamer-1.0', version: '>= 1.20')
dependency('gstreamer-audio-1.0', version: '>= 1.20')
dependency('gstreamer-play-1.0', version: '>= 1.20')
dependency('gstreamer-plugins-base-1.0', version: '>= 1.20')
dependency('gstreamer-plugins-bad-1.0', version: '>= 1.20')
dependency('gstreamer-bad-audio-1.0', version: '>= 1.20')

subdir('data')
subdir('src')

gnome.post_install(
  glib_compile_schemas: true,
  gtk_update_icon_cache: true,
  update_desktop_database: true,
)
