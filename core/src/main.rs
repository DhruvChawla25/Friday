// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd`: Friday Core's command line. For now it lists the AIs and models
//! on this machine; later it becomes the background daemon.

use friday_core::{agents, limits, models, status, task_cli, tasks};

const HELP: &str = "fridayd: Friday Core

USAGE:
  fridayd agents [--json]   AIs installed on this machine
  fridayd models [--json]   Models those AIs can use
  fridayd status [--json]   Every AI: installed, headless, limit used, cost
  fridayd task ...          add | list | show | cancel tasks (FRIDAY_DB overrides the store path)
  fridayd version
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    match args.first().map(String::as_str) {
        Some("agents") => {
            let found = agents::detect(&agents::Environment::from_system());
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&found).expect("serialisable")
                );
            } else if found.is_empty() {
                println!("No AI agents found.");
            } else {
                for a in &found {
                    let how = if a.headless { "headless" } else { "app only" };
                    let at = a
                        .binary
                        .as_ref()
                        .or(a.app.as_ref())
                        .map(|p| p.display().to_string());
                    println!(
                        "{:<20} {:<9} {:?}  {}",
                        a.name,
                        how,
                        a.cost,
                        at.unwrap_or_default()
                    );
                }
            }
        }
        Some("models") => {
            let found = agents::detect(&agents::Environment::from_system());
            let list = models::discover(&found);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&list).expect("serialisable")
                );
            } else if list.is_empty() {
                println!(
                    "No models found. Install Ollama and run: ollama pull {}",
                    models::FRIDAY_BRAIN_DEFAULT
                );
            } else {
                for m in &list {
                    println!(
                        "{:<12} {:<45} {}",
                        m.agent,
                        m.name,
                        m.size.clone().unwrap_or_default()
                    );
                }
            }
        }
        Some("status") => {
            let rows = status::collect_system();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&rows).expect("serialisable")
                );
            } else {
                print!("{}", status::render(&rows));
            }
        }
        Some("task") => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let rest: Vec<String> = args[1..]
                .iter()
                .filter(|a| *a != "--json")
                .cloned()
                .collect();
            let result = tasks::Store::open(&path)
                .map_err(|e| e.to_string())
                .and_then(|store| task_cli::run(&store, &rest, json, limits::now()));
            match result {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{}", e.trim_end());
                    std::process::exit(1);
                }
            }
        }
        Some("version") => println!("fridayd {}", env!("CARGO_PKG_VERSION")),
        _ => print!("{HELP}"),
    }
}
