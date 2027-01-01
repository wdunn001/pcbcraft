//! `pcbcraft-cli mcp setup`: tells the AI assistants on this computer about PCBCraft.
//!
//! # Rules
//! - Reports one line for each assistant's file, and fails when one of them could not be changed.
//! - `--dry-run` writes nothing.
//!
//! # Dependencies
//! - crates/mcp/src/agent_setup.rs (`AgentSetup`)
use crate::{flag, option};
use pcbcraft_engine::user_config::ClientHomes;
use pcbcraft_mcp::agent_setup::{Action, AgentSetup, CLIENTS, Change};

/// The flags setup takes; anything else is a typing mistake, not something to skip.
const FLAGS: [&str; 3] = ["--client", "--dry-run", "--remove"];

/// Do what `args` (the words after `mcp setup`) say.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let only = option(args, "--client");
    let names = || CLIENTS.map(|(id, _)| id).join(", ");
    if flag(args, "--client") && !CLIENTS.iter().any(|(id, _)| Some(*id) == only) {
        return Err(format!("--client takes one of: {}", names()));
    }
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if !FLAGS.contains(&word.as_str()) {
            return Err(format!("mcp setup does not know {word}"));
        }
        if word == "--client" && words.next().map(String::as_str) != only {
            return Err("--client takes one assistant".into());
        }
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let setup =
        AgentSetup::new(ClientHomes::from_environment(), &exe).map_err(|e| e.to_string())?;
    let (dry_run, remove) = (flag(args, "--dry-run"), flag(args, "--remove"));
    let action = if remove {
        Action::Disconnect
    } else {
        Action::Connect
    };
    let found: Vec<_> = setup
        .clients()
        .into_iter()
        .filter(|c| only.is_none_or(|id| id == c.id))
        .collect();
    let mut failed = 0;
    for client in &found {
        match setup.apply(client, action, dry_run) {
            Ok(change) => {
                let file = client.file.display();
                println!("{}: {} ({file})", client.label, said(change, dry_run));
            }
            Err(e) => {
                failed += 1;
                eprintln!("{}: {e}", client.label);
            }
        }
    }
    if !remove && (found.is_empty() || failed > 0) {
        if found.is_empty() {
            println!("No assistant was found here (looked for: {}).", names());
        }
        println!(
            "To connect one by hand, add this to its settings:\n{}",
            setup.snippet()
        );
    }
    if failed > 0 {
        return Err(format!("{failed} not changed"));
    }
    Ok(())
}

fn said(change: Change, dry_run: bool) -> &'static str {
    match (change, dry_run) {
        (Change::Added, false) => "added pcbcraft",
        (Change::Added, true) => "would add pcbcraft",
        (Change::Updated, false) => "updated the path of pcbcraft",
        (Change::Updated, true) => "would update the path of pcbcraft",
        (Change::Removed, false) => "removed pcbcraft",
        (Change::Removed, true) => "would remove pcbcraft",
        (Change::Unchanged, _) => "already set up",
        (Change::Absent, _) => "nothing to remove",
        (Change::Custom, _) => "left as you have it, because the pcbcraft entry is your own",
    }
}
