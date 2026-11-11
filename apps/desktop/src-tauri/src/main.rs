mod commands;

use commands::DesktopState;

const DEFAULT_URL: &str = "http://127.0.0.1:8080";

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let Some(name) = args.next() else {
        println!("rcord-desktop: command-line bridge to the rcord REST API");
        println!("the Svelte interface lives in apps/desktop/ui (npm run dev)");
        println!("usage: rcord-desktop <command> [json-args]");
        println!("commands: {}", commands::COMMAND_NAMES.join(", "));
        return;
    };
    let raw_args = args.next().unwrap_or_else(|| "{}".to_string());
    let base_url = std::env::var("RCORD_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let state = DesktopState::new(&base_url, std::env::var("RCORD_TOKEN").ok());

    let outcome = match commands::parse(&name, &raw_args) {
        Ok(command) => commands::invoke(&state, command).await,
        Err(error) => Err(error),
    };
    match outcome {
        Ok(value) => println!("{value}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
