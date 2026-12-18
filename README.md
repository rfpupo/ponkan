<p align="center">
  <img src="assets/ponkan.svg" width="245" alt="pon//kan.">
</p>

<p align="center">Keep your VALORANT settings in profiles you can switch between or share.</p>

<p align="center">
  <a href="https://github.com/rfpupo/ponkan/releases/download/v0.3.0-beta/ponkan_0.3.0_x64-setup.exe"><img src="assets/download.svg" height="48" alt="Download for Windows"></a>
</p>

<p align="center">
  <a href="https://github.com/rfpupo/ponkan/releases"><img src="assets/releases.svg" height="38" alt="All releases"></a>
  <a href="https://github.com/rfpupo/ponkan/issues/new" title="Report a bug"><img src="assets/report.svg" height="38" alt="Report a bug" title="Report a bug"></a>
</p>

## About

Ponkan is a free, open-source desktop app for managing your VALORANT settings on Windows. If you like to experiment with different configurations or keep a separate setup for practice, you can save each one as a profile and return to it later.

Each profile has its own name and can be managed from a single library. You can also export a profile to a file or share supported settings with a friend through a short code.

Ponkan works outside the game. It focuses on settings management and does not include an in-game overlay or gameplay automation.

<p align="center"><img src="assets/screenshots/profiles.png" alt="Ponkan profile library with three example profiles" width="850"></p>
<p align="center"><sub>The profile library, shown with example profiles and no real account data.</sub></p>

## Features

<img src="assets/section-mark.svg" width="22" alt=""> **Profile management**

- **Save and update:** Save your current local and Riot cloud settings as a named profile. If you make changes later, use the save icon to update it.
- **Apply:** Restore a profile while VALORANT is closed. Ponkan checks the Riot session and can back up your current configuration first.
- **Organize:** Search, sort, rename and favorite profiles. Give each profile its own image or keep the default cat avatar.
- **Compare:** For supported profiles, an indicator lets you know when the saved settings match your current local and cloud configuration.
- **Recycle bin:** Recover deleted profiles or remove them permanently. You can choose how long they stay in the recycle bin.

<img src="assets/section-mark.svg" width="22" alt=""> **Import and sharing**

- **File export (.pkn):** Keep a copy of a profile or send it to someone as a local file. You can include an author, description and avatar.
- **File import:** Preview a profile, choose its name and add it to your library. Importing a profile leaves your current game settings untouched until you apply it.
- **Short share codes:** Share supported settings without sending a file. Codes are optional and use is.gd, so generating or importing one requires an internet connection.
- **Guided recovery:** If an apply operation is interrupted, Ponkan keeps a recovery record and offers verified options to restore, complete or keep the current configuration instead of silently overwriting it.

<img src="assets/section-mark.svg" width="22" alt=""> **Store (read-only beta)**

- **Store overview:** Open Store to see the daily offers, accessory offers and Night Market for the signed-in account, with prices, discounts and balances. It is only queried when you open Store or press refresh.
- **No purchases:** The store view is read-only. It does not buy items, claim rewards or change account data.

<img src="assets/section-mark.svg" width="22" alt=""> **Application preferences**

- Choose between dark, light and system appearance.
- Use the app in English, Brazilian Portuguese or Spanish.
- Configure confirmations before applying or overwriting profiles.
- Enable automatic backups before switching profiles.
- Choose whether Ponkan starts with Windows, starts minimized or closes to the system tray.
- Set the recycle bin retention period.

## Screenshots

A closer look at the settings page and the sharing options. The screenshots were captured using the app's interface with example data.

<table>
  <tr>
    <td align="center" width="50%"><img src="assets/screenshots/settings.png" alt="Application settings with appearance, language and safety preferences"><br><strong>Settings</strong></td>
    <td align="center" width="50%"><img src="assets/screenshots/share.png" alt="Share profile dialog with share code and local file export choices"><br><strong>Sharing</strong></td>
  </tr>
</table>

<p align="center"><img src="assets/divider.svg" alt="" width="100%"></p>

## Download & installation

### Requirements

| Requirement | Details |
| --- | --- |
| Operating system | Windows 11, 64-bit |
| Runtime | Microsoft Edge WebView2 (the installer can download its bootstrapper) |
| Game services | VALORANT installed, with the Riot Client signed in when saving or applying profiles |
| Internet | Needed to communicate with Riot and use short share codes |

### Install

