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

- Original unpacked sources for items.lib, shopsettings.lib, and iteminventorylists.lib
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

## Feedback and support

Feedback, bug reports, and improvement ideas are welcome.

However, DisruptArmory was built primarily for my own WD1 modding workflow. Suggestions may or may not be implemented, depending on whether they fit that workflow and the direction of the tool.

This is a community alpha tool provided as-is. I do not guarantee support, compatibility with every setup, or responsibility for issues caused by using the tool. Always back up your workspace and game files before making changes.


## License

This project is licensed under the GNU General Public License v3.0. See [LICENSE](LICENSE).

## Disclaimer

DisruptArmory is an unofficial community tool and is not affiliated with Ubisoft, Watch Dogs, Gibbed, DisruptManager, or any other Disrupt modding project.

Back up your workspace before using the tool on important files.
