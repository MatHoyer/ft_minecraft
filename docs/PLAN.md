# Plan

Goal: a game that is nice to play with friends. It started from the ft_minecraft
subject, which is done and no longer limits anything: what plays best wins.

## Decisions

| Topic | Choice | Why |
|---|---|---|
| Graphics | `wgpu` (WebGPU) | Metal, Vulkan and DX12 from one codebase |
| World generation | On the server, chunks sent to clients | Like Minecraft: the seed stays secret, one source of truth |
| Authority | Client asks, server decides | The server checks block, distance, speed and inventory |
| Solo | Local server inside the game | Same rules and same code as multiplayer |
| Positions | `f64`, drawn relative to the camera | `f32` is only precise to half a cube at 5 million |
| World size | 5 million cubes per axis | Strictest reading of "5,000,000 cubes on the XZ plane" |
| Chunk size | 32x32x32 cubes | Few enough to draw one by one, small enough to rebuild one quickly |
| Loading unit | Columns of 8 chunks, 256 blocks high | One mesh job, one message, one light height |
| Network | TCP, messages written by us | Order and delivery guaranteed |
| Saving | Seed + changed blocks + players | Everything else can be generated again |
| Rendering | Surfaces first, then light once per pixel | Shadows, occlusion and fog cost the same whatever is drawn |
| Shadows | 2 maps of 2048 pixels, 36 and 200 blocks around | Sharp close by, and the far ones hide in the fog |
| Sound | `cpal` plays, we make every sample | No audio files to ship |
| Terrain noise | Written by us | Libraries are forbidden for generation |

## Crates

Each one is created when a step first needs it.

- `world`: blocks, chunks, physics rules. Shared.
- `worldgen`: terrain, biomes, caves. Server only.
- `protocol`: messages between client and server.
- `server`: decides everything. No window, no GPU.
- `client`: window, rendering, input, sound.

## Roadmap

Part 1, the ft_vox base:

1. [x] Window, textured cube, camera
2. [x] Chunks: store cubes, draw only visible faces
3. [x] Generated terrain, background loading, frustum culling, 260-cube view
4. [x] Caves, sky, start in fullscreen, on-screen stats

Part 2, the game:

5. [x] Physics, walking, swimming, breaking and placing blocks, saving
6. [x] Server and multiplayer (4+ players)
7. [x] Biomes, rivers, trees, plants, ore clusters
8. [x] Directional light, shadows, SSAO, water, fog, clouds
9. [x] Monsters, animations, sound and biome music

Part 3, sharing it:

10. [x] Releases: start screen, game and server to download for Linux, macOS and Windows, Docker image of the server

Part 4, more to do in it:

11. [x] Tools, crafting, a real inventory, throwing things to friends
12. [ ] Bow and arrows
13. [ ] Flowing water
14. [ ] Growing plants, food
15. [ ] Villages
16. [ ] Online map
17. [ ] Nether

## Rules

- No crash, ever: errors are handled, not unwrapped.
- 25 FPS minimum at 1080p on a Radeon Pro 570. Test on weak hardware, not only a fast PC.
- Memory stays stable for hours, on both CPU and GPU.
