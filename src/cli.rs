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
        "docs" => handle_docs(args.get(2).map(String::as_str)).await?,
        "download-docs" => {
            #[cfg(feature = "docs-download")]
            {
                download_docs().await?;
            }
            #[cfg(not(feature = "docs-download"))]
            {
                return Err(anyhow!(
                    "This build does not support docs download (compiled without the `docs-download` feature)."
                ));
            }
        }
        #[cfg(feature = "cookie")]
        "cookie" | "cookies" => export_cookies(args.get(2).map(String::as_str)).await?,
        "disable" => update_disabled_routes(&args[2..], true)?,
        "enable" => update_disabled_routes(&args[2..], false)?,
        "switch_page_state" => toggle_status_route()?,
        "change_port" => change_port(args.get(2).map(String::as_str))?,
        "reload_config" | "reload-config" => reload_config()?,
        "clear_cache" | "clear-cache" => clear_cache()?,
        "check" => check_route(args.get(2).map(String::as_str)).await?,
        "show_config" => print_config()?,
        "config" => print_config()?,
        "print_config" => print_config()?,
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

async fn handle_docs(action: Option<&str>) -> Result<()> {
    match action {
        None | Some("generate") | Some("gen") => generate_docs(),
        Some("download") => {
            #[cfg(feature = "docs-download")]
            {
                download_docs().await
            }
            #[cfg(not(feature = "docs-download"))]
            {
                Err(anyhow!(
                    "This build does not support docs download (compiled without the `docs-download` feature)."
                ))
            }
        }
        Some(other) => Err(anyhow!(
            "Unknown docs action: {other} (expected: generate|download)"
        )),
    }
}

#[cfg(feature = "docs")]
fn generate_docs() -> Result<()> {
    info!("Generating docs HTML");
    doc_generate().map_err(|error| anyhow!("Docs generation failed: {error}"))?;
    info!("DOCS:Done");
    Ok(())
}

#[cfg(not(feature = "docs"))]
fn generate_docs() -> Result<()> {
    Err(anyhow!(
        "This build does not support docs generation (compiled without the `docs` feature). Use `rssust docs download` to fetch prebuilt docs."
    ))
}

#[cfg(feature = "docs-download")]
async fn download_docs() -> Result<()> {
    use tokio::fs;

    let version = env!("CARGO_PKG_VERSION");
    let names = [
        format!("rssust-{version}-docs.zip"),
        "docs-html.zip".to_string(), // 兼容旧 release 产物
    ];
    let exe_dir =
        config::exe_dir().ok_or_else(|| anyhow!("Cannot resolve executable directory"))?;
    let docs_dir = exe_dir.join("docs");
    let tmp = exe_dir.join(".docs-download.zip");

    let client = reqwest::Client::builder()
        .user_agent(format!("rssust/{version}"))
        .build()
        .context("Failed to create HTTP client")?;

    let mut last_err = None;
    let mut bytes = None;
    for name in &names {
        let url = format!(
            "https://github.com/huiinyg-rusting/Rssust/releases/download/v{version}/{name}"
        );
        info!("Downloading docs from {}", url);
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let b = resp.bytes().await.context("Failed to read docs zip")?;
                info!("Downloaded {} ({} bytes)", name, b.len());
                bytes = Some(b);
                break;
            }
            Ok(resp) => {
                last_err = Some(anyhow!("{}: HTTP {}", url, resp.status()));
            }
            Err(e) => {
                last_err = Some(anyhow!("{}: {}", url, e));
            }
        }
    }
    let bytes =
        bytes.ok_or_else(|| last_err.unwrap_or_else(|| anyhow!("No docs download succeeded")))?;

    fs::write(&tmp, &bytes)
        .await
        .context("Failed to write temp docs zip")?;
    let _ = fs::remove_dir_all(&docs_dir).await;
    fs::create_dir_all(&docs_dir)
        .await
        .context("Failed to create docs dir")?;

    let tmp2 = tmp.clone();
    let docs_dir2 = docs_dir.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = std::fs::File::open(&tmp2).context("Failed to open temp docs zip")?;
        let mut archive = zip::ZipArchive::new(file).context("Invalid docs zip")?;
        let prefix = detect_docs_prefix(&mut archive);
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().replace('\\', "/");
            let rel = if let Some(p) = &prefix {
                if let Some(r) = name.strip_prefix(p) {
                    r.to_string()
                } else {
                    continue;
                }
            } else {
                name.clone()
            };
            if rel.is_empty() || rel.ends_with('/') {
                continue;
            }
            let (target_root, rel_path) = if let Some(r) = rel.strip_prefix("docs/") {
                (docs_dir2.clone(), r.to_string())
            } else if let Some(r) = rel.strip_prefix("docs_md/") {
                (
                    docs_dir2
                        .parent()
                        .ok_or_else(|| anyhow!("bad docs dir"))?
                        .join("docs_md"),
                    r.to_string(),
                )
            } else {
                (docs_dir2.clone(), rel.clone())
            };
            if rel_path.is_empty() {
                continue;
            }
            if rel_path
                .split('/')
                .any(|seg| seg == ".." || seg == "." || seg.is_empty())
            {
                continue;
            }
            let out_path = target_root.join(&rel_path);
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out)?;
        }
        Ok(())
    })
    .await
    .context("docs unzip task failed")??;

    let _ = fs::remove_file(&tmp).await;
    info!("Docs downloaded to {}", docs_dir.display());
    println!("Docs installed to {}", docs_dir.display());
    println!("Version: {version}");
    Ok(())
}

