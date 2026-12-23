//! What players say, and the commands of those who run the world.

use protocol::{INVENTORY_SLOTS, LONGEST_TEXT, MAX_HEALTH, Stack, ToClient};
use world::{Block, DAY_SECONDS, MORNING};

use super::Game;

const HELP: &str = "/mode creative or survival, /time day or night, /weather clear, rain or thunder, /give NAME COUNT, /fill NAME WIDTH HEIGHT DEPTH, /tp PLAYER";

impl Game {
    pub(super) fn say(&mut self, index: usize, text: &str) {
        let letters = text.chars().filter(|letter| (' '..='~').contains(letter));
        let text: String = letters.take(LONGEST_TEXT).collect();
        let text = text.trim();
        let player = &mut self.players[index];
        match text.strip_prefix('/') {
            _ if text.is_empty() => {}
            None => {
                let line = format!("<{}> {text}", player.name);
                self.tell_all(&line);
            }
            Some(_) if !player.is_operator => {
                player.answer("Only for those in the operators file of this world".into());
            }
            Some(command) => {
                let answer = self.obey(index, command).unwrap_or_else(|| HELP.into());
                self.players[index].answer(answer);
            }
        }
    }

    pub(super) fn tell_all(&mut self, line: &str) {
        log::info!("{line}");
        for player in &mut self.players {
            player.answer(line.into());
        }
    }

    /// What to answer. None when we don't understand.
    fn obey(&mut self, index: usize, command: &str) -> Option<String> {
        let (order, rest) = command.split_once(' ').unwrap_or((command, ""));
        let rest = rest.trim();
        let player = &mut self.players[index];
        match order {
            "mode" => {
                let creative = match rest {
                    "creative" => true,
                    "survival" => false,
                    _ => return None,
                };
                player.creative = creative;
                player.health = MAX_HEALTH;
                player.send(ToClient::Health { health: MAX_HEALTH });
                player.send(ToClient::Mode { creative });
                Some(format!("You are in {rest} mode"))
            }
            "time" => {
                self.time = match rest {
                    "day" => MORNING,
                    "night" => DAY_SECONDS * 0.7,
                    _ => return None,
                };
                let seconds = self.time;
                for player in &mut self.players {
                    player.send(ToClient::Time { seconds });
                }
                Some(format!("It is {rest}"))
            }
            "weather" => {
                let (rains, thunders) = match rest {
                    "clear" => (false, false),
                    "rain" => (true, false),
                    "thunder" => (true, true),
                    _ => return None,
                };
                self.set_weather(rains, thunders);
                Some(format!("The weather is now: {rest}"))
            }
            "give" => {
                let (name, count) = match rest.rsplit_once(' ') {
                    Some((name, count)) if count.parse::<u32>().is_ok() => {
                        (name, count.parse().ok()?)
                    }
                    _ => (rest, 1),
                };
                let Some(block) = find(name) else {
                    return Some(format!("There is no {name}"));
                };
                let most = block.most_in_slot() * INVENTORY_SLOTS as u32;
                let left = player.pockets.give(Stack::new(block, count.clamp(1, most)));
                player.send_inventory();
                self.throw(index, left);
                Some(format!("Here: {}", block.name()))
            }
            "fill" => Some(self.fill(index, rest)),
            "tp" => {
                let is_wanted = |name: &str| name.eq_ignore_ascii_case(rest);
                let friend = self.players.iter().find(|p| is_wanted(&p.name));
                let Some(position) = friend.map(|friend| friend.body.position) else {
                    return Some(format!("{rest} isn't here"));
                };
                self.players[index].teleport(position);
                Some(format!("You are with {rest}"))
            }
            _ => None,
        }
    }
}

/// Whatever the capitals and the spaces.
pub(super) fn find(name: &str) -> Option<Block> {
    let simple = |name: &str| name.replace([' ', '_'], "").to_lowercase();
    let is_named = |block: &Block| *block == block.base() && simple(&block.name()) == simple(name);
    let block = Block::ALL.into_iter().find(is_named)?;
    (block != Block::Air).then_some(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_found_by_name() {
        assert_eq!(find("oak log"), Some(Block::OakLog));
        assert_eq!(find("Stone_Slab"), Some(Block::StoneSlab));
        assert_eq!(find("DOOR"), Some(Block::Door));
        assert_eq!(find("air"), None);
        assert_eq!(find(""), None);
    }
}
