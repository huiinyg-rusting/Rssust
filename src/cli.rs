use crate::{config, request_rules};
use anyhow::{Context, Result, anyhow};
use tracing::info;

#[cfg(feature = "cookie")]
use crate::cookies::extract_cookies_to_json;
#[cfg(feature = "docs")]
use crate::doc::doc_generate;
#[cfg(feature = "cookie")]
use cookie_scoop::BrowserName;

/// Returns `true` only when the caller should start the HTTP server.
pub async fn handle_cli(args: &[String]) -> Result<bool> {
    let Some(command) = args.get(1).map(String::as_str) else {
        return Ok(true);
    };

    match command {
        "-h" | "--help" | "help" => print_usage(),
        "-V" | "--version" | "version" => print_version(),
        #[cfg(feature = "docs")]
        "docs" => generate_docs()?,
        #[cfg(feature = "cookie")]
        "cookie" | "cookies" => export_cookies(args.get(2).map(String::as_str)).await?,
        "disable" => update_disabled_routes(&args[2..], true)?,
        "enable" => update_disabled_routes(&args[2..], false)?,
        "switch_page_state" => toggle_status_route()?,
        "change_port" => change_port(args.get(2).map(String::as_str))?,
        "show_config" => print_config()?,
        "list" => print_routes(),
        unknown => {
            print_usage();
            return Err(anyhow!("Unknown subcommand: {unknown}"));
        }
    }

    Ok(false)
}

fn update_disabled_routes(routes: &[String], disable: bool) -> Result<()> {
    if routes.is_empty() {
        return Ok(());
    }

    for route in routes {
        if request_rules::ROUTES.contains(&route.as_str()) {
            info!("Found route: {}", route);
        }
    }

    config::update_and_save(|config| {
        if disable {
            let disabled = config
                .routes
                .get_or_insert_with(Default::default)
                .disabled
                .get_or_insert_with(Vec::new);
            for route in routes {
                if !disabled.contains(route) {
                    disabled.push(route.clone());
                }
            }
        } else if let Some(disabled) = config
            .routes
            .as_mut()
            .and_then(|routes| routes.disabled.as_mut())
        {
            disabled.retain(|disabled_route| !routes.contains(disabled_route));
        }
    })?;

    for route in routes {
        if disable {
            info!("Disabled route: {}", route);
        } else {
            info!("Enabled route: {}", route);
        }
    }
    Ok(())
}

fn toggle_status_route() -> Result<()> {
    config::update_and_save(|config| {
        let server = config.server.get_or_insert_with(Default::default);
        server.status_route = Some(!server.status_route.unwrap_or_default());
    })
    .context("Failed to toggle the status route")
}

fn change_port(port: Option<&str>) -> Result<()> {
    let port = port
        .ok_or_else(|| anyhow!("Please provide a port"))?
        .parse::<u16>()
        .context("Port must be a number between 0 and 65535")?;

    config::update_and_save(|config| {
        config.server.get_or_insert_with(Default::default).port = Some(port);
    })
    .with_context(|| format!("Failed to change server port to {port}"))?;

    info!("Changed server port to: {}", port);
    Ok(())
}

fn print_config() -> Result<()> {
    println!("{}", config::current_config_toml()?);
    Ok(())
}

fn print_routes() {
    for route in request_rules::ROUTES {
        let disabled = config::is_route_disabled(route);
        println!("Route: {route}, Disabled: {disabled}");
    }
}

#[cfg(feature = "docs")]
fn generate_docs() -> Result<()> {
    info!("Generating docs HTML");
    doc_generate().map_err(|error| anyhow!("Docs generation failed: {error}"))?;
    info!("DOCS:Done");
    Ok(())
}

#[cfg(feature = "cookie")]
async fn export_cookies(browser: Option<&str>) -> Result<()> {
    let browser = parse_browser(browser)?;
    info!("Exporting browser cookies");
    extract_cookies_to_json(browser)
        .await
        .context("Cookie export failed")?;
    info!("Cookies exported successfully");
    Ok(())
}

#[cfg(feature = "cookie")]
fn parse_browser(browser: Option<&str>) -> Result<BrowserName> {
    match browser {
        Some("firefox") => Ok(BrowserName::Firefox),
        Some("chrome" | "chromium" | "chromebeta") => Ok(BrowserName::Chrome),
        #[cfg(target_os = "macos")]
        Some("safari") => Ok(BrowserName::Safari),
        #[cfg(target_os = "windows")]
        Some("edge") => Ok(BrowserName::Edge),
        Some(name) => Err(anyhow!("Unsupported browser: {name}")),
        None => Err(anyhow!("Please specify a browser; see --help")),
    }
}

fn print_usage() {
    println!("Usage: rssust [COMMAND]");
    println!("  (no arguments)          start the RSS server");
    println!("  -h, --help               show this help");
    println!("  -V, --version            show build and dependency information");
    println!("  disable <ROUTE> [...]    disable one or more routes");
    println!("  enable <ROUTE> [...]     enable one or more routes");
    println!("  list                     list routes and their enabled state");
    println!("  show_config              print the current configuration");
    println!("  change_port <PORT>       change the configured TCP port");
    println!("  switch_page_state        toggle the /status route");
    #[cfg(feature = "docs")]
    println!("  docs                     generate documentation HTML");
    #[cfg(feature = "cookie")]
    println!("  cookie <BROWSER>         export browser cookies");
}

fn print_version() {
    println!("rssust {}", env!("CARGO_PKG_VERSION"));
    println!("Git revision: {}", env!("RSSUST_GIT_HASH"));
    println!("Target: {}", env!("RSSUST_BUILD_TARGET"));
    println!(
        "Platform: {} {}",
        env!("RSSUST_TARGET_OS"),
        env!("RSSUST_TARGET_ARCH")
    );
    println!("Build time (UTC): {}", env!("RSSUST_BUILD_TIME"));
    println!("Direct dependencies:");
    for dependency in env!("RSSUST_DIRECT_DEPENDENCIES").split(';') {
        if !dependency.is_empty() {
            println!("  {dependency}");
        }
    }
}
