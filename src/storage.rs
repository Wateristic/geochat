use crate::markov::MarkovChain;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

pub struct GuildDataManager {
    order: usize,
    data_dir: PathBuf,
    cache: HashMap<u64, MarkovChain>,
    dirty: HashSet<u64>,
}

impl GuildDataManager {
    pub fn new(order: usize) -> Self {
        let data_dir = PathBuf::from("data");
        fs::create_dir_all(&data_dir).expect("failed to create data dir");
        Self {
            order,
            data_dir,
            cache: HashMap::new(),
            dirty: HashSet::new(),
        }
    }

    fn path(&self, guild_id: u64) -> PathBuf {
        self.data_dir.join(format!("{guild_id}.json"))
    }

    pub fn get_chain(&mut self, guild_id: u64) -> &mut MarkovChain {
        if !self.cache.contains_key(&guild_id) {
            let chain = self.load(guild_id);
            self.cache.insert(guild_id, chain);
        }
        self.cache.get_mut(&guild_id).expect("just inserted")
    }

    fn load(&self, guild_id: u64) -> MarkovChain {
        let path = self.path(guild_id);
        if let Ok(data) = fs::read_to_string(&path) {
            if let Ok(chain) = serde_json::from_str::<MarkovChain>(&data) {
                return chain;
            }
        }
        MarkovChain::new(self.order)
    }

    pub fn learn(&mut self, guild_id: u64, text: &str) {
        let chain = self.get_chain(guild_id);
        if chain.add_text(text) {
            self.dirty.insert(guild_id);
        }
    }

    pub fn save(&mut self, guild_id: u64) {
        if let Some(chain) = self.cache.get(&guild_id) {
            if let Ok(json) = serde_json::to_string(chain) {
                if let Err(e) = fs::write(self.path(guild_id), json) {
                    eprintln!("Failed to save guild {guild_id}: {e}");
                }
            }
            self.dirty.remove(&guild_id);
        }
    }

    pub fn save_all(&mut self) {
        let ids: Vec<u64> = self.dirty.iter().copied().collect();
        for id in ids {
            self.save(id);
        }
    }
}
