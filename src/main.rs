mod filter;
mod markov;
mod storage;

use std::sync::Arc;

use serenity::async_trait;
use serenity::builder::{
    CreateCommand, CreateInteractionResponse, CreateInteractionResponseMessage,
    EditInteractionResponse, GetMessages,
};
use serenity::model::application::Interaction;
use serenity::model::channel::Message;
use serenity::model::gateway::Ready;
use serenity::prelude::*;
use tokio::sync::Mutex;

use storage::GuildDataManager;

// this is the string of characters that seperates geos balls from being seperated (you dont get them obv)
const DISCORD_TOKEN: &str = "bottoken_placeholder";

const MARKOV_ORDER: usize = 2;
const MIN_WORDS_TO_LEARN: usize = 3;
const AUTOSAVE_INTERVAL_SECS: u64 = 300;
const HISTORY_FETCH_LIMIT: u8 = 20;

struct StorageKey;
impl TypeMapKey for StorageKey {
    type Value = Arc<Mutex<GuildDataManager>>;
}

struct Handler;

fn is_learnable(msg: &Message) -> bool {
    if msg.author.bot {
        return false;
    }
    if msg.guild_id.is_none() {
        return false;
    }
    if msg.content.starts_with('!') || msg.content.starts_with('/') {
        return false;
    }
    msg.content.split_whitespace().count() >= MIN_WORDS_TO_LEARN
}

fn seed_words_from_history(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .filter(|m| !m.author.bot && !m.content.starts_with('!') && !m.content.starts_with('/'))
        .flat_map(|m| m.content.split_whitespace())
        .filter(|w| !w.starts_with("<@") && !w.starts_with("http"))
        .map(|w| w.to_string())
        .collect()
}

#[async_trait]
impl EventHandler for Handler {
    async fn message(&self, ctx: Context, msg: Message) {
        if !is_learnable(&msg) {
            return;
        }
        let guild_id = msg.guild_id.expect("checked in is_learnable").get();

        let storage = {
            let data = ctx.data.read().await;
            data.get::<StorageKey>().expect("storage inserted at startup").clone()
        };
        let mut storage = storage.lock().await;
        storage.learn(guild_id, &msg.content);
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        let Interaction::Command(command) = interaction else {
            return;
        };
        if command.data.name != "geo" {
            return;
        }

        let Some(guild_id) = command.guild_id else {
            let _ = command
                .create_response(
                    &ctx.http,
                    CreateInteractionResponse::Message(
                        CreateInteractionResponseMessage::new()
                            .content("This command only works in a server.")
                            .ephemeral(true),
                    ),
                )
                .await;
            return;
        };

        // must respond within 3s, so defer first
        if let Err(e) = command.defer(&ctx.http).await {
            eprintln!("Failed to defer /geo response: {e}");
            return;
        }

        let history = command
            .channel_id
            .messages(&ctx.http, GetMessages::new().limit(HISTORY_FETCH_LIMIT))
            .await
            .unwrap_or_default();

        let seed_words = seed_words_from_history(&history);
        let seed_opt = if seed_words.is_empty() {
            None
        } else {
            Some(seed_words.as_slice())
        };

        let response_text = {
            let storage = {
                let data = ctx.data.read().await;
                data.get::<StorageKey>().expect("storage inserted at startup").clone()
            };
            let mut storage = storage.lock().await;
            let chain = storage.get_chain(guild_id.get());
            chain.generate(seed_opt, 40).unwrap_or_else(|| {
                "I haven't learned enough from this server yet — keep chatting and try again later!"
                    .to_string()
            })
        };

        if let Err(e) = command
            .edit_response(&ctx.http, EditInteractionResponse::new().content(response_text))
            .await
        {
            eprintln!("Failed to respond to /geo: {e}");
        }
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("Logged in as {}", ready.user.name);

        let command = CreateCommand::new("geo")
            .description("Make Geo speak based on this channel's recent conversation");

        // global = works in every server, can take up to an hour to first appear
        match serenity::model::application::Command::create_global_command(&ctx.http, command)
            .await
        {
            Ok(_) => println!("Registered /geo globally (may take up to an hour to appear)"),
            Err(e) => eprintln!("Failed to register global command: {e}"),
        }
    }
}

#[tokio::main]
async fn main() {
    if DISCORD_TOKEN == "PASTE_YOUR_BOT_TOKEN_HERE" {
        panic!("Set DISCORD_TOKEN at the top of src/main.rs before running the bot");
    }

    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;

    let storage = Arc::new(Mutex::new(GuildDataManager::new(MARKOV_ORDER)));

    let mut client = Client::builder(DISCORD_TOKEN, intents)
        .event_handler(Handler)
        .await
        .expect("Failed to create client");

    {
        let mut data = client.data.write().await;
        data.insert::<StorageKey>(storage.clone());
    }

    // autosave every few min
    let autosave_storage = storage.clone();
    tokio::spawn(async move {
        let mut interval =
            tokio::time::interval(tokio::time::Duration::from_secs(AUTOSAVE_INTERVAL_SECS));
        loop {
            interval.tick().await;
            autosave_storage.lock().await.save_all();
        }
    });

    // save on ctrl+c too
    let shutdown_storage = storage.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            println!("Shutting down, saving all guild data...");
            shutdown_storage.lock().await.save_all();
            std::process::exit(0);
        }
    });

    if let Err(e) = client.start().await {
        eprintln!("Client error: {e}");
    }
}
