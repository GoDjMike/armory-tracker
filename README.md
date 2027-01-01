# Armory Tracker

Armory Tracker is a Windows 10/11 desktop app for tracking equipment, custody and maintenance across storage sites. It stores records in a local SQLite database. Phone and tablet users can scan a session QR code and work in their browser.

**Windows x64 preview** · [Download from GitHub Releases](https://github.com/GoDjMike/armory-tracker/releases)

This self-signed preview is for evaluation with fictional data on an isolated test PC. Windows does not trust the test publisher by default. Review the release notes and check the installer’s SHA-256 checksum before testing. Do not install a test root certificate or disable Windows security.

[![Armory Tracker overview showing 84 assets across six sites, an overdue return, low stock and a temporary transfer](docs/screenshots/overview.png)](docs/screenshots/overview.png)

*The overview shows what needs attention across all sites. Screenshots use fictional training records and a simulated mobile session. Select any image to enlarge it.*

## What you can do

- Register assets individually or import a spreadsheet. Print barcode labels and find items by tag or serial number.
- Record checkouts, transfers, repairs and maintenance. Review the audit trail and export reports.
- Start a temporary mobile session, compare pairing codes and approve the device on the desktop. Check pending changes before ending the session.

| Find equipment by site | Register an asset |
| :---: | :---: |
| [![Dark mode inventory filtered to Central Armory, showing storage locations, custody status and round counts](docs/screenshots/inventory-dark.png)](docs/screenshots/inventory-dark.png) | [![Registration form with a template picker and optional sections for labels, specifications and acquisition details](docs/screenshots/register-asset.png)](docs/screenshots/register-asset.png) |

## Try it on Windows

Install [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/) including Microsoft C++ build tools, the Windows SDK, WebView2 and stable Rust with the MSVC toolchain. Use Node.js 22 or newer with npm.

```powershell
npm ci
npm run build
npm run tauri -- dev
```

The initial build creates the mobile files the Rust backend embeds. Repeat it after changing the mobile client. On first run, create a local administrator and start with an empty vault or load the optional fictional training dataset. The sample records are illustrative. Use your organization's approved procedures and service documentation.

Existing installations retain the original database location at `%LOCALAPPDATA%\missouri\ArmoryAssetTracker\data`. Development and installed builds can open the same data. Use a separate Windows account for testing and back up the data directory with the application closed before upgrading.

## Connect a tablet

Open **Mobile & sync → Start session**. The QR code opens the mobile page in the tablet browser. A live camera needs a trusted HTTPS page and camera permission. Where the page is reachable over trusted LAN HTTP, try a barcode photo, an external scanner or manual input.

| Look up a barcode | Verify a rack |
| :---: | :---: |
| [![Mobile asset lookup with camera and photo scanning, custody information and repair actions](docs/screenshots/mobile-lookup.png)](docs/screenshots/mobile-lookup.png) | [![Mobile spot check with two of four items verified and the remaining two listed for inspection](docs/screenshots/mobile-audit.png)](docs/screenshots/mobile-audit.png) |

For guest Wi-Fi or workstations that block inbound connections, an administrator can [deploy the optional HTTPS relay](docs/MOBILE.md#stable-relay-deployment) once per site. Both devices connect outward. No separate mobile app or project-operated service is required. The desktop stays open during inventory.

Keep the desktop sync hub on a protected network. Never publish it to the internet. Treat pairing links, session screenshots, backups and browser data as sensitive. Please use synthetic examples in issues and pull requests.

## Build and test

```powershell
npm run audit:design
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run build:windows
```

The local unsigned installer is under `src-tauri/target/release/bundle/nsis/`. Maintainers can [run the Windows signing workflow](docs/RELEASING.md#self-signed-test-build) to verify a self-signed build without publishing a release.

For browser checks, install Chrome or set `CHROME_PATH` to a Chromium executable and run these commands from the project root.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --lib browser_reads_printed_labels -- --ignored
node tests/peer-browser.mjs
node tests/peer-browser.mjs --qr
```

See [pairing and troubleshooting](docs/MOBILE.md), [design system and UX principles](docs/DESIGN_SYSTEM.md) and [signing a Windows release](docs/RELEASING.md).

## License

[Apache License 2.0](LICENSE).
