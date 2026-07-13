# DisruptArmory

DisruptArmory is an unofficial WD1 weapon, item, entity, and SPK XML workflow tool.

## Features

- Weapon XML workflow
- Item XML workflow
- Entity Library workflow
- SPK XML Tool (converter + workspace inspector)
- SPK → XML conversion
- Editable SPK fields with diff and validation
- Source-backed SPK export, including clone export
- Simplified SPK Sound Depload workflow
- Workspace auto-refresh on external file changes
- Template import workflows
- Diff and validation panels
- Save workflows for supported XML files
- Pack workflows using user-configured external tools

## Release v0.2.0-alpha

Highlights in this release:

- SPK → XML Converter
- SPK XML Inspector
- Editable SPK fields
- SwitchEventDescriptor ID edit + Save-Rename (`{id}.spk.xml`)
- Source-backed SPK export
- Clone export support (ID mismatch between source SPK and workspace XML)
- Simplified SPK Sound Depload
- Depload Save/Reconcile via **Save SPK XML**
- Workspace Auto-Refresh

## Required external setup

DisruptArmory does not include original game files or external packing tools.

Configure the required paths in Settings after first launch:

- Gibbed tool path
- Entity Library pack tool path
- Depload pack tool path
- Unpacked Item Library Sources
- Localization Original File (for custom item localization)
- Localization Pack Tool (BAT, for item pack with custom localization)
- Optional custom pack output folder

## Not included

- Original unpacked sources for items.lib, shopsettings.lib, and iteminventorylists.lib
- Full `windy_city_depload.dat.converted.xml`
- Private SPK reference binaries (`docs/SPK-XML_Tool/references/*.spk`)
- SPK Coverage corpus test data
- Original localization XML (`main_english.xml`)
- External packing tools
- User workspaces
- Generated mod output

## Build (v0.2.0-alpha)

From the repository root:

```bash
npm install
npm run build
cd src-tauri
cargo check
cargo test --lib spk_depload
cd ..
npm run tauri:build
```

Release artifacts are written to:

```text
src-tauri/target/release/bundle/nsis/DisruptArmory_0.2.0_x64-setup.exe
src-tauri/target/release/bundle/msi/DisruptArmory_0.2.0_x64_en-US.msi
```

The standalone executable is also available at `src-tauri/target/release/DisruptArmory.exe`.

Windows may show a SmartScreen or unsigned-app warning for `v0.2.0-alpha`. This is expected because the build is not code-signed. Use “More info” → “Run anyway” if you trust the source.

### Rust tests

Full `cargo test --lib` expects local SPK reference files under `docs/SPK-XML_Tool/references/`, which are intentionally not shipped in this public repository. For release validation, `cargo test --lib spk_depload` is sufficient (uses inline fixtures).

## Feedback and support

Feedback, bug reports, and improvement ideas are welcome.

However, DisruptArmory was built primarily for my own WD1 modding workflow. Suggestions may or may not be implemented, depending on whether they fit that workflow and the direction of the tool.

This is a community alpha tool provided as-is. I do not guarantee support, compatibility with every setup, or responsibility for issues caused by using the tool. Always back up your workspace and game files before making changes.

## License

This project is licensed under the GNU General Public License v3.0. See [LICENSE](LICENSE).

## Disclaimer

DisruptArmory is an unofficial community tool and is not affiliated with Ubisoft, Watch Dogs, Gibbed, DisruptManager, or any other Disrupt modding project.

Back up your workspace before using the tool on important files.
