## Installing

| System | File | First start |
|---|---|---|
| Windows 10 or 11, 64-bit | `karting-windows.zip` | Windows does not know who made the game. Choose *More info*, then *Run anyway*. |
| macOS on Apple silicon | `karting-macos.zip` | Open the game once, and macOS refuses it. In *System Settings*, *Privacy & Security*, choose *Open Anyway*. Then accept access to the local network, which phones need. |
| Linux, 64-bit, from 2022 or later | `karting-linux.tar.gz` | Extract it and start `karting`. |

The game needs a graphics card with Vulkan, DirectX 12 or Metal. Never turn off a protection of the whole system for it.

Each file can be traced to the commit it was built from:

```sh
gh attestation verify karting-linux.tar.gz --repo Vianpyro/karting-game
```
