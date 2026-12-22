# SPDX-License-Identifier: GPL-3.0-or-later

# The same folder as plain cargo uses (.cargo/config.toml), so that nothing
# is built twice.
cargo_options = [
  '--manifest-path', meson.project_source_root() / 'Cargo.toml',
  '--target-dir', meson.project_build_root() / 'cargo',
]

# Any build type but debug (plain, as distributions build, too) is the
# release one.
if get_option('buildtype') == 'debug'
  rust_target = 'debug'
  cargo_build_options = cargo_options
else
  rust_target = 'release'
  cargo_build_options = cargo_options + ['--release']
endif

cargo_env = ['GPXFILM_LOCALEDIR=' + localedir, 'GPXFILM_APP_ID=' + app_id]

# The window and the command.
programs = custom_target(
  'cargo-build',
  build_by_default: true,
  build_always_stale: true,
  output: ['gpxfilm', 'gpxfilm-cli'],
  console: true,
  install: true,
  install_dir: bindir,
  command: [
    'env', cargo_env,
    cargo, 'build', cargo_build_options, '-p', 'gpxfilm', '-p', 'gpxfilm-cli',
    '&&',
    'cp', 'cargo' / rust_target / 'gpxfilm', 'cargo' / rust_target / 'gpxfilm-cli', '@OUTDIR@',
  ],
)

test('cargo-test', cargo,
  args: ['test', cargo_options],
  env: cargo_env,
  timeout: 900,
)

# Only debug builds can drive the window. Both on X servers of their own;
# the smoothness is measured alone.
window_env = [
  'GSETTINGS_SCHEMA_DIR=' + meson.project_build_root() / 'data',
  'GPXFILM_LOCALEDIR=' + meson.project_build_root() / 'po',
]
if rust_target == 'debug'
  test('tour', find_program(meson.project_source_root() / 'tests' / 'tour.sh'),
    args: [programs[0], programs[1]],
    depends: [programs, compiled_schemas, translations[0]],
    env: window_env,
    timeout: 300,
  )
  test('smoothness', find_program(meson.project_source_root() / 'tests' / 'smoothness.sh'),
    args: [programs[0]],
    depends: [programs, compiled_schemas, translations[0]],
    env: window_env,
    is_parallel: false,
    timeout: 300,
  )
endif
