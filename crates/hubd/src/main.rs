//! hubd: the Agent Hub server.
mod artcraft;
mod browser;
mod claude;
mod auth;
mod config;
mod connectors;
mod connectors_list;
mod files;
mod http;
mod hub;
mod jobs;
mod js;
mod login;
mod monitor;
mod proc;
mod projects;
mod runners;
mod skills;
mod steps;
mod types;
mod users;

use tokio::signal::unix::{signal, SignalKind};

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        return println!("hubd {}", env!("CARGO_PKG_VERSION"));
    }
    let c = config::cfg();
    users::init();
    hub::hub().start();
    let host = c.host.trim_matches(['[', ']']);
    let listener = match tokio::net::TcpListener::bind((host, c.port)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[agent-hub] cannot listen on {host}:{}: {e}", c.port);
            std::process::exit(1);
        }
    };
    println!("[agent-hub] listening on http://{host}:{}", c.port);
    let (mut term, mut int) = (signal(SignalKind::terminate()).expect("signals"), signal(SignalKind::interrupt()).expect("signals"));
    tokio::select! {
        r = async { axum::serve(listener, http::router()).await } => eprintln!("[agent-hub] server ended: {r:?}"),
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
    // live streams never end by themselves, so don't wait for open connections
    hub::hub().shutdown().await;
    std::process::exit(0);
}
