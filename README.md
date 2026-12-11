# open.mp Launcher

**Unofficial open.mp Launcher for Linux**

A desktop launcher for **open.mp**, designed specifically for Linux users. It allows you to browse servers, manage your favorites, view server and player information, and launch GTA: San Andreas with the open.mp client through Wine.

The project is built with **Tauri 2**, **Rust**, and **JavaScript**. Its lightweight interface does not rely on a heavy frontend framework.

> [!IMPORTANT]
> This is an unofficial project and is not affiliated with the open.mp team.

> [!NOTE]
> This project was originally created for personal use and is largely vibecoded. I decided to share it publicly so that others can explore, use, and contribute to it. It works well for my own setup, but your experience may vary. It was tested on Ryzen 9600 + Nvidia GPU (RTX 4070).

## Screenshots

| Server Browser | Favorites |
|:---:|:---:|
| ![Server Browser](screenshots/serverBrowser.png) | ![Favorites](screenshots/favs.png) |

## Features

- **Server browser** – retrieves the server list from the open.mp API.
- **Favorite servers** – save your favorite servers for quick access.
- **Server status** – check availability, player count, maximum slots, and ping.
- **Server details** – view server information and the current player list.
- **Filtering and sorting** – search servers by name, language, and other available criteria.
- **Server information** – view details such as game mode, language, and password protection.
- **Wine configuration** – select the Wine executable, game directory, and WINEPREFIX.
- **Environment variables** – customize Wine and DXVK parameters.
- **Automatic client setup** – downloads `omp-client.dll` during the initial configuration.
- **Persistent settings** – application settings, favorites, nicknames, and passwords are stored locally.
- **Application logs** – view and clear logs directly from the launcher.
- **Polish and English interface** – switch the application language.

## Technologies

| Technology | Purpose |
|---|---|
| [Tauri 2](https://tauri.app/) | Desktop application framework |
| [Rust](https://www.rust-lang.org/) | Backend and system integration |
| [JavaScript](https://developer.mozilla.org/en-US/docs/Web/JavaScript) | Frontend logic |
| HTML / CSS | User interface |
| [Wine](https://www.winehq.org/) | Running the game on Linux |
| [DXVK](https://github.com/doitsujin/dxvk) | Direct3D-to-Vulkan translation |
| [open.mp](https://open.mp/) | Multiplayer platform and server API |

## Requirements

The project is designed for Linux systems, particularly Arch Linux-based distributions such as CachyOS.

### System dependencies

```bash
sudo pacman -S --needed \
  webkit2gtk-4.1 \
  base-devel \
  curl \
  wget \
  file \
  openssl \
  appmenu-gtk-module \
  libappindicator-gtk3 \
  librsvg
```

### Development tools

- [Node.js](https://nodejs.org/) and npm
- [Rust](https://www.rust-lang.org/tools/install) and Cargo (rustup installation recommended)
- Wine – required to run GTA: San Andreas
- DXVK – recommended for configurations using Direct3D-to-Vulkan translation

## Installation and Development

Clone the repository:

```bash
git clone <REPOSITORY_URL>
cd omp-launcher
```

Install project dependencies:

```bash
npm install
```

Start the application in development mode:

```bash
npm run tauri dev
```

### Building the application

To create a production build:

```bash
npm run tauri build
```

The compiled application will be available in:

```text
src-tauri/target/release/
```

Installers and distribution packages, if configured in Tauri, will be available in:

```text
src-tauri/target/release/bundle/
```

For example, an AppImage package can be distributed as a portable application. Users can make it executable and launch it without performing a traditional installation.

### Application icons

To generate the application icon set from a PNG image:

```bash
npm run tauri icon path/to/icon.png
```

The generated files will be placed in `src-tauri/icons/`.

## First-time Setup

On the first launch, the application displays a setup wizard.

You will need to specify:

1. **Game directory** – the location of GTA: San Andreas containing `omp-launcher.exe`.
2. **Wine executable** – the path to the Wine executable you want to use.
3. **WINEPREFIX** – the directory containing the Wine environment used to run the game.
4. **Default nickname** – the player name used when connecting to servers.

After saving the configuration, the launcher downloads `omp-client.dll` and completes the initial setup.

> Using a separate WINEPREFIX dedicated to GTA: San Andreas and open.mp is recommended. This keeps the game's Wine configuration isolated from other applications.

## Wine and DXVK Configuration

The launcher allows you to customize selected runtime parameters.

Available settings include:

| Parameter | Description |
|---|---|
| `WINEFSYNC` | Enables the FSync synchronization mechanism |
| `WINEDEBUG` | Controls Wine diagnostic messages |
| `WINEDLLOVERRIDES` | Overrides DLL libraries |
| `DXVK_FRAME_RATE` | Limits the frame rate |
| `DXVK_HUD` | Displays DXVK diagnostic information |
| `extra_env` | Additional environment variables |

Custom environment variables can be entered using the following format:

```text
VARIABLE_NAME=VALUE
```

Each variable must be placed on a separate line.

## Application Data

Application settings and logs are stored locally in the user's configuration directory:

```text
~/.config/omp-launcher/
├── config.json
└── launcher.log
```

- `config.json` – application settings, favorite servers, and saved connection details.
- `launcher.log` – application logs used for troubleshooting and diagnostics.

Logs can also be viewed directly from the **Logs** tab.

## Troubleshooting

**The game does not launch**

- Check whether the selected Wine executable exists and has the required permissions.
- Verify the GTA: San Andreas game directory.
- Make sure the selected WINEPREFIX is valid.
- Check the application logs.

**Missing libraries or problems launching the game**

- Verify your Wine configuration.
- Make sure the open.mp client was downloaded correctly.
- If Wine reports missing fonts, you may need to install them using Winetricks.

**The server list is empty**

- Check your Internet connection.
- Verify that the open.mp API is available.
- Try refreshing the server list.

## Project Status

The project is under active development and may still contain unfinished features. Compatibility may vary depending on the Wine configuration, Linux distribution, and desktop environment.

Bug reports and feature suggestions are welcome.

## License

This project is licensed under the **GNU General Public License v3.0 (GPL-3.0)**.

You are free to:

- Use the application for personal or commercial purposes.
- Study and modify the source code.
- Create forks and derivative works.
- Distribute original or modified versions.
- Sell copies of the application or modified versions.

When distributing the application or modified versions, you must comply with the terms of the GPL-3.0 license. This includes providing access to the corresponding source code and preserving the recipients' rights under the license.

Any distributed derivative work based on this project must also be licensed under GPL-3.0.

See the [GNU General Public License v3.0](https://www.gnu.org/licenses/gpl-3.0.html) for the complete terms.

The license applies to this project's own code. Third-party dependencies and components remain subject to their respective licenses.