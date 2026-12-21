install_data('io.binarysystem.phonon.gschema.xml',
  install_dir: get_option('datadir') / 'glib-2.0' / 'schemas')

install_data('phonon.svg',
  rename: 'io.binarysystem.phonon.svg',
  install_dir: get_option('datadir') / 'icons' / 'hicolor' / 'scalable' / 'apps')

desktop = configure_file(input: 'io.binarysystem.phonon.desktop.in',
  output: 'io.binarysystem.phonon.desktop',
  copy: true)
install_data(desktop, install_dir: get_option('datadir') / 'applications')

metainfo = configure_file(input: 'io.binarysystem.phonon.metainfo.xml.in',
  output: 'io.binarysystem.phonon.metainfo.xml',
  copy: true)
install_data(metainfo, install_dir: get_option('datadir') / 'metainfo')
