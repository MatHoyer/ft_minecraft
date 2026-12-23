# ft_minecraft

A Minecraft-like voxel game in Rust and WebGPU (`wgpu`), for the 42 curriculum.
Targets Linux, macOS and Windows. Downloads are for Linux and Windows for now: on macOS, build it. See [docs/PLAN.md](docs/PLAN.md) for the design and roadmap.

## Play

Download the game from the [releases](https://github.com/MatHoyer/ft_minecraft/releases) and open it.
Leave the server empty to play alone, or type the address of a friend's server.

To host, open the server, or use Docker:

```sh
docker run -d -p 4242:4242 -v ft_minecraft:/save ghcr.io/mathoyer/ft_minecraft-server
```

To choose who can join, put a password in a file named `password` in the folder of the world
(`save`, or the volume of Docker): letters, digits and signs, without spaces. Friends type it in the menu.
It works at once, without a restart. With Docker:

```sh
docker exec CONTAINER sh -c 'echo PASSWORD > /save/password'
```

It keeps strangers out, but nothing is encrypted on the way: don't use one that you use elsewhere.

Friends outside of your network need port 4242 (TCP) to be open on your router.

## Run from the sources

Install [Rust](https://rustup.rs) (and `libasound2-dev` on Debian or Ubuntu, for the sound), then:

```sh
cargo run --release -p client                      # menu
cargo run --release -p server                      # host, on port 4242
cargo run --release -p client -- 192.168.1.10 Bob  # join, as Bob
```

Playing alone saves the world in `save/` in the current folder if there is one, or else in
`~/.local/share/ft_minecraft` (Linux), `~/Library/Application Support/ft_minecraft` (macOS) or
`%APPDATA%\ft_minecraft` (Windows). The server uses `save/` in the current folder.
The server also takes a port, a folder and a seed: `server 4242 save 1234`.

Add another port to get a map of the explored land in a browser, with the players on it:
`server 4242 save 1234 8080`, then open `http://localhost:8080`. It has no password: anyone who
can reach that port sees where everyone is.

## Commands

When you play alone, they always work. On a server, they are for those whose names are in the
`operators` file of the folder of the world, one per line: add yours to host, and join once
before your friends: a name belongs to whoever first joins with it.

The game proves who you are with the `key` file next to its settings: take it along to another
computer, and don't share it. Every server you join sees it, and nothing is encrypted on the way.
If someone lost theirs, delete their name from the `keys` folder of the world. Leave that folder out
when you give the world to someone.

| Command | Action |
|---|---|
| `/mode creative`, `/mode survival` | Fly, break at once, never run out of blocks nor get hurt. Or not |
| `/time day`, `/time night` | Change the time |
| `/weather clear`, `/weather rain`, `/weather thunder` | Change the weather |
| `/give oak log 20` | Get something |
| `/fill tnt 5 3 5` | A box of blocks in front of you: width, height, depth. `/fill air 5 3 5` empties it |
| `/tp Bob` | Go where Bob is |

When you die, what you had stays there for 5 minutes.

## Controls

| Input | Action |
|---|---|
| Click | Start playing |
| Escape | Release the mouse, then menu, then quit |
| Left button | Break a block (hold), hit |
| Right button | Place the selected block |
| Wheel, 1 to 9 | Select a block |
| Mouse | Look around |
| W A S D (by position: Z Q S D on AZERTY) | Move |
| Space | Jump, swim up, fly up |
| Right button with a fishing rod | Throw the line. Again when the bobber dives: pull |
| Right button on a sign | Write on it. Enter: next line, Escape: done |
| Left Shift | Dive, fly down, get out of a boat, off a horse |
| Right button on a horse | Ride it. A wild one throws its riders until it trusts them, sooner with wheat or apples. With a saddle, move and jump as if on foot |
| Space in the air, with elytra on | Glide. Look down to go faster, up to climb. Right button with a firework rocket: go faster |
| Left Ctrl, or forward twice | Sprint |
| Space twice | Fly, in creative mode. Again to stop |
| F | Exchange what is in both hands |
| Right button (hold) with a shield, in either hand | Stop what comes from ahead |
| Right button with a tool in hand | Place or eat what is in the other hand |
| T, or / for a command | Talk to everyone |
| E | Inventory, with a crafting grid of 2 x 2. In creative mode, every block: left click takes many, right click one |
| Right button on a crafting table | Crafting grid of 3 x 3 |
| Right button on a door or a fence gate | Open or close it |
| Forward or space on a ladder | Climb. Left shift holds on to it |
| Right button on a bed | Come back there after dying. At night, once everyone does it, the sun rises |
| Right button on a chest | 27 more slots, shared with friends. Two side by side that face the same way have 54 |
| Right button on a furnace | Smelting: ore above, coal or wood below |
| In the inventory: left, right, shift + left | Move a stack, half or one of it, send it to the other side |
| Right button (hold) with food | Eat. With 9 legs of meat or more, wounds heal |
| Right button on grass or dirt, with a hoe | Make farmland, for seeds and carrots |
| Hold the right button with a bow, then release | Shoot an arrow |
| Right button with a bucket | Take water or lava, or pour it |
| Right button with a glass bottle | Take water, for potions |
| Right button on a brewing stand | Three bottles below, what goes in them above, blaze powder on the left. Nether wart first: it grows in fortresses |
| Right button (hold) with a potion | Drink it. Those with gunpowder are thrown |
| Right button on an anvil | Repair a tool with what it is made of, or put two of the same together |
| Right button on an enchanting table | Make the tool in hand better |
| Right button on a lever or a button | Send power through redstone |
| Right button on a beacon, over whole squares of iron, gold or diamond blocks | Choose how it helps everyone around, for an ingot or a gem |
| Right button on a repeater or a comparator | Make it wait longer, or switch between comparing and subtracting |
| Right button on a rail, with a minecart | Put it there. Right button to get in, W to push it where you look, left Shift to get out. Powered rails with redstone make it fast, and stop it without |
| Right button on a villager | Trade |
| Right button with an eye of ender | Throw it: it shows the way to a stronghold. Or put it in a portal frame |
| Right button with an end crystal | Put it on obsidian or bedrock. Four around the way out of the End bring the dragon back |
| Touch a gateway, or throw an ender pearl in it | Go to the outer islands of the End. Each dead dragon opens one |
| Right button with flint and steel | Light a fire, TNT, or a portal to the Nether in an obsidian frame |
| Right button with armor | Put it on |
| Right button with an ender pearl | Throw it, and land where it does |
| Right button on an animal, with its food | Two fed animals have a young one |
| Right button on a wolf | With bones, until it is yours: it follows you, and fights what hurts you or what you hit. Then it sits or gets up, eats meat to heal and to have young, and a dye colors its collar. Wolves live in forests of sequoias |
| Right button on a cat | With raw fish in hand, or it runs away, until it is yours. Then the same as a wolf, but it never fights: creepers run from it. Cats live in villages |
| Right button on a cow, with a bucket | Take milk. Drinking it ends all effects, good and bad |
| Right button with an egg | Throw it: one in 8 has a chick |
| Right button on a cake | Eat a slice, out of 7 |
| Right button on a sheep, with shears | Take its wool |
| Right button on a pumpkin, with shears | Carve it. On a T of 4 iron blocks, it wakes an iron golem up |
| Right button on a golem, with an iron ingot | Repair it |
| Q | Throw one of what you hold |
| Tab | Show who is connected |
| F3 | Show or hide the stats |
| F11 | Fullscreen on or off |

## Test

```sh
cargo test                        # no graphics card needed
cargo test -- --include-ignored   # also draws the world and checks the pixels
```

## Release

Open a pull request titled `chore(release): 1.2.3` that only writes `1.2.3` in `VERSION`. Merging it
builds everything, then tags the commit `1.2.3` and publishes (`.github/workflows/release.yml`).
