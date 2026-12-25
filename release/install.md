## Installing

| System | File | First start |
|---|---|---|
| Windows 10 or 11, 64-bit | `grand-petit-prix-windows.zip` | Windows does not know who made the game. Choose *More info*, then *Run anyway*. |
| macOS on Apple silicon | `grand-petit-prix-macos.zip` | Open the game once, and macOS refuses it. In *System Settings*, *Privacy & Security*, choose *Open Anyway*. Then accept access to the local network, which phones need. |
| Linux, 64-bit, from 2022 or later | `grand-petit-prix-linux.tar.gz` | Extract it and start `grand-petit-prix`. |

On Linux the sound goes through ALSA, whose library (`libasound2` on Debian and Ubuntu) must be installed. Desktop systems have it.

The game needs a graphics card with Vulkan, DirectX 12 or Metal. Never turn off a protection of the whole system for it.

Each file can be traced to the commit it was built from:

```sh
gh attestation verify grand-petit-prix-linux.tar.gz --repo Vianpyro/karting-game
```
