// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd`: Friday Core's command line. For now it lists the AIs and models
//! on this machine; later it becomes the background daemon.

use friday_core::{
    agents, api, app_control, approvals, apps, autopilot, brain, briefing, caddy, completions,
    deploy, doctor, eval, forge, language, limits, models, paths, pipeline, placement, planner,
    remote, review, router, runner, server_info, shortcuts, spending, stats, status, study,
    summary, task_cli, tasks, training, vault,
};

const HELP: &str = "fridayd: Friday Core

USAGE:
  fridayd agents [--json]   AIs installed on this machine
  fridayd models [--json]   Models those AIs can use
  fridayd status [--json]   Every AI: installed, headless, limit used, cost
  fridayd task ...          add | list | show | cancel tasks (FRIDAY_DB overrides the store path)
  fridayd run [--on server] \"<request>\"  Pick the best AI, run it (here or on your server), print its output live
  fridayd forge \"<request>\" The full brief Friday would send for a request
  fridayd secret ...        set | list | delete secrets (values are never printed)
  fridayd approvals         What is waiting for you
  fridayd approve <task>    Let a waiting task continue
  fridayd reject <task>     Cancel a waiting task
  fridayd study on|off      Only approvals and failures notify you
  fridayd summary           Today's summary: done, failed, waiting, limits
  fridayd ask \"<message>\"   What the local Friday brain thinks you mean (needs Ollama)
  fridayd eval [file]       Score the Friday brain on ai/eval/phrases.jsonl
  fridayd serve [port] [--tailnet]  Local API on 127.0.0.1 (+ the Tailscale address with --tailnet)
  fridayd budget [set <$>]  Monthly budget for paid AI use
  fridayd plan [file] [--today]  Revision plan up to your exams (exams.txt)
  fridayd language [name]   Reply language: english or haryanvi (hinglish, hindi later)
  fridayd briefing          Morning briefing: overnight tasks, approvals, study, limits
  fridayd review [repo] [--ask]  Check changes not on main; --ask has a free or local AI review them
  fridayd export-training [dir] [--with-history]  MLX training files from ai/eval (+ your past requests, masked)
  fridayd app \"<request>\"  Open, start, stop or check one of your apps (apps.txt)
  fridayd server connect <url>  Link this Mac to the server (asks for its token, hidden)
  fridayd server status     Is the Friday server online: load, memory, disk, models, apps
  fridayd caddy [ip]        Caddyfile for your apps, bound to the Tailscale address
  fridayd deploy <name> <folder> --url http://host:port [--upstream 127.0.0.1:port] [--server host]
                            Copy a project to the server and start it (asks you first)
  fridayd doctor            Check Friday's setup and say what to fix
  fridayd audit [--task N] [--days N]  What Friday did, from the audit log
  fridayd shortcut ...      add | list | rename | remove short names for requests you repeat
  fridayd do <name>         Run a shortcut
  fridayd completions bash|zsh  Tab completion script
  fridayd focus [min|stop]  Study mode for a while (e.g. fridayd focus 25)
  fridayd paths [--size]    Where every Friday file lives, or how much space it takes
  fridayd stats [--week|--year]  Tasks done and failed, per AI, and money spent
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
        Some("run") => {
            let on_server = args.windows(2).any(|w| w[0] == "--on" && w[1] == "server");
            let request = args[1..]
                .iter()
                .filter(|a| *a != "--json" && *a != "--on" && *a != "server")
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let server = configured_server();
            if on_server && server.is_none() {
                eprintln!(
                    "No Friday server set up. Put its address in {} and its token in the vault: fridayd secret set friday-server",
                    remote::default_file().display()
                );
                std::process::exit(1);
            }
            if let Some(server) = server {
                let job = placement::Job {
                    needs_mac: false,
                    big: autopilot::is_big(&request),
                    private: pipeline::classify(&request).private,
                };
                let go_remote = on_server || {
                    let machines = placement::Machines {
                        server_online: server.online(),
                        server_is_yours: true,
                        mac_on_battery: false,
                        mac_running: 0,
                    };
                    let (place, why) = placement::decide(job, machines);
                    if place == placement::Place::Server {
                        println!("Sending to the Friday server: {why}.");
                    }
                    place == placement::Place::Server
                };
                if go_remote {
                    match server.run(
                        &request,
                        std::time::Duration::from_millis(500),
                        std::time::Duration::from_secs(30 * 60),
                        &mut |line| println!("{line}"),
                    ) {
                        Ok(r) if r.state == "done" => return,
                        Ok(r) => {
                            println!("Task {} on the server: {}", r.task_id, r.state);
                            std::process::exit(1);
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                }
            }
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let now = limits::now();
            let candidates: Vec<router::Candidate> =
                agents::detect(&agents::Environment::from_system())
                    .into_iter()
                    .map(|agent| router::Candidate {
                        limit: limits::for_agent(agent.id, &home, now),
                        agent,
                    })
                    .collect();
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let result = tasks::Store::open(&path)
                .map_err(|e| e.to_string())
                .and_then(|store| {
                    pipeline::run(
                        &store,
                        &request,
                        &candidates,
                        &pipeline::RunConfig {
                            tasks_root: home.clone(),
                            timeout: runner::DEFAULT_TIMEOUT,
                            secrets: vault::Vault::new(
                                vault::KeychainStore,
                                vault::default_names_file(),
                            )
                            .values(),
                            audit_dir: Some(friday_core::audit::default_dir()),
                            playbooks: forge::load_dir(&forge::default_dir()).0,
                        },
                        limits::now,
                        &mut |line| println!("{line}"),
                    )
                });
            match result {
                Ok(report) if report.state == tasks::State::Done => {}
                Ok(_) => std::process::exit(1),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("forge") => {
            let request = args[1..].join(" ");
            let (books, errors) = forge::load_dir(&forge::default_dir());
            for e in errors {
                eprintln!("skipped playbook {e}");
            }
            match forge::find(&books, &request) {
                Some(book) => print!("{}", forge::render(&forge::forge(book, &request))),
                None => println!("No playbook matches; the request goes to the agent as it is."),
            }
        }
        Some("secret") => {
            let v = vault::Vault::new(vault::KeychainStore, vault::default_names_file());
            let mut ask = || vault::read_hidden("Value (hidden): ");
            match vault::run_cli(&v, &args[1..], &mut ask) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{}", e.trim_end());
                    std::process::exit(1);
                }
            }
        }
        Some(cmd @ ("approvals" | "approve" | "reject")) => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let result = tasks::Store::open(&path)
                .map_err(|e| e.to_string())
                .and_then(|store| approvals::run_cli(&store, cmd, &args[1..], limits::now()));
            match result {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("study") => match study::run_cli(&study::default_flag(), &args[1..]) {
            Ok(text) => print!("{text}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Some("summary") => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let now = limits::now();
            let found = agents::detect(&agents::Environment::from_system());
            let limit_values: Vec<(&str, limits::Limit)> = found
                .iter()
                .map(|a| (a.name, limits::for_agent(a.id, &home, now)))
                .filter(|(_, l)| *l != limits::Limit::Unknown)
                .collect();
            let lines: Vec<summary::LimitLine> = limit_values
                .iter()
                .map(|(name, limit)| summary::LimitLine { name, limit })
                .collect();
            match tasks::Store::open(&path).and_then(|s| s.list()) {
                Ok(list) => print!("{}", summary::build(&list, &lines, now - 86_400, now)),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("ask") => {
            let message = args[1..].join(" ");
            let prompt = std::fs::read_to_string(brain::default_prompt_path()).unwrap_or_default();
            let model = std::env::var("FRIDAY_MODEL")
                .unwrap_or_else(|_| models::FRIDAY_BRAIN_DEFAULT.to_string());
            let b = brain::Brain::new(&model, prompt)
                .with_reply_language(language::read(&language::default_file()));
            match b.understand(&message) {
                Ok(intent) => println!(
                    "{}",
                    serde_json::to_string_pretty(&intent).expect("serialisable")
                ),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("eval") => {
            let path = args
                .get(1)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(eval::default_path);
            let phrases = match eval::load(&path) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let prompt = std::fs::read_to_string(brain::default_prompt_path()).unwrap_or_default();
            let model = std::env::var("FRIDAY_MODEL")
                .unwrap_or_else(|_| models::FRIDAY_BRAIN_DEFAULT.to_string());
            let b = brain::Brain::new(&model, prompt);
            // Skip cleanly when Ollama is not running.
            if let Err(brain::Error::Unreachable(e)) = b.understand("ping") {
                println!("Skipped: Ollama is not running on 127.0.0.1:11434 ({e}).");
                return;
            }
            print!(
                "{}",
                eval::run(&phrases, |t| b.understand(t)).report(&model)
            );
        }
        Some("serve") => {
            let tailnet = args.iter().any(|a| a == "--tailnet");
            let port = args[1..]
                .iter()
                .find_map(|p| p.parse().ok())
                .unwrap_or(api::DEFAULT_PORT);
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let token_file = api::default_token_file();
            let token = match api::load_or_create_token(&token_file) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let mut listeners = Vec::new();
            match api::bind(port) {
                Ok(l) => listeners.push(l),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            let mut extra_hosts = Vec::new();
            if tailnet {
                match api::tailscale_ipv4() {
                    Some(ip) => match api::bind_tailnet(ip, port) {
                        Ok(l) => {
                            listeners.push(l);
                            extra_hosts.push(ip.to_string());
                            // The machine's own name, for http://<name>:<port> over MagicDNS.
                            if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
                                extra_hosts.push(name.trim().to_ascii_lowercase());
                            }
                        }
                        Err(e) => eprintln!("Tailscale address: {e}"),
                    },
                    None => eprintln!("Tailscale is not connected; listening on 127.0.0.1 only."),
                }
            }
            for l in &listeners {
                if let Ok(addr) = l.local_addr() {
                    println!("Friday API on http://{addr}");
                }
            }
            println!("Token in {}", token_file.display());
            std::thread::scope(|s| {
                for listener in &listeners {
                    let (path, token, extra_hosts) = (&path, &token, &extra_hosts);
                    s.spawn(move || match tasks::Store::open(path) {
                        Ok(store) => {
                            let status = || serde_json::json!(status::collect_system());
                            let start = |id: i64| start_on_this_machine(path.clone(), id);
                            let log = |id: i64, from: u64| read_task_log(id, from);
                            let server = collect_server_info;
                            let hooks = api::Hooks {
                                status: &status,
                                start: &start,
                                log: &log,
                                server: &server,
                            };
                            api::serve(
                                listener,
                                &store,
                                token,
                                extra_hosts,
                                &hooks,
                                &limits::now,
                                None,
                            );
                        }
                        Err(e) => eprintln!("{e}"),
                    });
                }
            });
        }
        Some("budget") => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let result = tasks::Store::open(&path)
                .map_err(|e| e.to_string())
                .and_then(|store| {
                    spending::run_cli(
                        &store,
                        &spending::default_budget_file(),
                        &args[1..],
                        limits::now(),
                    )
                });
            match result {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("plan") => {
            let today = args.iter().any(|a| a == "--today");
            let file = args[1..]
                .iter()
                .find(|a| !a.starts_with("--"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(planner::default_file);
            match planner::run_cli_with(&file, limits::now(), today) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("language") => match language::run_cli(&language::default_file(), &args[1..]) {
            Ok(text) => print!("{text}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Some("briefing") => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let now = limits::now();
            let found = agents::detect(&agents::Environment::from_system());
            let limit_values: Vec<(&str, limits::Limit)> = found
                .iter()
                .map(|a| (a.name, limits::for_agent(a.id, &home, now)))
                .filter(|(_, l)| *l != limits::Limit::Unknown)
                .collect();
            let lines: Vec<summary::LimitLine> = limit_values
                .iter()
                .map(|(name, limit)| summary::LimitLine { name, limit })
                .collect();
            let exam_text = std::fs::read_to_string(planner::default_file()).unwrap_or_default();
            let (exams, _) = planner::parse(&exam_text);
            match tasks::Store::open(&path).and_then(|s| s.list()) {
                Ok(list) => print!("{}", briefing::build(&list, &lines, &exams, now)),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("review") => {
            let ask = args.iter().any(|a| a == "--ask");
            let repo = args[1..]
                .iter()
                .find(|a| !a.starts_with("--"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let d = review::diff(&repo, "origin/main").or_else(|_| review::diff(&repo, "main"));
            let d = match d {
                Ok(d) if d.trim().is_empty() => {
                    println!("No changes compared with main.");
                    return;
                }
                Ok(d) => d,
                Err(e) => {
                    eprintln!("git diff failed: {e}");
                    std::process::exit(1);
                }
            };
            let findings = review::quick_checks(&d);
            print!("{}", review::render(&findings));
            if ask {
                let home = std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_default();
                let now = limits::now();
                // Reviews use free or local AIs only, to save your paid limits.
                let candidates: Vec<router::Candidate> =
                    agents::detect(&agents::Environment::from_system())
                        .into_iter()
                        .filter(|a| a.cost != agents::Cost::Plan)
                        .map(|agent| router::Candidate {
                            limit: limits::for_agent(agent.id, &home, now),
                            agent,
                        })
                        .collect();
                let path = std::env::var_os("FRIDAY_DB")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(tasks::default_db_path);
                let result = tasks::Store::open(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|store| {
                        pipeline::run(
                            &store,
                            &review::request(&d, &findings),
                            &candidates,
                            &pipeline::RunConfig {
                                tasks_root: home.clone(),
                                timeout: runner::DEFAULT_TIMEOUT,
                                secrets: vault::Vault::new(
                                    vault::KeychainStore,
                                    vault::default_names_file(),
                                )
                                .values(),
                                audit_dir: Some(friday_core::audit::default_dir()),
                                // A review request is sent as written, never reshaped by a playbook.
                                playbooks: vec![],
                            },
                            limits::now,
                            &mut |line| println!("{line}"),
                        )
                    });
                if let Err(e) = result {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("export-training") => {
            let out = args[1..]
                .iter()
                .find(|a| !a.starts_with("--"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/training/data")
                });
            let phrases = std::fs::read_to_string(eval::default_path()).unwrap_or_default();
            let system = std::fs::read_to_string(brain::default_prompt_path()).unwrap_or_default();
            let history: Option<Vec<String>> =
                args.iter().any(|a| a == "--with-history").then(|| {
                    let path = std::env::var_os("FRIDAY_DB")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(tasks::default_db_path);
                    tasks::Store::open(&path)
                        .and_then(|s| s.list())
                        .map(|list| list.into_iter().map(|t| t.request).collect())
                        .unwrap_or_default()
                });
            let secrets =
                vault::Vault::new(vault::KeychainStore, vault::default_names_file()).values();
            match training::export(&phrases, &system, history.as_deref(), &secrets, &out) {
                Ok(c) => println!(
                    "Wrote {} train, {} valid, {} test{} to {}",
                    c.train,
                    c.valid,
                    c.test,
                    if history.is_some() {
                        format!(", {} unlabelled", c.unlabelled)
                    } else {
                        String::new()
                    },
                    out.display()
                ),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("app") => {
            let request = args[1..].join(" ");
            let text = std::fs::read_to_string(apps::default_file()).unwrap_or_default();
            let (list, errors) = apps::parse(&text);
            for e in &errors {
                eprintln!("apps.txt {e}");
            }
            let Some((app, action)) = apps::parse_request(&list, &request) else {
                eprintln!(
                    "No app matches \"{request}\". Your apps: {}",
                    list.iter()
                        .map(|a| a.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                std::process::exit(1);
            };
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let check = |url: &str| app_control::is_up(url, std::time::Duration::from_secs(3));
            let result =
                app_control::perform(app, action, &app_control::default_apps_dir(&home), &check);
            let _ = friday_core::audit::AuditLog::new(friday_core::audit::default_dir(), vec![])
                .record(friday_core::audit::Entry {
                    ts: limits::now(),
                    task_id: None,
                    actor: "you".into(),
                    action: format!("app_{action:?}").to_lowercase(),
                    detail: match &result {
                        Ok(m) => m.clone(),
                        Err(e) => format!("failed: {e}"),
                    },
                });
            match result {
                Ok(msg) => println!("{msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("server") if args.get(1).map(String::as_str) == Some("connect") => {
            let Some(url) = args.get(2) else {
                eprintln!("USAGE: fridayd server connect http://<server tailscale address>:7341");
                std::process::exit(1);
            };
            let token = vault::read_hidden(
                "Server token (from ~/.local/share/friday/api-token on the server, hidden): ",
            )
            .unwrap_or_default();
            let v = vault::Vault::new(vault::KeychainStore, vault::default_names_file());
            match remote::connect(url, &token, &remote::default_file(), &v) {
                Ok(msg) => println!("{msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("server") if args.get(1).map(String::as_str) == Some("status") => {
            let Some(server) = configured_server() else {
                eprintln!(
                    "No Friday server set up. Put its address in {} and its token in the vault: fridayd secret set friday-server",
                    remote::default_file().display()
                );
                std::process::exit(1);
            };
            let address = format!("{}:{}", server.host, server.port);
            let info = server.info().ok();
            print!("{}", server_info::render(&address, info.as_ref()));
            if info.is_none() {
                std::process::exit(1);
            }
        }
        Some("caddy") => {
            let ip = args
                .get(1)
                .and_then(|a| a.parse().ok())
                .or_else(api::tailscale_ipv4);
            let Some(ip) = ip else {
                eprintln!("Tailscale is not connected; pass the address: fridayd caddy 100.x.y.z");
                std::process::exit(1);
            };
            let text = std::fs::read_to_string(apps::default_file()).unwrap_or_default();
            let (list, errors) = apps::parse(&text);
            for e in &errors {
                eprintln!("apps.txt {e}");
            }
            match caddy::generate(&list, ip) {
                Ok((file, skipped)) => {
                    print!("{file}");
                    if !skipped.is_empty() {
                        eprintln!(
                            "Not behind Caddy (no upstream in apps.txt): {}",
                            skipped.join(", ")
                        );
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("deploy") => {
            let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
            let positional: Vec<&String> = args[1..]
                .iter()
                .enumerate()
                .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[*i].starts_with("--")))
                .map(|(_, a)| a)
                .collect();
            let (Some(name), Some(folder), Some(url)) =
                (positional.first(), positional.get(1), flag("--url"))
            else {
                eprintln!(
                    "USAGE: fridayd deploy <name> <folder> --url http://host:port [--upstream 127.0.0.1:port] [--server host]"
                );
                std::process::exit(1);
            };
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let target = match flag("--server") {
                Some(host) => deploy::Target::Ssh(host),
                None => deploy::Target::Local(home.join("apps")),
            };
            let plan = match deploy::Plan::new(
                name,
                std::path::PathBuf::from(folder.as_str()),
                &url,
                flag("--upstream"),
                target,
            ) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let mut approve = |question: &str| {
                println!("{question}");
                print!("Type yes to deploy: ");
                use std::io::Write;
                let _ = std::io::stdout().flush();
                let mut answer = String::new();
                let _ = std::io::stdin().read_line(&mut answer);
                answer.trim().eq_ignore_ascii_case("yes")
            };
            let run = |cmd: &str| -> Result<(), String> {
                let ok = std::process::Command::new("sh")
                    .args(["-c", cmd])
                    .status()
                    .map_err(|e| e.to_string())?
                    .success();
                if ok {
                    Ok(())
                } else {
                    Err(format!("this step failed: {cmd}"))
                }
            };
            let is_up = |u: &str| app_control::is_up(u, std::time::Duration::from_secs(3));
            let result = deploy::deploy(&plan, &apps::default_file(), &mut approve, &run, &is_up);
            let _ = friday_core::audit::AuditLog::new(friday_core::audit::default_dir(), vec![])
                .record(friday_core::audit::Entry {
                    ts: limits::now(),
                    task_id: None,
                    actor: "you".into(),
                    action: "deploy".into(),
                    detail: match &result {
                        Ok(m) => m.clone(),
                        Err(e) => format!("failed: {e}"),
                    },
                });
            match result {
                Ok(msg) => println!("{msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("doctor") => {
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let (books, book_errors) = forge::load_dir(&forge::default_dir());
            let apps_text = std::fs::read_to_string(apps::default_file()).unwrap_or_default();
            let (app_list, app_errors) = apps::parse(&apps_text);
            let exam_text = std::fs::read_to_string(planner::default_file()).unwrap_or_default();
            let (exam_list, exam_errors) = planner::parse(&exam_text);
            let facts = doctor::Facts {
                store: Some(
                    tasks::Store::open(&path)
                        .and_then(|s| s.list())
                        .map(|l| l.len())
                        .map_err(|e| e.to_string()),
                ),
                playbooks: (books.len(), book_errors),
                apps: (app_list.len(), app_errors),
                exams: (exam_list.len(), exam_errors),
                agents: agents::detect(&agents::Environment::from_system())
                    .into_iter()
                    .filter(|a| a.headless)
                    .map(|a| a.name.to_string())
                    .collect(),
                ollama_up: std::net::TcpStream::connect_timeout(
                    &([127, 0, 0, 1], brain::OLLAMA_PORT).into(),
                    std::time::Duration::from_millis(500),
                )
                .is_ok(),
                server: configured_server().map(|s| (format!("{}:{}", s.host, s.port), s.online())),
            };
            let checks = doctor::run(&facts);
            print!("{}", doctor::render(&checks));
            if checks.iter().any(|c| c.level == doctor::Level::Fail) {
                std::process::exit(1);
            }
        }
        Some("audit") => match friday_core::audit::parse_args(&args[1..]) {
            Ok(f) => {
                let log =
                    friday_core::audit::AuditLog::new(friday_core::audit::default_dir(), vec![]);
                let entries = log.read_all();
                print!(
                    "{}",
                    friday_core::audit::render(&friday_core::audit::filter(
                        &entries,
                        f,
                        limits::now()
                    ))
                );
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Some("shortcut") => match shortcuts::run_cli(&shortcuts::default_file(), &args[1..]) {
            Ok(text) => print!("{text}"),
            Err(e) => {
                eprintln!("{}", e.trim_end());
                std::process::exit(1);
            }
        },
        Some("do") => {
            let name = args.get(1).map(String::as_str).unwrap_or("");
            let Some(request) = shortcuts::get(&shortcuts::default_file(), name) else {
                eprintln!("No shortcut called \"{name}\". See: fridayd shortcut list");
                std::process::exit(1);
            };
            println!("{name}: {request}");
            let status = std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .arg("run")
                    .arg(&request)
                    .status()
            });
            match status {
                Ok(s) => std::process::exit(s.code().unwrap_or(1)),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("completions") => match args.get(1).map(String::as_str) {
            Some("bash") => print!("{}", completions::bash()),
            Some("zsh") => print!("{}", completions::zsh()),
            _ => {
                eprintln!("USAGE: fridayd completions bash|zsh");
                std::process::exit(1);
            }
        },
        Some("focus") => {
            match study::run_focus_cli(&study::default_flag(), &args[1..], limits::now()) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("paths") => {
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            let items = paths::all(&home);
            if args.iter().any(|a| a == "--size") {
                print!("{}", paths::render_sizes(&items));
            } else {
                print!("{}", paths::render(&items));
            }
        }
        Some("stats") => {
            let (period, label) = if args.iter().any(|a| a == "--year") {
                (stats::Period::Year, "this year")
            } else if args.iter().any(|a| a == "--week") {
                (stats::Period::Week, "this week")
            } else {
                (stats::Period::Month, "this month")
            };
            let path = std::env::var_os("FRIDAY_DB")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(tasks::default_db_path);
            let now = limits::now();
            let since = stats::period_start(period, now);
            let result = tasks::Store::open(&path).and_then(|store| {
                let list = store.list()?;
                let spent = spending::Ledger::new(&store)?.total_since(since)?;
                Ok(stats::render(&stats::compute(&list, spent, since), label))
            });
            match result {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("version") => println!("fridayd {}", env!("CARGO_PKG_VERSION")),
        _ => print!("{HELP}"),
    }
}

/// The Friday server from `server.txt` and `vault:friday-server`, if set up.
fn configured_server() -> Option<remote::Server> {
    let url = std::env::var("FRIDAY_SERVER")
        .ok()
        .or_else(|| std::fs::read_to_string(remote::default_file()).ok())?;
    let (host, port) = remote::parse_url(&url)?;
    let token = std::env::var("FRIDAY_SERVER_TOKEN").ok().or_else(|| {
        vault::Vault::new(vault::KeychainStore, vault::default_names_file())
            .get("friday-server")
            .ok()
    })?;
    Some(remote::Server { host, port, token })
}

/// Starts a queued task on this machine in the background (server side).
fn start_on_this_machine(db: std::path::PathBuf, id: i64) -> Result<(), String> {
    // Before answering: set up the folder so the client reads only this run's log.
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    pipeline::prepare_task_dir(&home, id, limits::now())?;
    std::thread::spawn(move || {
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let now = limits::now();
        let candidates: Vec<router::Candidate> =
            agents::detect(&agents::Environment::from_system())
                .into_iter()
                .map(|agent| router::Candidate {
                    limit: limits::for_agent(agent.id, &home, now),
                    agent,
                })
                .collect();
        let result = tasks::Store::open(&db)
            .map_err(|e| e.to_string())
            .and_then(|store| {
                let task = store.get(id).map_err(|e| e.to_string())?;
                pipeline::run_existing(
                    &store,
                    task,
                    &candidates,
                    &pipeline::RunConfig {
                        tasks_root: home.clone(),
                        timeout: runner::DEFAULT_TIMEOUT,
                        secrets: vault::Vault::new(
                            vault::KeychainStore,
                            vault::default_names_file(),
                        )
                        .values(),
                        audit_dir: Some(friday_core::audit::default_dir()),
                        playbooks: forge::load_dir(&forge::default_dir()).0,
                    },
                    limits::now,
                    &mut |_| {},
                )
            });
        if let Err(e) = result {
            eprintln!("task {id}: {e}");
        }
    });
    Ok(())
}

/// A task's `task.log` from byte `from` (server side, for `GET /tasks/<id>/log`).
fn read_task_log(id: i64, from: u64) -> Option<(String, u64)> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    let bytes = std::fs::read(runner::task_dir(&home, id).join(runner::LOG_FILE)).ok()?;
    let from = (from as usize).min(bytes.len());
    // Never split a UTF-8 character: back off to a character boundary.
    let mut end = bytes.len();
    while end > from && std::str::from_utf8(&bytes[from..end]).is_err() {
        end -= 1;
    }
    let text = String::from_utf8_lossy(&bytes[from..end]).into_owned();
    Some((friday_core::redact::redact(&text, &[]), end as u64))
}

/// Server side of `GET /server`: load, memory, disk, Ollama models, apps.
fn collect_server_info() -> serde_json::Value {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let found = agents::detect(&agents::Environment::from_system());
    let models: Vec<String> = models::discover(&found)
        .into_iter()
        .filter(|m| m.agent == "ollama")
        .map(|m| m.name)
        .collect();
    let text = std::fs::read_to_string(apps::default_file()).unwrap_or_default();
    let (list, _) = apps::parse(&text);
    let apps_up = list
        .iter()
        .map(|a| {
            let up = app_control::is_up(&a.url, std::time::Duration::from_secs(2));
            (a.name.clone(), up)
        })
        .collect();
    server_info::collect(&home, models, apps_up)
}