1. Once the beta is published, open [Releases](https://github.com/rfpupo/ponkan/releases) and download `ponkan_0.3.0_x64-setup.exe`.
2. If you want to verify your download, compare the result of the following PowerShell command with the value in `SHA256SUMS.txt`:

   ```powershell
   Get-FileHash .\ponkan_0.3.0_x64-setup.exe -Algorithm SHA256
   ```

3. Run the installer and follow the setup instructions. Ponkan installs for your current Windows user.
4. Open Ponkan from the Start menu.

The beta installer is not digitally signed, so you may see a Windows SmartScreen warning. The checksum lets you check whether your download matches the published installer, although it cannot establish that a program is safe. Always download from the project's official releases and take unexpected security warnings seriously.

If you're coming from an older version, keep a backup of your existing profiles. The installer can block an upgrade when it detects legacy data because automatic migration is not yet supported. Leave that data in place.

## Getting started

### Save your first profile

1. Sign in to the Riot Client and set up VALORANT the way you normally play.
2. Close VALORANT.
3. Open Ponkan, go to **Profiles** and select **New profile**.
4. Give the profile a name and save it.

### Restore or update a profile

1. Make sure VALORANT is closed and you're signed in to the intended Riot account.
2. Find the profile you want to use and select **Apply**.
3. Once the operation finishes, you can open the game again.
4. If you want to save your latest changes to an existing profile instead, select its save icon.

You can turn on automatic backups in Settings to keep a copy of your current configuration before switching. Keeping a separate backup is also a good idea while testing a beta.

### Import or share a profile

Open a profile's options menu and choose **Share profile**. From there, **Generate share code** lets you share supported portable settings, while **Export file (.pkn)** creates a local file. To receive a profile, use **Import** in your profile library.

Both options serve different purposes. Codes are convenient for sharing, but they are not private links. A full file may include account identifiers and device-specific settings, so check what you're sending and import profiles from people you trust.

## How it works

Ponkan is built with React and TypeScript for the interface and Tauri for the desktop application. Its Rust backend handles local files and communicates with the Riot Client and Riot's player preference service.

| Operation | What happens |
| --- | --- |
| Save | Reads cloud preferences from the current authenticated Riot session and stores them alongside local configuration data. |
| Apply | Checks that the game is closed, reconciles pending recovery records, validates the session and prepares the local and cloud changes. |
| Export | Creates a local .pkn package with profile metadata and integrity information. |
| Import | Checks the selected package or decoded portable settings before adding a profile to the library. |
| Short code | Uses is.gd to share and retrieve compressed portable settings. |
| Store | Reads the signed-in account's storefront and wallet from Riot's undocumented services when you open Store or refresh. Read-only; no purchases. |

The backend includes transaction and recovery logic to help handle interrupted operations. Testing those recovery paths with live game data is still part of the beta work.

The integration relies on undocumented Riot interfaces. Updates to VALORANT or the Riot Client may require changes to Ponkan as well.

<p align="center"><img src="assets/divider.svg" alt="" width="100%"></p>

## Privacy & security

Your profiles, preferences, avatars, recycle bin entries and recovery records are stored on your computer. Ponkan has no separate account system, advertising or developer-hosted analytics service.

Saving and applying profiles uses your existing Riot Client session. Authorization tokens are handled in memory by the native backend. The local HTTPS connection accepts the Riot Client's local certificate, while connections to Riot's cloud service use TLS.

If you choose to generate or import a short code, Ponkan communicates with is.gd. That service can receive the compressed settings and network metadata. The codes are not encrypted or confidential. Exporting a local file does not require sending it to that service. Opening Store uses your Riot Client session to read your own storefront and wallet (read-only) and fetches public item metadata and client version from valorant-api.com, which is cached locally by the interface. Details are in [Privacy](PRIVACY.md). The [Security](SECURITY.md) page explains how to report security issues without sharing private information.

## Limitations

Version 0.3.0 is the beta for Windows 11 x64. The Windows CI build has passed, automated tests cover the isolated validation lab, and the installer candidate was checked in an isolated directory. In-game checks confirmed that sensitivity, V-Sync and display mode from a test profile loaded in VALORANT; resolution, monitor and frame-rate limit settings were only partially verified. Migration from older versions is not supported yet, and the installer blocks legacy data instead of modifying it.

Ponkan is an independent project and has not been approved by Riot. Its settings integration uses undocumented services, so compatibility and protection against account restrictions cannot be guaranteed. Riot review and applicable distribution approval remain pending.

A few other things to keep in mind:

- The installer is currently unsigned, and updates are installed manually.
- Profiles may behave differently across accounts, computers or game versions. Portable profiles may contain only a subset of the original settings.
- The store view relies on undocumented Riot endpoints (read-only, no purchases) and can stop working if Riot changes them. Riot's store, pricing and account data belong to Riot; this view is not approved or endorsed by Riot.
- Video settings are computer-dependent: resolution and refresh rate from a profile are applied only when the destination monitor supports them, while monitor and hardware keys are preserved from the destination. In-game verification confirmed that sensitivity, V-Sync and display mode loaded; resolution and monitor fields remained disabled in Windowed Fullscreen on the tested machine, and the frame-rate limit was written to the configuration file but the game showed no enabled field for it, so it is only partially verified. Portable share codes do not carry resolution, display mode or monitor choice.
- Share codes generated by 0.3.0 may include more settings than the earlier 0.3.0-beta release can import; codes created by earlier versions remain supported in 0.3.0.
- The [third-party inventory](third-party-notices/INDEX.json) records two remaining questions about the provenance of dependency license notices.

## Build from source

The tested development environment uses Node.js 24.22.3, Rust 1.100.0, the MSVC C++ build tools and WebView2.

```bash
npm ci
node scripts/verify-public-source.mjs
npm run desktop:build -- -- --locked
```

The Windows NSIS installer is generated under `src-tauri/target/release/bundle/nsis/`.

To run the development version:

```bash
npm run desktop:dev      # Dev Sandbox: isolated data, simulated Riot backend
npm run desktop:live     # Dev Live: real session/config, deliberate activation
npm run lab:fast         # unit tests + isolated validation lab
npm run lab:readiness    # release readiness checks (build, tests, notices)
```

Development builds have their own application identity and storage, separate from the release version. Dev Sandbox never reads or writes real VALORANT configuration or Riot account data; Dev Live keeps app data separate but uses the real game configuration and shares the operation lock with an installed release. The validation laboratory and its reports live under `scripts/lab.mjs` and `src-tauri/target/lab-reports/`. Use example data when developing or reproducing issues. The committed lockfiles help keep dependency versions consistent between builds.

| Directory | Purpose |
| --- | --- |
| `src/` | React interface, translations and profile interactions |
| `src-tauri/` | Rust backend, native commands and Windows installer |
| `third-party-notices/` | Dependency notices and license inventory |
| `assets/` | README images and project branding |

## FAQ

**Do I need a separate Ponkan account?**

No. Just use your existing Riot Client session when saving or applying profiles.

**Can I switch profiles while VALORANT is running?**

Close the game before applying a profile. You can reopen it when Ponkan finishes.

**Are share codes the same as a full backup?**

They serve different purposes. Codes are for sharing supported portable settings, while a full .pkn export is a local package that may include more information, including private settings.

**Is Ponkan approved by Riot?**

Not yet. The app uses undocumented services and cannot guarantee that using it will not result in account restrictions.

**Does it update automatically?**

Updates are manual. New versions will be available through GitHub Releases.

**Why does the installer warn about an older installation?**

Automatic migration from legacy profile storage is not supported yet. Keep your old data and backups until a migration path is available.

## Contributing & support

If something doesn't work as expected, open an issue through [GitHub Issues](https://github.com/rfpupo/ponkan/issues). It helps to include your Ponkan and Windows versions, what you expected to happen and how to reproduce the problem.

Please use example data in reports. Keep credentials, account identifiers, real .pkn files, cloud snapshots and private screenshots out of public issues.

Contributions are welcome. Keep changes focused, follow the existing interface design and use the separate development configuration. Contributions are licensed under MIT.

## Credits & license

Ponkan is distributed under the [MIT License](LICENSE). The backend integration is adapted from [ValoUtils v1.0.17](https://github.com/windowsedd/ValoUtils). The project uses React, Tauri, Radix UI, shadcn/ui, Lucide, Poppins and other open-source components. Item names and artwork shown in the Store are cached locally from [valorant-api.com](https://valorant-api.com), a community project not affiliated with Riot Games; the artwork remains the property of Riot Games and is used here for an unofficial, non-commercial fan interface. Development is directed by the project maintainer with AI assistance.

The [third-party acknowledgements](LICENSE-THIRD-PARTY.txt) and [notice inventory](third-party-notices/INDEX.json) contain the relevant credits and licensing information.

Ponkan isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
