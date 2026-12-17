use hub_tools::cli::Hub;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(Hub::from_env().run(&args).unwrap_or_else(|e| {
        eprintln!("agent-hub: {e:#}");
        1
    }));
}
