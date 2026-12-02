# Modhaven

Modhaven is a desktop launcher for discovering Minecraft: Java Edition modpacks from Modrinth and CurseForge, then organizing them as separate game instances. It is built with Tauri 2, TypeScript, and Rust.

> **Development status:** Modhaven is an early-stage project. Windows is the current build target. Microsoft sign-in and game launch are implemented, but Minecraft Services currently rejects the configured application registration until its client ID has been approved. See [Microsoft sign-in](#microsoft-sign-in).

## Features

- Search Modrinth and CurseForge together for modpacks, mods, resource packs, and shaders.
- View project details and provider pages inside the app; filter by Minecraft version and loader.
- Save favorites and compare modpacks.
- Install supported modpacks as separate Minecraft instances, or create a custom instance.
- Add, update, and remove compatible mods, resource packs, and shaders.
- Enable or disable individual mods without deleting their files.
- Check for newer versions of installed modpacks; updates are not applied automatically.
- Configure Java and memory separately for each instance.
- Start each instance in Minecraft's configured display mode, fullscreen, or a chosen window size.
- Optionally hide Modhaven while Minecraft is running; the window returns when the game closes.
- Track total play time separately for each instance.
- Configure global and per-instance pre-launch, post-exit, and wrapper commands, plus environment variables.
- Detect system memory and automatically choose a conservative Minecraft allocation, with a manual override.
- Use a pack author's `recommendedRam` value from CurseForge manifests or an explicitly stated RAM recommendation in the project description, subject to the system-memory limit.
- Import Modrinth `.mrpack` and CurseForge `.zip` packs, and export instances in either ecosystem's format.
- Scan for and reconnect a shared instance folder after reinstalling the app or when using Windows/Linux dual boot. App settings, login tokens, and managed Java runtimes stay in the current operating system's own configuration/data folders.
- Export and import Modhaven instance archives, including saves and configuration files.
- Rename instances, change their icons, and move the instance storage location.
- Sign in with a Microsoft account, check the account connection, and launch Minecraft.
- Upload a Java Edition skin with the Steve or Alex model, and equip or hide capes already owned by the account.
- Respect CurseForge file availability and third-party download restrictions; blocked files are not fetched through alternate sources.

Some provider features require API credentials configured by the user in **Settings**. CurseForge search and downloads require a CurseForge API key.

## Requirements

- Node.js and pnpm
- Rust and Cargo
- Tauri's native build prerequisites for your operating system

See the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for platform-specific setup. This repository has currently been built for Windows; macOS and Linux builds have not yet been verified.

## Develop

From the repository root:

```sh
pnpm install
pnpm tauri dev
```

To create a release build for the current operating system:

```sh
pnpm tauri build
```

Build output is written under `src-tauri/target/` and is intentionally excluded from Git.

## Microsoft sign-in

The launcher uses Microsoft's device-code sign-in flow, followed by Xbox Live, XSTS, and Minecraft Services authentication. Refresh tokens are stored in the operating system's credential store.

Minecraft Services currently returns `403 Forbidden: Invalid app registration` for the client ID used during development. A Microsoft app registration must be approved for Minecraft Services before it can complete sign-in and launch Minecraft. The approval request is at [aka.ms/mce-reviewappid](https://aka.ms/mce-reviewappid); Minecraft's support article is [here](https://help.minecraft.net/hc/en-us/articles/16254801392141).

Users must sign in with a Microsoft account that owns Minecraft: Java Edition. Modhaven does not bypass Microsoft authentication or Minecraft ownership checks.

## Third-party code

Modhaven's original code is provided under the MIT License; see [`LICENSE`](LICENSE). The vendored `mc-launcher-core` crate has its own MIT license in `src-tauri/vendor/mc-launcher-core/LICENSE`.
