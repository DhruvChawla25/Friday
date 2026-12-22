// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Friday Core: the brain that runs outside the Mac app's sandbox.
//! See `docs/FRIDAY_AI_DESIGN.md` for the full design.

pub mod agent_prompt;
pub mod agents;
pub mod antigravity;
pub mod api;
pub mod appctl;
pub mod approvals;
pub mod apps;
pub mod audit;
pub mod autopilot;
pub mod brain;
pub mod briefing;
pub mod caddy;
pub mod deploy;
pub mod devices;
pub mod eval;
pub mod fallback;
pub mod forge;
pub mod habits;
pub mod http;
pub mod knowledge;
pub mod language;
pub mod limits;
pub mod link;
pub mod mac_actions;
pub mod memory;
pub mod models;
pub mod notify;
pub mod output;
pub mod pipeline;
pub mod placement;
pub mod planner;
pub mod queue;
pub mod redact;
pub mod remote;
pub mod review;
pub mod router;
pub mod runner;
pub mod second_opinion;
pub mod server_info;
pub mod spending;
pub mod status;
pub mod study;
pub mod summary;
pub mod task_cli;
pub mod tasks;
pub mod training;
pub mod units;
pub mod vault;
pub mod watch;
pub mod web;
