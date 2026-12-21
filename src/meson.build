cargo = find_program('cargo', required: true)
blueprint_compiler = find_program('blueprint-compiler', required: true)

is_debug = get_option('buildtype') in ['debug', 'debugoptimized', 'plain']
profile_dir = is_debug ? 'debug' : 'release'
release_flag = is_debug ? '' : ' --release'
manifest = meson.project_source_root() / 'Cargo.toml'
target_dir = meson.project_build_root() / 'cargo-target'
output_path = meson.current_build_dir() / 'phonon'

build_script = '@0@ build@1@ --manifest-path "@2@" --target-dir "@3@" && cp "@3@/@4@/phonon" "@5@"'

custom_target('phonon',
  output: 'phonon',
  command: ['sh', '-c', build_script.format(cargo.full_path(), release_flag, manifest, target_dir, profile_dir, output_path)],
  build_by_default: true,
  build_always_stale: true,
  install: true,
  install_dir: get_option('bindir'),
)
