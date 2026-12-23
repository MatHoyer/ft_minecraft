# Plan

Goal: Minecraft in Rust, to play with friends: the same mechanics, up to the ender
dragon, but light, fast and with clean code. When something exists in Minecraft, it
works here the way it does there. Images and sounds are our own.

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

Part 4, survival:

11. [x] Tools, a real inventory, throwing things to friends
12. [x] Crafting grid, crafting table, shaped recipes, digging times
13. [x] Furnace, coal, ingots, light from torches
14. [x] Day and night, beds, chests, doors
15. [x] Animals, farming, food and hunger
16. [x] Bow, armor, fall damage, skeletons, spiders, endermen, loot
17. [x] Flowing water and lava, falling sand, buckets, obsidian, fire, TNT, drowning

Part 5, the way to the dragon:

18. [x] Nether: portal, fortress, blazes, ghasts, piglins
19. [x] Eyes of ender, stronghold, end portal
20. [x] The End: ender dragon, crystals, victory

Part 6, a richer world:

21. [x] Villages and trading
22. [x] Experience and enchanting
23. [x] Redstone, and slimes for sticky pistons
24. [x] Online map
25. [x] Slabs, stairs, fences, gates, ladders, torches on walls
26. [x] Chat, commands, creative mode, and things lost when dying
27. [x] Every block in creative mode, double chests
28. [x] Corners of stairs, levers, buttons and redstone torches on walls, fire that spreads
29. [x] Anvils
30. [x] The dragon again, and the outer islands of the End
31. [x] Potions, brewing stands, melons and nether wart
32. [x] Iron golems, and pumpkins
33. [x] A password for servers
34. [x] Cities of the End, elytra and firework rockets
35. [x] Shulkers, and their boxes
36. [x] Boats, for two
37. [x] Fishing
38. [x] Signs
39. [x] Dyes, and wool, beds and sheep of 16 colors
40. [x] Wolves, wild or tame
41. [x] Rails, powered or not, and minecarts
42. [x] Golden apples, milk, eggs and cakes
43. [x] Dungeons
44. [x] Carpets
45. [x] Abandoned mines, and cobwebs
46. [x] A second hand, and shields
47. [x] Horses
48. [x] Names that nobody can steal, and a menu that remembers the password
49. [x] Lava that lights fires
50. [x] Witches
51. [x] Cats
52. [x] Huts of witches
53. [x] Rain, snow and storms
54. [x] Hoppers
55. [x] Nether quartz, comparators and observers
56. [x] Repeaters that wait longer
57. [x] Detector rails
58. [x] Wither skeletons, and the wither
59. [x] Beacons
60. [x] Minecarts with a chest
61. [x] Layers of snow, and snowballs
62. [x] Golems of snow
63. [x] Blocks of emerald, lapis, redstone, coal and hay, quartz stairs
64. [x] Silverfish, and creepers that lightning charges
65. [x] Anvils that fall, wear out and give names
66. [x] Minecarts that push each other
67. [x] Endermen that carry blocks
68. [x] Cocoa on jungle trunks, cookies
69. [x] Names above players, name tags
70. [x] Repeaters that lock each other
71. [x] Hay that softens falls and heals horses
72. [x] Snowy forests, ice
73. [x] Strays, husks and cave spiders
74. [x] Glass panes, iron bars
75. [x] Trapdoors
76. [x] Stone walls, fences of nether brick, lanterns, chains
77. [x] Clay, bricks, and terracotta, concrete and glass of 16 colors
78. [x] Item frames and armor stands
79. [x] Compasses and clocks
80. [x] Knockback, fire, thorns, mending, and powers for fishing rods
81. [x] Maps of the land around, with friends on them
82. [x] Dispensers, droppers and note blocks
83. [x] Barrels, smokers, blast furnaces and campfires
84. [x] Fish, squids and the drowned
85. [x] Crossbows and tridents
86. [x] Monsters in armor, and small zombies
87. [x] Jukeboxes, discs and iron doors
88. [x] Enchanted books, and librarians who sell them
89. [x] Leads
90. [x] Pyramids, igloos and sunken ships
91. [x] Polar bears and foxes
92. [x] Stained glass panes
93. [x] Phantoms, and potions of slow falling
94. [x] Sweet berries for people and foxes, and thorns that hurt
95. [x] Bees, hives and honey
96. [x] Jungle temples, and armor for horses

## Rules

- No crash, ever: errors are handled, not unwrapped.
- 25 FPS minimum at 1080p on a Radeon Pro 570. Test on weak hardware, not only a fast PC.
- Memory stays stable for hours, on both CPU and GPU.
