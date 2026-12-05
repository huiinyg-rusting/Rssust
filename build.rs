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
    if let Ok(contents) = fs::read_to_string(&head) {
        if let Some(reference) = contents.trim().strip_prefix("ref: ") {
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
            {
                if let Some(version) = package_version {
                    resolved.insert(format!("{name} {version}"));
                }
            }
        }
    }

    if resolved.is_empty() {
        "none".into()
    } else {
        resolved.into_iter().collect::<Vec<_>>().join(";")
    }
}