#[cfg(feature = "docs-download")]
fn detect_docs_prefix(archive: &mut zip::ZipArchive<std::fs::File>) -> Option<String> {
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            archive
                .by_index(i)
                .ok()
                .map(|e| e.name().replace('\\', "/"))
        })
        .collect();
    for n in &names {
        if let Some(p) = n.strip_suffix("docs/index.html") {
            return Some(p.to_string());
        }
        if n == "docs/index.html" {
            return Some(String::new());
        }
    }
    for n in &names {
        if let Some(p) = n.strip_suffix("index.html") {
            let p = p.trim_end_matches('/');
            if p.is_empty() {
                return Some(String::new());
            }
            if !p.contains('/') && !p.ends_with("docs") {
                return Some(format!("{p}/"));
            }
        }
    }
    None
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

fn reload_config() -> Result<()> {
    config::reload_from_disk().context("Failed to reload config")?;
    println!("Config reloaded from disk.");
    println!(
        "Applied now: routes.disabled, routes.rate_limit, server.timeout, server.status_route, cookie.origins/include/exclude/ignore_expired"
    );
    println!("Requires restart: server.port, server.unix_socket, server.max_concurrent");
    Ok(())
}

fn clear_cache() -> Result<()> {
    let removed = crate::rate_limit::clear_all();
    println!("Cleared {removed} cached upstream response(s).");
    Ok(())
}

async fn check_route(target: Option<&str>) -> Result<()> {
    let target = target
        .ok_or_else(|| anyhow!("Please provide a route, e.g. /github_trending?since=daily"))?;
    let (path, params) = crate::easyuser::parse_request_target(target);
    let route = if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };
    let started = std::time::Instant::now();
    let result = request_rules::request_rules(&route, params).await;
    let elapsed = started.elapsed();
    match result {
        Ok(xml) => {
            let items = xml.matches("<item>").count();
            println!(
                "ok\t{route}\t{}ms\t{items} items\t{} bytes",
                elapsed.as_millis(),
                xml.len()
            );
            Ok(())
        }
        Err(e) => {
            println!("err\t{route}\t{}ms\t{e:#}", elapsed.as_millis());
            Err(anyhow!("route check failed: {route}"))
        }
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
    println!("  check <ROUTE[?q=...]>    run one route and report result");
    println!("  clear_cache              clear in-memory upstream response cache");
    println!("  reload_config            reload config.toml (safe fields only)");
    println!("  show_config              print the current configuration");
    println!("  config                   alias of `show_config`");
    println!("  change_port <PORT>       change the configured TCP port");
    println!("  switch_page_state        toggle the /status route");
    #[cfg(feature = "docs")]
    println!("  docs [generate]          generate documentation HTML");
    #[cfg(feature = "docs-download")]
    println!("  docs download            download prebuilt docs for this version");
    #[cfg(feature = "docs-download")]
    println!("  download-docs            alias of `docs download`");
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
