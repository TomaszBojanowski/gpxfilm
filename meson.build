# SPDX-License-Identifier: GPL-3.0-or-later

project(
  'gpxfilm',
  version: '1.1.0',
  license: 'GPL-3.0-or-later',
  meson_version: '>= 1.6.0',
)

i18n = import('i18n')
gnome = import('gnome')
fs = import('fs')
python = find_program('python3')

if not fs.read('Cargo.toml').contains('\nversion = "@0@"\n'.format(meson.project_version()))
  error('Cargo.toml: the version of the workspace is not @0@'.format(meson.project_version()))
endif

base_id = 'me.bojanowski.Gpxfilm'
# The development profile is another application with its own ID. The
# settings stay shared.
if get_option('profile') == 'development'
  app_id = base_id + '.Devel'
  app_name = 'Gpxfilm (Devel)'
else
  app_id = base_id
  app_name = 'Gpxfilm'
endif

# GNOME 51 is the minimum.
gtk_dep = dependency('gtk4', version: '>= 4.24')
adw_dep = dependency('libadwaita-1', version: '>= 1.10')

cargo = find_program('cargo')
# Used by build.rs to build the resources.
find_program('glib-compile-resources')

prefix = get_option('prefix')
bindir = prefix / get_option('bindir')
datadir = prefix / get_option('datadir')
localedir = prefix / get_option('localedir')

subdir('data')
subdir('po')
subdir('crates')

# Checks of the source tree; each script says what it checks.
foreach check : ['spdx', 'names', 'todo', 'gettext_extract', 'pl_spaces', 'look', 'uses']
  test(check.replace('_', '-'), python,
    args: ['-I', meson.project_source_root() / 'tests' / check + '.py', meson.project_source_root()],
  )
endforeach
# Asks cargo, which has the crates once the programs are built.
test('licenses', python,
  args: [meson.project_source_root() / 'build-aux' / 'third-party-licenses.py', '--check'],
  depends: programs,
)
test('translations', find_program('sh'),
  args: [meson.project_source_root() / 'tests' / 'translations.sh', meson.project_source_root() / 'po'],
)

# `meson devenv -C build ./crates/gpxfilm` runs the app without installing
# it, with the settings schema and the translations of the build folder.
devenv = environment()
devenv.set('GSETTINGS_SCHEMA_DIR', meson.project_build_root() / 'data')
devenv.set('GPXFILM_LOCALEDIR', meson.project_build_root() / 'po')
meson.add_devenv(devenv)

gnome.post_install(
  glib_compile_schemas: true,
  gtk_update_icon_cache: true,
  update_desktop_database: true,
)

summary({
  'Application ID': app_id,
  'GTK': gtk_dep.version(),
  'libadwaita': adw_dep.version(),
})
