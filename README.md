# DisruptArmory

DisruptArmory is an unofficial WD1 weapon, item, and entity XML workflow tool.

## Features

- Weapon XML workflow
- Item XML workflow
- Entity Library workflow
- Template import workflows
- Diff and validation panels
- Save workflows for supported XML files
- Pack workflows using user-configured external tools

## Required external setup

DisruptArmory does not include original game files or external packing tools.

Configure the required paths in Settings after first launch:

- Gibbed tool path
- Entity Library pack tool path
- Depload pack tool path
- Unpacked Item Library Sources
- Optional custom pack output folder

## Not included

- Folder containing the unpacked original sources for items.lib, shopsettings.lib, and iteminventorylists.lib.
- Full `windy_city_depload.dat.converted.xml`
- External packing tools
- User workspaces
- Generated mod output

## Build

```bash
npm install
npm run build
cargo check
npm run tauri:build
```

Run `cargo check` from the `src-tauri/` directory.

## License

This project is licensed under the GNU General Public License v3.0. See [LICENSE](LICENSE).

## Disclaimer

DisruptArmory is an unofficial community tool and is not affiliated with Ubisoft, Watch Dogs, Gibbed, DisruptManager, or any other Disrupt modding project.

Back up your workspace before using the tool on important files.
