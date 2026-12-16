//! A fake MCP server for Forge's tests (`forge_mcp::fake`): it serves the
//! tools the JSON file named by its one argument lists, on stdin and stdout.

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    let Some(config) = std::env::args_os().nth(1) else {
        eprintln!("usage: forge-fake-mcp <tools.json>");
        std::process::exit(2);
    };
    forge_mcp::fake::serve(
        tokio::io::stdin(),
        tokio::io::stdout(),
        std::path::Path::new(&config),
    )
    .await
}
