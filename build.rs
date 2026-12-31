use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("Cargo did not set CARGO_MANIFEST_DIR"),
    );
    let lockfile = manifest_dir.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lockfile.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("src/router").display()
    );

    track_git_metadata(&manifest_dir);

    emit("RSSUST_GIT_HASH", &git_short_hash(&manifest_dir));
    emit(
        "RSSUST_BUILD_TARGET",
        &env::var("TARGET").unwrap_or_else(|_| "unknown".into()),
    );
    emit(
        "RSSUST_TARGET_OS",
        &env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| "unknown".into()),
    );
    emit(
        "RSSUST_TARGET_ARCH",
        &env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "unknown".into()),
    );
    emit(
        "RSSUST_BUILD_TIME",
        &chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    );
    emit(
        "RSSUST_DIRECT_DEPENDENCIES",
        &direct_dependencies(&lockfile),
    );
    emit("RSSUST_ROUTER_ORIGINS", &router_origins(&manifest_dir));
}

fn emit(name: &str, value: &str) {
    println!("cargo:rustc-env={name}={value}");
}

fn git_short_hash(manifest_dir: &Path) -> String {
    match Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .current_dir(manifest_dir)
        .output()
    {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        Ok(output) => {
            println!(
                "cargo:warning=Could not read Git revision: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            "unknown".into()
        }
        Err(error) => {
            println!("cargo:warning=Could not run Git: {error}");
            "unknown".into()
        }
    }
}

fn track_git_metadata(manifest_dir: &Path) {
    let dot_git = manifest_dir.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let Ok(contents) = fs::read_to_string(&dot_git) else {
            return;
        };
        let Some(path) = contents.trim().strip_prefix("gitdir: ") else {
            return;
        };
        let path = PathBuf::from(path);
        if path.is_absolute() {
            path
        } else {
            manifest_dir.join(path)
        }
    };

    let head = git_dir.join("HEAD");
    println!("cargo:rerun-if-changed={}", head.display());
    if let Ok(contents) = fs::read_to_string(&head)
        && let Some(reference) = contents.trim().strip_prefix("ref: ")
    {
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join(reference).display()
        );
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join("refs/heads").display()
        );
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join("packed-refs").display()
        );
    }
}

fn router_origins(manifest_dir: &Path) -> String {
    // 只收集开发者显式标记的 cookie 域名，避免把所有上游 URL 都纳入导出范围。
    // 标记格式（写在路由源码中）：// rssust-cookie-origin: https://example.com
    let router_dir = manifest_dir.join("src/router");
    let Ok(entries) = fs::read_dir(&router_dir) else {
        println!("cargo:warning=Could not read src/router for cookie origin injection");
        return String::new();
    };
    let mut origins = BTreeSet::new();
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let Some(rest) = line
                .trim()
                .strip_prefix("//")
                .map(str::trim)
                .and_then(|s| s.strip_prefix("rssust-cookie-origin:"))
            else {
                continue;
            };
            let origin = rest.trim();
            if origin.starts_with("https://") || origin.starts_with("http://") {
                origins.insert(origin.to_string());
            } else {
                println!(
                    "cargo:warning=Invalid rssust-cookie-origin marker in {}: {}",
                    path.display(),
                    origin
                );
            }
        }
    }
    origins.into_iter().collect::<Vec<_>>().join(",")
}

fn direct_dependencies(lockfile: &Path) -> String {
    let contents = match fs::read_to_string(lockfile) {
        Ok(contents) => contents,
        Err(error) => {
            println!("cargo:warning=Could not read Cargo.lock: {error}");
            return "unavailable".into();
        }
    };
    let document: toml::Value = match toml::from_str(&contents) {
        Ok(document) => document,
        Err(error) => {
            println!("cargo:warning=Could not parse Cargo.lock: {error}");
            return "unavailable".into();
        }
    };
    let Some(packages) = document.get("package").and_then(toml::Value::as_array) else {
        println!("cargo:warning=No package list found in Cargo.lock");
        return "unavailable".into();
    };
    let Some(root) = packages
        .iter()
        .find(|package| package.get("name").and_then(toml::Value::as_str) == Some("rssust"))
    else {
        println!("cargo:warning=Could not find rssust in Cargo.lock");
        return "unavailable".into();
    };
    let Some(dependencies) = root.get("dependencies").and_then(toml::Value::as_array) else {
        return "none".into();
    };

    let mut resolved = BTreeSet::new();
    for dependency in dependencies.iter().filter_map(toml::Value::as_str) {
        let mut parts = dependency.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        let version = parts.next();
        for package in packages {
            let package_name = package.get("name").and_then(toml::Value::as_str);
            let package_version = package.get("version").and_then(toml::Value::as_str);
            if package_name == Some(name)
                && version.is_none_or(|version| package_version == Some(version))
                && let Some(version) = package_version
            {
                resolved.insert(format!("{name} {version}"));
            }
        }
    }

    if resolved.is_empty() {
        "none".into()
    } else {
        resolved.into_iter().collect::<Vec<_>>().join(";")
    }
}
