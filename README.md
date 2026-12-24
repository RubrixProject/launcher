<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/mark-dark.svg">
  <img src="docs/mark.svg" alt="Rubrix Launcher" height="66">
</picture>

# Rubrix Launcher

[![Verify](https://github.com/RubrixProject/launcher/actions/workflows/verify.yml/badge.svg)](https://github.com/RubrixProject/launcher/actions/workflows/verify.yml)

[Rubrix](https://github.com/RubrixProject/rubrix) · [Engine](https://github.com/RubrixProject/engine) · [Studio](https://github.com/RubrixProject/studio) · [Launcher](https://github.com/RubrixProject/launcher) · [SDK](https://github.com/RubrixProject/sdk) · [Contracts](https://github.com/RubrixProject/contracts) · [Games](https://github.com/RubrixProject/games)

Install a signed game, play offline or share a room from your own computer. Launcher manages the library and downloads. The independent operator command uses the same delivery library. Read [how installation and trust work](docs/design.md).

![Tideball installed in Rubrix Launcher](docs/library.png)

Choose the **Player** or **Complete** ZIP on the [release channel](https://github.com/RubrixProject/rubrix/releases). Tideball is included. For a server only, choose **Server**. Launcher builds against contracts and Engine tool libraries. The game runtime is installed separately from packages.

Source builds provide `target/debug/rubrix.exe --help` and the desktop executable. For a complete working runtime folder use `dev bundle` in the integrated checkout, or copy a matching trusted runtimes folder beside the programs.

## Install


Unpack the complete trusted player folder into a directory you control. Keep the **runtimes** folder beside **rubrix-launcher.exe**. No administrator access, account, Studio installation or development tools are needed. The preview executables are unsigned. Only run executables you trust.

## Play

1. Open **rubrix-launcher.exe**. Drop a .rbix file on it, choose **Add game**, or press Ctrl+O.
2. Check the title, release and signing key. An unfamiliar key can belong to anyone. Compare its fingerprint with the creator over another channel.
3. Choose **Install**, then **Play**. After installation you can move or discard the package. Play works offline. For Tideball, click to capture, move with WASD, press Shift to dash, Space to jump and E to kick.

Use **Update** to open another release. Releases can coexist. Each row says which one it plays. **Uninstall** removes a release and frees unused downloads. Settings can clear downloads and locally compiled code without removing installed games. A paused or interrupted download resumes when you reopen the same source. If storage fills, free space and retry.

## Play together

On the computer with the game, choose **Host**, set seats and rooms and choose **Start server**. Use **Join game** to play. Keep Launcher open. The server is independent of the host player's window. **Stop server** ends the room for everyone.

Friends need just the player folder. On the same private network they choose **Local network**, **Refresh**, **Inspect** and **Install and join**. Pick the same room. The host supplies missing signed game files. Rejoining reuses them. Discovery announcements have no verified identity. Use **Copy invitation** and share the complete link privately if discovery is blocked or identity matters. Paste it under **Local network**. A restarted server has a new link. Only host on a network you trust. Anyone who can reach the server can request the game and try to join. Share only games you have permission to redistribute.

Discovery uses UDP 41770. A session uses TCP for files and UDP for gameplay. Permit the trusted programs on your private network if your firewall requires it. On a PC with several adapters the automatic address can be wrong. Use the operator command with an explicit local address. No internet relay or automatic router configuration is included.

## Links and double-click

**Add game** accepts an HTTPS URL ending in .rbix or a slash for a static game folder. A website may use `rubrix://install/https://example.org/quay.rbix`. Choose **Inspect** to contact the address. Installation is always a separate choice. Prefer the folder form for incremental updates. Use direct links without a redirect, query string or sign-in.

The optional PowerShell script **File associations.ps1** registers .rbix and rubrix:// for the current Windows user. It refuses to replace existing registrations. Run it from the permanent installation folder, explicitly, if you want integration. Add `-WhatIf` to preview. Run Remove before moving the folder. Windows may ask which app to use. Registration is never automatic.

    & '.\File associations.ps1' Enable
    & '.\File associations.ps1' Remove

## Dedicated server

Operators can use just **rubrix.exe** with the trusted **runtimes** folder. No graphical launcher is required. Review the game before running it.

    .\rubrix inspect ".\Tideball-1.rbix"
    .\rubrix serve ".\Tideball-1.rbix" --yes --lan --port 42180 --rooms 2 --seats 8

The first command reports the signing key. The second installs the package, hosts it and prints a join link. Ctrl+C ends the server. With a fixed port allow that port for both TCP and UDP. Use `--bind YOUR-LAN-IP` instead of `--lan` to select one adapter, or omit both for loopback. `--quiet` disables discovery. `--bytes-per-second N` limits each file transfer. `rubrix host GAME-ID` reuses an installation. Use `rubrix list` for the full ID including release, `--data FOLDER` for a separate installation and `rubrix --help` for automation.

## Storage and trust

By default data lives under %LOCALAPPDATA%\Rubrix\Player. Keep this private. Never copy a downloaded cache there. Only install additional engine folders from a trusted runtime distributor. This build ships line 1, interface 0.4, network 0. A game cannot install its own engine. If a runtime is missing, restore the complete trusted folder. If a game fails verification, obtain an intact package from its creator.

Development builds use `dev bundle`. See [licensing](LICENSING.md).


## Build and test independently

From an empty directory with Git, Python 3.11+, [rustup](https://rustup.rs) and a C++ toolchain, run the commands below. On Windows use the Visual Studio C++ build tools and Windows SDK.

    git clone https://github.com/RubrixProject/launcher.git
    cd launcher
    python prepare.py --check

The helper fetches pinned source dependencies beside the clone and installs the pinned Rust 1.100.0 toolchain with the Wasm target. It refuses to overwrite an existing checkout. For subsequent changes run `cargo build --locked --workspace` and `cargo test --locked --workspace`. Use `--local NAME` to opt into a local dependency or follow the [integrated guide](https://github.com/RubrixProject/rubrix/blob/main/handbook/engineering/develop.md).

Windows 11 x64 is the tested system. Game interface 0.4 and v0 formats may change. [Status and limitations](STATUS.md) · [Contributing](https://github.com/RubrixProject/.github/blob/main/CONTRIBUTING.md) · [Private security reports](https://github.com/RubrixProject/.github/blob/main/SECURITY.md) · [Licensing including AGPL-3.0-only](LICENSING.md)
