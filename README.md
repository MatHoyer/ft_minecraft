# ft_minecraft

A Minecraft-like voxel game in Rust and WebGPU (`wgpu`), for the 42 curriculum.
Targets Linux, macOS and Windows. See [docs/PLAN.md](docs/PLAN.md) for the design and roadmap.

## Run

Install [Rust](https://rustup.rs) (and `libasound2-dev` on Debian or Ubuntu, for the sound), then:

```sh
cargo run --release -p client                      # play alone
cargo run --release -p server                      # host, on port 4242
cargo run --release -p client -- 192.168.1.10 Bob  # join, as Bob
```

The world is saved in `save/`, in the current folder. Delete it to start a new one.
The server also takes a port, a folder and a seed: `server 4242 save 1234`.

## Controls

| Input | Action |
|---|---|
| Click | Start playing |
| Escape | Release the mouse, then quit |
| Left button | Break a block, hit |
| Right button | Place the selected block |
| Wheel, 1 to 9 | Select a block |
| Mouse | Look around |
| W A S D (by position: Z Q S D on AZERTY) | Move |
| Space | Jump, swim up, fly up |
| Left Shift | Dive, fly down |
| Left Ctrl | Sprint: 2x speed |
| F | Fly, 20x faster than walking |
| Tab | Show who is connected |
| F3 | Show or hide the stats |
| F11 | Fullscreen on or off |

## Test

```sh
cargo test                        # no graphics card needed
cargo test -- --include-ignored   # also draws the world and checks the pixels
```
