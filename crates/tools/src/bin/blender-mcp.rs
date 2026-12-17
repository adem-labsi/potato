use hub_tools::{blender::Blender, mcp};

fn main() {
    mcp::serve(Blender::from_env(), std::io::stdin().lock(), std::io::stdout());
}
