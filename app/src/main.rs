fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        #[cfg(not(target_os = "android"))]
        Some("update-desktop") => {
            let args: Vec<_> = std::env::args_os().skip(2).collect();
            if !(args.len() == 3 || (args.len() == 4 && args[3] == "--full")) {
                return Err("Usage: exomotion update-desktop KIND BASE OUTPUT [--full]".into());
            }
            exomotion_app::desktop_delta::stage(
                args[0].to_str().ok_or("Invalid kind")?,
                std::path::Path::new(&args[1]),
                std::path::Path::new(&args[2]),
                args.len() == 4,
            )
        }
        Some("mcp-stdio") => exomotion_app::server::run_stdio().map_err(Into::into),
        Some("help" | "--help" | "-h") => {
            println!("ExoMotion Motion Editor\n\nUsage:\n  cargo run                Launch the native editor with the local MCP API\n  cargo run -- mcp-stdio   Serve MCP over standard input and output\n  exomotion update-desktop KIND BASE OUTPUT [--full]   Stage a verified desktop update");
            Ok(())
        }
        Some(other) => {
            Err(format!("unknown command {other:?}; use `--help` to list commands").into())
        }
        None => exomotion_app::run_native(),
    }
}
