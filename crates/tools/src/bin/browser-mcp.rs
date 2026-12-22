use hub_tools::browser_mcp::{serve, Hub};

fn main() {
    serve(Hub::from_env(), std::io::stdin().lock(), std::io::stdout());
}
