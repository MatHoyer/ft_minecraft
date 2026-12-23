# ft_minecraft

A Minecraft-like voxel game in Rust and WebGPU (`wgpu`), for the 42 curriculum.
Targets Linux, macOS and Windows. See [docs/PLAN.md](docs/PLAN.md) for the design and roadmap.

## Run

Install [Rust](https://rustup.rs), then:

```sh
cargo run --release
```

## Controls

| Input | Action |
|---|---|
| Click / Escape | Capture / release the mouse |
| Mouse | Look around |
| W A S D (by position: Z Q S D on AZERTY) | Move |
| Space | Jump, swim up, fly up |
| Left Shift | Dive, fly down |
| Left Ctrl | Sprint: 2x speed |
| F | Fly, 20x faster than walking |
| F3 | Show or hide the stats |
| F11 | Fullscreen on or off |

## Test

```sh
cargo test                        # no graphics card needed
cargo test -- --include-ignored   # also draws the world and checks the pixels
```
