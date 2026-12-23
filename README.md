# Clo

A Roblox account manager for Windows. Early version (0.1).

- Launch many accounts, with a queue and automatic rejoin
- Saved private server links, groups and aliases
- Tile, shrink and minimize game windows
- FPS, graphics, CPU and memory settings for farming

Cookies are encrypted with your Windows login and stay on your PC. Never share a cookie or the `%APPDATA%\com.clover.manager` folder.

## Build

Needs Windows, Node.js, Rust and the Visual Studio C++ build tools.

```
npm install
npm run tauri build
```

The installer is written to `src-tauri/target/release/bundle/nsis`.

## CloverBridge (optional)

`hub/CloverBridge.lua` sends FPS and heartbeats to Clo from an executor. Using an executor breaks Roblox's rules and can get accounts banned.

## Credits

Some performance ideas come from [RoALT](https://github.com/inspectsoftware/RoALT) (MIT).

Not affiliated with Roblox.
