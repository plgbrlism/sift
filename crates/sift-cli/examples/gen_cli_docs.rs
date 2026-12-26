#[path = "../src/cli.rs"]
mod cli;

use clap::CommandFactory;
use clap_complete::Shell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type GeneratedFiles = Vec<(String, Vec<u8>)>;

fn generate() -> Result<GeneratedFiles, Box<dyn Error>> {
    let mut files = Vec::new();
    for (shell, name) in [
        (Shell::Bash, "completions/sift.bash"),
        (Shell::Zsh, "completions/sift.zsh"),
        (Shell::Fish, "completions/sift.fish"),
        (Shell::PowerShell, "completions/sift.ps1"),
    ] {
        let mut cmd = cli::Cli::command();
        let mut buf = Vec::new();
        clap_complete::generate(shell, &mut cmd, "sift", &mut buf);
        files.push((name.to_string(), buf));
    }
    let root = cli::Cli::command();
    let mut stack = vec![("sift".to_string(), root)];
    while let Some((name, cmd)) = stack.pop() {
        let mut buf = Vec::new();
        clap_mangen::Man::new(cmd.clone()).render(&mut buf)?;
        files.push((format!("man/{name}.1"), buf));
        for sub in cmd.get_subcommands() {
            if sub.is_hide_set() {
                continue;
            }
            stack.push((format!("{name}-{}", sub.get_name()), sub.clone()));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("gen_cli_docs: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("docs/generated"));
    let files = generate()?;
    if check {
        let mut bad = Vec::new();
        for (rel, bytes) in &files {
            let path = out.join(rel);
            match fs::read(&path) {
                Ok(existing) if existing == *bytes => {}
                Ok(_) => bad.push(format!("outdated {}", path.display())),
                Err(_) => bad.push(format!("missing {}", path.display())),
            }
        }
        if !bad.is_empty() {
            for b in &bad {
                eprintln!("{b}");
            }
            return Err(format!(
                "{} generated doc(s) differ; run scripts/gen_cli_docs.sh",
                bad.len()
            )
            .into());
        }
        println!("generated docs match ({} files)", files.len());
        return Ok(());
    }
    for (rel, bytes) in &files {
        let path = out.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_if_changed(&path, bytes)?;
    }
    println!("wrote {} files under {}", files.len(), out.display());
    Ok(())
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    if fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    fs::write(path, bytes)?;
    Ok(())
}
