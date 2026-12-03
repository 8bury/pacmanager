use crate::config::Config;
use crate::model::{
    AurInfo, CacheTarget, Capabilities, Operation, OptionalDep, Package, PackageDetails, Source,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn available(name: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| {
        env::split_paths(&p).any(|d| {
            let p = d.join(name);
            p.is_file() && executable(&p)
        })
    })
}
#[cfg(unix)]
fn executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn executable(_: &std::path::Path) -> bool {
    true
}
const TERMINALS: &[&str] = &[
    "kitty",
    "foot",
    "ghostty",
    "wezterm",
    "alacritty",
    "konsole",
    "xfce4-terminal",
    "gnome-terminal",
    "xterm",
];
const AUR_HELPERS: &[&str] = &["yay", "paru"];
const DEFAULT_AUR_HELPER: &str = "yay";
const APPLICATIONS_DIR: &str = "/usr/share/applications/";
const PACMAN_CACHE: &str = "/var/cache/pacman/pkg";

/// Accepts a terminal name or an absolute executable path from `$TERMINAL` or the settings.
fn terminal_name(value: &str) -> Option<String> {
    let command = value.split_whitespace().next()?;
    let path = Path::new(command);
    let name = if path.is_absolute() {
        if !(path.is_file() && executable(path)) {
            return None;
        }
        path.file_name()?.to_str()?
    } else {
        command
    };
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-@".contains(&b))
        || !available(name)
    {
        return None;
    }
    Some(name.to_owned())
}

/// Installed terminals, with `$TERMINAL` first.
pub fn detect_terminals() -> Vec<String> {
    let mut terminals = Vec::new();
    if let Some(name) = env::var("TERMINAL").ok().as_deref().and_then(terminal_name) {
        terminals.push(name);
    }
    for terminal in TERMINALS {
        if available(terminal) {
            let name = (*terminal).to_owned();
            if !terminals.contains(&name) {
                terminals.push(name);
            }
        }
    }
    terminals
}

pub fn capabilities() -> Capabilities {
    let terminals = detect_terminals();
    Capabilities {
        pacman: available("pacman"),
        yay: available("yay"),
        paru: available("paru"),
        checkupdates: available("checkupdates"),
        paccache: available("paccache"),
        terminal: !terminals.is_empty(),
        aur_helpers: AUR_HELPERS
            .iter()
            .filter(|helper| available(helper))
            .map(|helper| (*helper).to_owned())
            .collect(),
        terminals,
    }
}

/// The AUR helper used to build packages, resolved from the installed set.
#[derive(Clone, Debug)]
struct Helper {
    name: String,
    /// False when no helper is installed at all, so upgrades stay on pacman.
    installed: bool,
}

/// Pure resolution of the helper name so tests never depend on what is installed.
fn aur_helper_for(preferred: Option<&str>, installed: &[&str]) -> String {
    let preferred = preferred.map(str::trim).filter(|name| valid_name(name));
    if let Some(name) = preferred
        && installed.contains(&name)
    {
        return name.to_owned();
    }
    if let Some(name) = installed.first() {
        return (*name).to_owned();
    }
    preferred.map_or_else(|| DEFAULT_AUR_HELPER.to_owned(), str::to_owned)
}

fn resolve_helper(preferred: Option<&str>) -> Helper {
    let installed: Vec<&str> = AUR_HELPERS
        .iter()
        .copied()
        .filter(|helper| available(helper))
        .collect();
    Helper {
        name: aur_helper_for(preferred, &installed),
        installed: !installed.is_empty(),
    }
}

/// Arguments a terminal needs before the command it should run.
fn terminal_args(terminal: &str) -> &'static [&'static str] {
    match terminal {
        "kitty" => &[],
        "gnome-terminal" => &["--wait", "--"],
        "wezterm" => &["start", "--"],
        "xfce4-terminal" => &["-x"],
        _ => &["-e"],
    }
}

/// Builds the terminal command without a shell, so no argument is ever reinterpreted.
fn terminal_command(terminal: &str) -> Command {
    let mut command = Command::new(terminal);
    command.args(terminal_args(terminal));
    command
}
fn run(program: &str, args: &[&str]) -> Result<Output, String> {
    run_bounded(program, args, Duration::from_secs(30))
}
fn run_bounded(program: &str, args: &[&str], timeout: Duration) -> Result<Output, String> {
    let deadline = Instant::now() + timeout;
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível executar {program}: {e}"))?;
    let (sender, receiver) = mpsc::channel();
    let stdout = child
        .stdout
        .take()
        .ok_or("Saída de processo indisponível")?;
    let stderr = child.stderr.take().ok_or("Erro de processo indisponível")?;
    for (index, mut pipe) in [
        (0, Box::new(stdout) as Box<dyn Read + Send>),
        (1, Box::new(stderr) as Box<dyn Read + Send>),
    ] {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = pipe.read_to_end(&mut bytes).map(|_| bytes);
            let _ = sender.send((index, result));
        });
    }
    drop(sender);
    let mut status = None;
    let mut streams: [Option<Vec<u8>>; 2] = [None, None];
    loop {
        match child.try_wait() {
            Ok(Some(exit)) => status = Some(exit),
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program}: {error}"));
            }
        }
        while let Ok((index, result)) = receiver.try_recv() {
            match result {
                Ok(bytes) => streams[index] = Some(bytes),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{program}: {error}"));
                }
            }
        }
        if let Some(status) = status
            && streams.iter().all(Option::is_some)
        {
            return Ok(Output {
                status,
                stdout: streams[0].take().unwrap_or_default(),
                stderr: streams[1].take().unwrap_or_default(),
            });
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{program}: tempo limite de {} segundos excedido",
                timeout.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
}
fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let o = run(program, args)?;
    if !o.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}
fn app_names(files: &str) -> HashMap<String, crate::icons::DesktopApp> {
    let prefer_pt = crate::i18n::active_lang().is_pt();
    let mut apps = HashMap::new();
    for line in files.lines() {
        let Some((name, path)) = line.split_once(' ') else {
            continue;
        };
        if path.starts_with(APPLICATIONS_DIR)
            && path.ends_with(".desktop")
            && let Ok(text) = fs::read_to_string(path)
            && let Some(app) =
                crate::icons::desktop_app_from_path_for_lang(Path::new(path), &text, prefer_pt)
        {
            apps.entry(name.to_owned()).or_insert(app);
        }
    }
    apps
}
fn known_app(name: &str) -> bool {
    matches!(
        name,
        "firefox"
            | "chromium"
            | "google-chrome"
            | "brave-bin"
            | "vivaldi"
            | "vlc"
            | "mpv"
            | "gimp"
            | "inkscape"
            | "krita"
            | "blender"
            | "obs-studio"
            | "discord"
            | "telegram-desktop"
            | "signal-desktop"
            | "spotify"
            | "steam"
            | "lutris"
            | "heroic-games-launcher-bin"
            | "code"
            | "visual-studio-code-bin"
            | "geany"
            | "kate"
            | "gedit"
            | "mousepad"
            | "thunar"
            | "dolphin"
            | "nautilus"
            | "pcmanfm"
            | "konsole"
            | "kitty"
            | "alacritty"
            | "foot"
            | "wezterm"
            | "xterm"
            | "gnome-terminal"
            | "audacity"
            | "kdenlive"
            | "shotcut"
            | "openshot"
            | "handbrake"
            | "filezilla"
            | "transmission-gtk"
            | "qbittorrent"
            | "keepassxc"
            | "bitwarden"
            | "bitwarden-bin"
            | "thunderbird"
            | "evolution"
            | "libreoffice-fresh"
            | "libreoffice-still"
            | "okular"
            | "evince"
            | "zathura"
            | "pavucontrol"
            | "bleachbit"
            | "gnome-calculator"
            | "gnome-clocks"
            | "gnome-calendar"
    )
}
fn parse_info(text: &str) -> Vec<Package> {
    let mut out = Vec::new();
    let mut fields = HashMap::<String, String>::new();
    let mut last = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if let Some(name) = fields.get("Name") {
                out.push(Package {
                    name: name.clone(),
                    display_name: name.clone(),
                    version: fields.get("Version").cloned().unwrap_or_default(),
                    description: fields.get("Description").cloned().unwrap_or_default(),
                    source: Source::Official("installed".into()),
                    installed_version: fields.get("Version").cloned(),
                    is_app: false,
                    icon_path: None,
                    aur_popularity: None,
                    desktop_file: None,
                });
            }
            fields.clear();
            last.clear();
        } else if let Some((key, value)) = line.split_once(" : ") {
            last = key.trim().into();
            fields.insert(last.clone(), value.trim().into());
        } else if line.starts_with(' ')
            && let Some(value) = fields.get_mut(&last)
        {
            value.push(' ');
            value.push_str(line.trim());
        }
    }
    out
}
fn join<T>(handle: std::thread::ScopedJoinHandle<'_, Result<T, String>>) -> Result<T, String> {
    handle
        .join()
        .unwrap_or_else(|_| Err("Consulta ao pacman falhou".into()))
}
pub fn installed() -> Result<Vec<Package>, String> {
    // These queries are independent and each takes about half a second.
    let (info, files, sync, foreign) = std::thread::scope(|scope| {
        let info = scope.spawn(|| output("pacman", &["-Qi"]));
        let files = scope.spawn(|| output("pacman", &["-Ql"]).map(|f| app_names(&f)));
        let sync = scope.spawn(|| output("pacman", &["-Sl"]));
        let foreign = update_output("pacman", &["-Qmq"]);
        (join(info), join(files), join(sync), foreign)
    });
    let mut packages = parse_info(&info?);
    let apps = files?;
    let mut repositories = HashMap::<String, String>::new();
    for line in sync?.lines() {
        let mut f = line.split_whitespace();
        if let (Some(repo), Some(name)) = (f.next(), f.next()) {
            repositories
                .entry(name.into())
                .or_insert_with(|| repo.into());
        }
    }
    let foreign: HashSet<_> = foreign?.lines().map(str::to_owned).collect();
    let icons = crate::icons::IconResolver::new();
    for p in &mut packages {
        p.icon_path = apps
            .get(&p.name)
            .and_then(|app| app.icon.as_deref())
            .and_then(|icon| icons.resolve(icon))
            .or_else(|| icons.package(&p.name));
        p.is_app = apps.contains_key(&p.name);
        if let Some(label) = apps.get(&p.name) {
            p.display_name = label.name.clone();
            p.desktop_file = label.desktop_id.clone();
        }
        if foreign.contains(&p.name) {
            p.source = Source::Local;
        } else if let Some(repo) = repositories.get(&p.name) {
            p.source = Source::Official(repo.clone());
        }
    }
    Ok(packages)
}
fn parse_search(text: &str) -> Vec<Package> {
    let mut out: Vec<Package> = Vec::new();
    for line in text.lines() {
        if line.starts_with(' ') {
            if let Some(p) = out.last_mut() {
                if !p.description.is_empty() {
                    p.description.push(' ');
                }
                p.description.push_str(line.trim());
            }
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(id) = fields.next() else { continue };
        let Some((repo, name)) = id.split_once('/') else {
            continue;
        };
        let Some(version) = fields.next() else {
            continue;
        };
        out.push(Package {
            name: name.into(),
            display_name: name.into(),
            version: version.into(),
            description: String::new(),
            source: Source::Official(repo.into()),
            installed_version: None,
            is_app: known_app(name),
            icon_path: None,
            aur_popularity: None,
            desktop_file: None,
        });
    }
    out
}
pub(crate) fn encode(query: &str) -> String {
    query
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
#[derive(Deserialize)]
struct AurReply {
    #[serde(default)]
    results: Vec<AurPackage>,
    error: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AurPackage {
    name: String,
    version: String,
    description: Option<String>,
    #[serde(default)]
    popularity: f64,
    #[serde(default)]
    num_votes: u64,
}
fn aur_search(query: &str) -> Result<Vec<Package>, String> {
    let url = format!(
        "https://aur.archlinux.org/rpc/v5/search/{}?by=name-desc",
        encode(query)
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    let response: AurReply = agent
        .get(&url)
        .call()
        .map_err(|e| format!("AUR: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("Resposta AUR inválida: {e}"))?;
    if let Some(error) = response.error {
        return Err(format!("AUR: {error}"));
    }
    Ok(response
        .results
        .into_iter()
        .map(|p| Package {
            is_app: known_app(&p.name),
            display_name: p.name.clone(),
            name: p.name,
            version: p.version,
            description: p.description.unwrap_or_default(),
            source: Source::Aur,
            installed_version: None,
            icon_path: None,
            aur_popularity: Some(crate::model::AurPopularity {
                popularity: p.popularity,
                votes: p.num_votes,
            }),
            desktop_file: None,
        })
        .collect())
}
pub fn search(query: &str, include_aur: bool) -> Result<Vec<Package>, String> {
    let (packages, warning) = search_with_warnings(query, include_aur)?;
    if let Some(warning) = warning {
        return Err(warning);
    }
    Ok(packages)
}
pub fn search_with_warnings(
    query: &str,
    include_aur: bool,
) -> Result<(Vec<Package>, Option<String>), String> {
    let (mut packages, warning) = search_unranked(query, include_aur)?;
    crate::search::rank_results(&mut packages, query.trim(), None);
    Ok((packages, warning))
}
/// The catalog matches names with a long regex and sorts by popularity itself,
/// so it skips text relevance ranking, which treats the query as plain text.
pub(crate) fn search_unranked(
    query: &str,
    include_aur: bool,
) -> Result<(Vec<Package>, Option<String>), String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok((Vec::new(), None));
    }
    if query.starts_with('-') || query.chars().any(char::is_control) {
        return Err("Pesquisa inválida".into());
    }
    // Installed versions are needed for every result, so load them alongside the search.
    let (o, local) = std::thread::scope(|scope| {
        let local = scope.spawn(installed);
        let o = run("pacman", &["-Ss", query]);
        (o, join(local))
    });
    let o = o?;
    if !o.status.success() && !(o.status.code() == Some(1) && o.stderr.is_empty()) {
        return Err(String::from_utf8_lossy(&o.stderr).into_owned());
    }
    let mut packages = parse_search(&String::from_utf8_lossy(&o.stdout));
    let mut warning = None;
    if include_aur {
        match aur_search(query) {
            Ok(aur) => packages.extend(aur),
            Err(error) => warning = Some(error),
        }
    }
    let local = local?;
    let versions: HashMap<_, _> = local.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut seen = HashSet::new();
    packages.retain(|p| seen.insert((p.name.clone(), format!("{:?}", p.source))));
    let icons = crate::icons::IconResolver::new();
    for p in &mut packages {
        p.icon_path = icons.package(&p.name);
        if let Some(local) = versions.get(p.name.as_str()) {
            p.installed_version = local.installed_version.clone();
            p.is_app |= local.is_app;
            p.display_name = local.display_name.clone();
            p.icon_path = local.icon_path.clone().or_else(|| p.icon_path.clone());
            p.desktop_file = local.desktop_file.clone();
        }
    }
    Ok((packages, warning))
}

/// Each line is `name old -> new`, with a trailing `[ignored]` when pacman.conf
/// skips the package. Ignored ones come back apart: `-Syu` never upgrades them.
fn parse_updates(text: &str, aur: bool) -> (Vec<Package>, Vec<Package>) {
    let mut packages = Vec::new();
    let mut ignored = Vec::new();
    for line in text.lines() {
        let mut f = line.split_whitespace();
        let Some(name) = f.next() else { continue };
        let Some(old) = f.next() else { continue };
        if f.next() != Some("->") {
            continue;
        }
        let Some(new) = f.next() else { continue };
        let package = Package {
            name: name.into(),
            display_name: name.into(),
            version: new.into(),
            description: String::new(),
            source: if aur {
                Source::Aur
            } else {
                Source::Official("official".into())
            },
            installed_version: Some(old.into()),
            is_app: known_app(name),
            icon_path: None,
            aur_popularity: None,
            desktop_file: None,
        };
        if f.any(|token| token == "[ignored]") {
            ignored.push(package);
        } else {
            packages.push(package);
        }
    }
    (packages, ignored)
}
fn update_output(program: &str, args: &[&str]) -> Result<String, String> {
    let o = run(program, args)?;
    if !o.status.success()
        && !(o.status.code() == Some(1) && o.stdout.is_empty() && o.stderr.is_empty())
    {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}
pub fn updates() -> Result<Vec<Package>, String> {
    let updates = updates_with_warnings()?;
    if let Some(warning) = updates.warning {
        return Err(warning);
    }
    Ok(updates.packages)
}
/// `checkupdates` lists the same "name old -> new" lines as `pacman -Qu`, but it
/// exits with 2 and no stderr when the system is already up to date.
fn checkupdates_output() -> Result<String, String> {
    let o = run("checkupdates", &[])?;
    if o.status.success() {
        return Ok(String::from_utf8_lossy(&o.stdout).into_owned());
    }
    if o.status.code() == Some(2) && o.stderr.is_empty() {
        return Ok(String::new());
    }
    Err(format!(
        "checkupdates: {}",
        String::from_utf8_lossy(&o.stderr).trim()
    ))
}

/// O que a verificação de atualizações encontrou: o que a atualização do
/// sistema vai instalar, o que o `pacman.conf` manda ignorar e um aviso do
/// auxiliar do AUR quando ele falha.
#[derive(Debug, Default)]
pub struct Updates {
    pub packages: Vec<Package>,
    pub ignored: Vec<Package>,
    pub warning: Option<String>,
}

pub fn updates_with_warnings() -> Result<Updates, String> {
    updates_with_warnings_config(&crate::config::load())
}

pub fn updates_with_warnings_config(config: &Config) -> Result<Updates, String> {
    let (mut packages, mut ignored) = if available("checkupdates") {
        parse_updates(&checkupdates_output()?, false)
    } else {
        parse_updates(&update_output("pacman", &["-Qu"])?, false)
    };
    let mut warning = None;
    let helper = resolve_helper(config.aur_helper.as_deref());
    if helper.installed {
        match update_output(&helper.name, &["-Qua"]) {
            Ok(text) => {
                let (aur, aur_ignored) = parse_updates(&text, true);
                packages.extend(aur);
                ignored.extend(aur_ignored);
            }
            Err(error) => warning = Some(error),
        }
    }
    let local = installed()?;
    let versions: HashMap<&str, &Package> = local.iter().map(|l| (l.name.as_str(), l)).collect();
    complete_updates(&mut packages, &versions);
    complete_updates(&mut ignored, &versions);
    sort_updates(&mut packages);
    sort_updates(&mut ignored);
    Ok(Updates {
        packages,
        ignored,
        warning,
    })
}

/// Completes each update line with what only the installed package knows: the
/// name to show, the description, the icon and, for the official repositories,
/// the real repository.
fn complete_updates(packages: &mut [Package], versions: &HashMap<&str, &Package>) {
    for p in packages.iter_mut() {
        if let Some(l) = versions.get(p.name.as_str()) {
            p.description = l.description.clone();
            p.display_name = l.display_name.clone();
            if matches!(p.source, Source::Official(_)) {
                p.source = l.source.clone();
            }
            p.is_app = l.is_app;
            p.icon_path = l.icon_path.clone();
            p.desktop_file = l.desktop_file.clone();
        }
    }
}

fn sort_updates(packages: &mut Vec<Package>) {
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages.dedup_by(|a, b| a.name == b.name);
}
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))
}
/// Repositories that only describe package state, never an install target.
fn synthetic_repo(repo: &str) -> bool {
    matches!(repo, "installed" | "official")
}

fn package_target(name: &str, repo: &str) -> Result<String, String> {
    if !valid_name(repo) || synthetic_repo(repo) {
        return Err("Repositório inválido".into());
    }
    Ok(format!("{repo}/{name}"))
}

/// Sequential commands for one operation; they run in a single terminal window.
pub fn operation_commands(
    op: &Operation,
    config: &Config,
) -> Result<Vec<(String, Vec<String>)>, String> {
    operation_commands_with(op, &resolve_helper(config.aur_helper.as_deref()))
}

fn operation_commands_with(
    op: &Operation,
    helper: &Helper,
) -> Result<Vec<(String, Vec<String>)>, String> {
    match op {
        Operation::Upgrade => {
            if helper.installed {
                Ok(vec![(
                    helper.name.clone(),
                    vec!["-Syu".into(), "--sudoloop".into()],
                )])
            } else {
                Ok(vec![("sudo".into(), vec!["pacman".into(), "-Syu".into()])])
            }
        }
        Operation::Install(p) | Operation::Remove(p) | Operation::Update(p) => {
            if !valid_name(&p.name) {
                return Err("Nome de pacote inválido".into());
            }
            match op {
                Operation::Update(_) => {
                    if p.installed_version.is_none() {
                        return Err("Somente pacotes instalados podem ser atualizados".into());
                    }
                    match &p.source {
                        Source::Aur => Ok(vec![(
                            helper.name.clone(),
                            vec![
                                "-S".into(),
                                "--aur".into(),
                                "--needed".into(),
                                "--sudoloop".into(),
                                p.name.clone(),
                            ],
                        )]),
                        // Um `pacman -S repo/pkg` contra o índice sincronizado do
                        // sistema é uma atualização parcial, que o Arch não
                        // suporta. Só a atualização do sistema atualiza pacotes
                        // dos repositórios oficiais.
                        Source::Official(_) => Err(
                            "Pacotes dos repositórios oficiais são atualizados com a atualização do sistema"
                                .into(),
                        ),
                        Source::Local => {
                            Err("Pacote sem repositório de atualização conhecido".into())
                        }
                    }
                }
                Operation::Remove(_) => Ok(vec![(
                    "sudo".into(),
                    vec!["pacman".into(), "-R".into(), p.name.clone()],
                )]),
                _ => match &p.source {
                    Source::Local => {
                        Err("Pacote local sem repositório de instalação conhecido".into())
                    }
                    Source::Aur => Ok(vec![(
                        helper.name.clone(),
                        vec![
                            "-S".into(),
                            "--aur".into(),
                            "--sudoloop".into(),
                            p.name.clone(),
                        ],
                    )]),
                    Source::Official(repo) if valid_name(repo) => Ok(vec![(
                        "sudo".into(),
                        vec!["pacman".into(), "-Syu".into(), format!("{repo}/{}", p.name)],
                    )]),
                    Source::Official(_) => Err("Repositório inválido".into()),
                },
            }
        }
        // Várias atualizações do AUR numa transação só: o auxiliar resolve
        // todas as dependências de uma vez, em vez de uma janela por pacote.
        Operation::UpdateAur(packages) => {
            if packages.is_empty() {
                return Err("Nenhum pacote selecionado".into());
            }
            let mut args = vec![
                "-S".to_owned(),
                "--aur".to_owned(),
                "--needed".to_owned(),
                "--sudoloop".to_owned(),
            ];
            for package in packages {
                if !valid_name(&package.name) {
                    return Err("Nome de pacote inválido".into());
                }
                if !matches!(package.source, Source::Aur) {
                    return Err("Somente pacotes do AUR podem ser atualizados juntos".into());
                }
                if package.installed_version.is_none() {
                    return Err("Somente pacotes instalados podem ser atualizados".into());
                }
                args.push(package.name.clone());
            }
            Ok(vec![(helper.name.clone(), args)])
        }
        Operation::RemoveRecursive(p) => {
            if !valid_name(&p.name) {
                return Err("Nome de pacote inválido".into());
            }
            Ok(vec![(
                "sudo".into(),
                vec!["pacman".into(), "-Rs".into(), p.name.clone()],
            )])
        }
        Operation::RemoveOrphans(names) => {
            if names.is_empty() {
                return Err("Nenhum pacote órfão selecionado".into());
            }
            let mut args = vec!["pacman".into(), "-Rns".into()];
            for name in names {
                if !valid_name(name) {
                    return Err("Nome de pacote inválido".into());
                }
                args.push(name.clone());
            }
            Ok(vec![("sudo".into(), args)])
        }
        Operation::CleanCache(target) => match target {
            CacheTarget::PacmanKeepRecent => {
                Ok(vec![("sudo".into(), vec!["paccache".into(), "-r".into()])])
            }
            CacheTarget::PacmanUnused => Ok(vec![
                // Um download interrompido deixa um `download-XXXXXX` vazio no
                // cache; o `pacman -Sc` imprime um erro para cada um. A hora de
                // folga evita apagar o diretório de um download em andamento.
                (
                    "sudo".into(),
                    [
                        "find",
                        PACMAN_CACHE,
                        "-maxdepth",
                        "1",
                        "-name",
                        "download-*",
                        "-type",
                        "d",
                        "-empty",
                        "-mmin",
                        "+60",
                        "-delete",
                    ]
                    .map(String::from)
                    .to_vec(),
                ),
                ("sudo".into(), vec!["pacman".into(), "-Sc".into()]),
            ]),
            CacheTarget::Aur => Ok(vec![(helper.name.clone(), vec!["-Sc".into()])]),
        },
        Operation::Batch {
            install,
            remove,
            remove_recursive,
        } => {
            let mut official = Vec::new();
            let mut aur = Vec::new();
            for package in install {
                if !valid_name(&package.name) {
                    return Err("Nome de pacote inválido".into());
                }
                match &package.source {
                    Source::Official(repo) => official.push(package_target(&package.name, repo)?),
                    Source::Aur => aur.push(package.name.clone()),
                    Source::Local => {
                        return Err("Pacote local sem repositório de instalação conhecido".into());
                    }
                }
            }
            let mut names = Vec::new();
            for package in remove {
                if !valid_name(&package.name) {
                    return Err("Nome de pacote inválido".into());
                }
                names.push(package.name.clone());
            }
            if official.is_empty() && aur.is_empty() && names.is_empty() {
                return Err("Nenhum pacote selecionado".into());
            }
            let mut commands = Vec::new();
            if !official.is_empty() {
                let mut args = vec!["pacman".to_owned(), "-Syu".to_owned()];
                args.extend(official);
                commands.push(("sudo".to_owned(), args));
            }
            if !aur.is_empty() {
                let mut args = vec!["-S".to_owned(), "--aur".to_owned(), "--sudoloop".to_owned()];
                args.extend(aur);
                commands.push((helper.name.clone(), args));
            }
            if !names.is_empty() {
                let flag = if *remove_recursive { "-Rs" } else { "-R" };
                let mut args = vec!["pacman".to_owned(), flag.to_owned()];
                args.extend(names);
                commands.push(("sudo".to_owned(), args));
            }
            Ok(commands)
        }
    }
}

/// Uma linha legível do comando que a operação executa no terminal, com as
/// mesmas etapas que `operation_commands` devolve.
pub fn operation_command_line(op: &Operation, config: &Config) -> Option<String> {
    let commands = operation_commands(op, config).ok()?;
    let lines = command_lines(&commands);
    (!lines.is_empty()).then(|| lines.join(" && "))
}

/// Cada etapa do plano, na ordem em que o terminal as executa.
pub fn operation_command_lines(op: &Operation, config: &Config) -> Vec<String> {
    operation_commands(op, config)
        .map(|commands| command_lines(&commands))
        .unwrap_or_default()
}

fn command_lines(commands: &[(String, Vec<String>)]) -> Vec<String> {
    commands
        .iter()
        .map(|(program, args)| {
            std::iter::once(program.as_str())
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<&str>>()
                .join(" ")
        })
        .collect()
}

/// Junta as etapas de um plano na ordem em que o terminal as executa, como os
/// testes conferem cada operação com um auxiliar fixo.
#[cfg(test)]
fn command_line(commands: &[(String, Vec<String>)]) -> Option<String> {
    let lines = command_lines(commands);
    (!lines.is_empty()).then(|| lines.join(" && "))
}

pub fn execute(op: &Operation) -> Result<(), String> {
    execute_with_config(op, &crate::config::load())
}

pub fn execute_with_config(op: &Operation, config: &Config) -> Result<(), String> {
    let commands = operation_commands(op, config)?;
    if commands.is_empty() {
        return Err("Nenhum comando para executar".into());
    }
    for (program, _) in &commands {
        if !available(program) {
            return Err(format!("Instale {program} para realizar esta operação"));
        }
    }
    if !available("pacman") {
        return Err("pacman não está disponível".into());
    }
    if env::var("USER").as_deref() == Ok("root") || output("id", &["-u"])?.trim() == "0" {
        return Err("Abra o PacManager como usuário normal para executar transações".into());
    }
    let terminal = config
        .terminal
        .as_deref()
        .and_then(terminal_name)
        .or_else(|| detect_terminals().into_iter().next())
        .ok_or("Instale um terminal como kitty, foot, ghostty, wezterm, alacritty, konsole, xfce4-terminal, gnome-terminal ou xterm")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let plan_dir = env::temp_dir().join(format!("pacmanager-{}-{stamp}", std::process::id()));
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&plan_dir)
            .map_err(|e| e.to_string())?;
    }
    let status_path = plan_dir.join("status");
    let plan_path = plan_dir.join("plan.json");
    let plan = serde_json::to_string(&commands).map_err(|error| error.to_string())?;
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&plan_path)
            .map_err(|error| error.to_string())?;
        file.write_all(plan.as_bytes()).map_err(|error| {
            let _ = fs::remove_file(&plan_path);
            error.to_string()
        })?;
    }
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let status = terminal_command(&terminal)
        .arg(exe)
        .arg("--pacmanager-transaction-plan")
        .arg(&status_path)
        .arg(&plan_path)
        .status();
    let result = fs::read_to_string(&status_path);
    let _ = fs::remove_file(&status_path);
    let _ = fs::remove_file(&plan_path);
    let _ = fs::remove_dir(&plan_dir);
    let status = status.map_err(|e| e.to_string())?;
    match result {
        Ok(code) if code.trim() == "0" => Ok(()),
        Ok(code) => Err(format!("A operação terminou com código {}", code.trim())),
        Err(_) => Err(format!(
            "O terminal encerrou sem confirmar a operação ({status})"
        )),
    }
}

/// Splits each pacman field into the raw lines that carry its value.
fn detail_fields(text: &str) -> HashMap<String, Vec<String>> {
    let mut fields: HashMap<String, Vec<String>> = HashMap::new();
    let mut last: Option<String> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(" : ") {
            let key = key.trim().to_owned();
            fields
                .entry(key.clone())
                .or_default()
                .push(value.trim().to_owned());
            last = Some(key);
        } else if line.starts_with(' ')
            && let Some(key) = &last
        {
            fields
                .entry(key.clone())
                .or_default()
                .push(line.trim().to_owned());
        }
    }
    fields
}

fn single_field(fields: &HashMap<String, Vec<String>>, key: &str) -> Option<String> {
    fields.get(key).and_then(|lines| {
        lines
            .iter()
            .map(|line| line.trim())
            .find(|value| !value.is_empty() && *value != "None" && *value != "-")
            .map(str::to_owned)
    })
}

/// pacman separates the values of a list field with two spaces, or prints `None`.
fn split_list(value: &str) -> Vec<String> {
    value
        .split("  ")
        .map(str::trim)
        .filter(|item| !item.is_empty() && *item != "None")
        .map(str::to_owned)
        .collect()
}

fn list_field(fields: &HashMap<String, Vec<String>>, key: &str) -> Vec<String> {
    fields
        .get(key)
        .map(|lines| lines.iter().flat_map(|line| split_list(line)).collect())
        .unwrap_or_default()
}

fn optional_dep(value: &str) -> Option<OptionalDep> {
    let value = value.trim();
    if value.is_empty() || value == "None" {
        return None;
    }
    let (value, installed) = match value.strip_suffix("[installed]") {
        Some(rest) => (rest.trim(), true),
        None => (value, false),
    };
    let (package, description) = match value.split_once(':') {
        Some((package, description)) => (package.trim(), description.trim()),
        None => (value, ""),
    };
    let package = package
        .split(['>', '<', '='])
        .next()
        .unwrap_or(package)
        .trim();
    if package.is_empty() {
        return None;
    }
    Some(OptionalDep {
        package: package.to_owned(),
        description: description.to_owned(),
        installed,
    })
}

fn optional_deps_field(fields: &HashMap<String, Vec<String>>, key: &str) -> Vec<OptionalDep> {
    fields
        .get(key)
        .map(|lines| lines.iter().filter_map(|line| optional_dep(line)).collect())
        .unwrap_or_default()
}

/// Merges the `pacman -Si` and `pacman -Qi` reports of one package.
pub fn parse_package_details_pacman(si: Option<&str>, qi: Option<&str>) -> PackageDetails {
    let sync = si.map(detail_fields).unwrap_or_default();
    let local = qi.map(detail_fields).unwrap_or_default();
    let local_list = |key: &str| {
        let values = list_field(&local, key);
        (!values.is_empty()).then_some(values)
    };
    let sync_list = |key: &str| {
        let values = list_field(&sync, key);
        (!values.is_empty()).then_some(values)
    };
    let local_deps = optional_deps_field(&local, "Optional Deps");
    let sync_deps = optional_deps_field(&sync, "Optional Deps");
    PackageDetails {
        download_size: single_field(&sync, "Download Size"),
        installed_size: single_field(&local, "Installed Size")
            .or_else(|| single_field(&sync, "Installed Size")),
        licenses: local_list("Licenses")
            .or_else(|| sync_list("Licenses"))
            .unwrap_or_default(),
        url: single_field(&local, "URL").or_else(|| single_field(&sync, "URL")),
        packager: single_field(&local, "Packager").or_else(|| single_field(&sync, "Packager")),
        build_date: single_field(&local, "Build Date")
            .or_else(|| single_field(&sync, "Build Date")),
        depends_on: local_list("Depends On")
            .or_else(|| sync_list("Depends On"))
            .unwrap_or_default(),
        optional_deps: if !local_deps.is_empty() {
            local_deps
        } else {
            sync_deps
        },
        required_by: list_field(&local, "Required By"),
        aur: None,
    }
}

#[derive(Deserialize)]
struct AurInfoReply {
    #[serde(default)]
    results: Vec<AurInfoPackage>,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AurInfoPackage {
    package_base: String,
    #[serde(rename = "URL")]
    url: Option<String>,
    #[serde(default)]
    license: Vec<String>,
    #[serde(default)]
    depends: Vec<String>,
    #[serde(default)]
    opt_depends: Vec<String>,
    maintainer: Option<String>,
    out_of_date: Option<i64>,
    last_modified: Option<i64>,
    #[serde(default)]
    num_votes: u64,
    #[serde(default)]
    popularity: f64,
}

pub fn parse_aur_info_json(json: &str) -> Result<PackageDetails, String> {
    let reply: AurInfoReply =
        serde_json::from_str(json).map_err(|error| format!("Resposta AUR inválida: {error}"))?;
    if let Some(error) = reply.error {
        return Err(format!("AUR: {error}"));
    }
    let package = reply
        .results
        .into_iter()
        .next()
        .ok_or("Pacote não encontrado no AUR")?;
    Ok(PackageDetails {
        download_size: None,
        installed_size: None,
        licenses: package.license,
        url: package.url,
        packager: None,
        build_date: None,
        depends_on: package.depends,
        optional_deps: package
            .opt_depends
            .iter()
            .filter_map(|value| optional_dep(value))
            .collect(),
        required_by: Vec::new(),
        aur: Some(AurInfo {
            pkgbase: package.package_base,
            maintainer: package.maintainer,
            out_of_date: package.out_of_date,
            last_modified: package.last_modified,
            num_votes: package.num_votes,
            popularity: package.popularity,
        }),
    })
}

fn aur_info_json(name: &str) -> Result<String, String> {
    let url = format!(
        "https://aur.archlinux.org/rpc/v5/info?arg[]={}",
        encode(name)
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    agent
        .get(&url)
        .call()
        .map_err(|error| format!("AUR: {error}"))?
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("Resposta AUR inválida: {error}"))
}

fn pacman_report(name: &str, flag: &str) -> Option<String> {
    output("pacman", &[flag, name]).ok()
}

/// Details for one package, from the sync database and, when installed, the local one.
pub fn package_details(package: &Package) -> Result<PackageDetails, String> {
    if !valid_name(&package.name) {
        return Err("Nome de pacote inválido".into());
    }
    if package.source == Source::Aur {
        let mut details = parse_aur_info_json(&aur_info_json(&package.name)?)?;
        if package.installed_version.is_some()
            && let Some(qi) = pacman_report(&package.name, "-Qi")
        {
            let local = parse_package_details_pacman(None, Some(&qi));
            details.installed_size = local.installed_size;
            details.required_by = local.required_by;
            for dependency in &mut details.optional_deps {
                if let Some(found) = local
                    .optional_deps
                    .iter()
                    .find(|found| found.package == dependency.package)
                {
                    dependency.installed = found.installed;
                }
            }
        }
        return Ok(details);
    }
    let qi = (package.installed_version.is_some() || package.source == Source::Local)
        .then(|| pacman_report(&package.name, "-Qi"))
        .flatten();
    let si = match &package.source {
        Source::Official(repo) if valid_name(repo) && !synthetic_repo(repo) => {
            pacman_report(&format!("{repo}/{}", package.name), "-Si")
        }
        _ => pacman_report(&package.name, "-Si"),
    };
    if qi.is_none() && si.is_none() {
        return Err(format!(
            "Não foi possível obter os detalhes de {}",
            package.name
        ));
    }
    Ok(parse_package_details_pacman(si.as_deref(), qi.as_deref()))
}

/// A validated `.desktop` entry, either by id or by an absolute path.
struct DesktopEntry {
    id: String,
    path: PathBuf,
}

fn desktop_entry(desktop_file: &str) -> Result<DesktopEntry, String> {
    let value = desktop_file.trim();
    if value.is_empty() || value.chars().any(char::is_control) || !value.ends_with(".desktop") {
        return Err("Aplicativo inválido".into());
    }
    let path = Path::new(value);
    if path.is_absolute() {
        if !value.starts_with(APPLICATIONS_DIR)
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
        {
            return Err("Aplicativo inválido".into());
        }
        let id = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Aplicativo inválido")?
            .to_owned();
        return Ok(DesktopEntry {
            id,
            path: path.to_path_buf(),
        });
    }
    if value.contains('/')
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-@".contains(&b))
    {
        return Err("Aplicativo inválido".into());
    }
    Ok(DesktopEntry {
        id: value.to_owned(),
        path: Path::new(APPLICATIONS_DIR).join(value),
    })
}

/// True for the `%u`, `%F` and similar desktop entry placeholders.
fn is_field_code(code: char) -> bool {
    "fFuUdDnNickvm".contains(code)
}

/// Splits a desktop `Exec=` line and drops the field codes it may contain.
fn parse_exec_command(exec: &str) -> Result<Vec<String>, String> {
    let mut argv: Vec<String> = Vec::new();
    let mut token: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(delimiter) => {
                if c == delimiter {
                    quote = None;
                } else if c == '\\' && delimiter == '"' {
                    match chars.next() {
                        Some(escaped) => token.get_or_insert_with(String::new).push(escaped),
                        None => break,
                    }
                } else {
                    token.get_or_insert_with(String::new).push(c);
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    token.get_or_insert_with(String::new);
                }
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        token.get_or_insert_with(String::new).push(escaped);
                    }
                }
                c if c.is_whitespace() => {
                    if let Some(value) = token.take()
                        && !value.is_empty()
                    {
                        argv.push(value);
                    }
                }
                c => token.get_or_insert_with(String::new).push(c),
            },
        }
    }
    if quote.is_some() {
        return Err("Comando de execução inválido".into());
    }
    if let Some(value) = token.take()
        && !value.is_empty()
    {
        argv.push(value);
    }
    let argv: Vec<String> = argv
        .into_iter()
        .filter_map(|argument| {
            let mut cleaned = String::new();
            let mut chars = argument.chars();
            while let Some(c) = chars.next() {
                if c == '%' {
                    match chars.next() {
                        Some('%') => cleaned.push('%'),
                        Some(code) if is_field_code(code) => {}
                        Some(other) => {
                            cleaned.push('%');
                            cleaned.push(other);
                        }
                        None => {}
                    }
                } else {
                    cleaned.push(c);
                }
            }
            (!cleaned.is_empty()).then_some(cleaned)
        })
        .collect();
    match argv.first() {
        Some(program) if !program.starts_with('-') => Ok(argv),
        _ => Err("Comando de execução inválido".into()),
    }
}

fn spawn_detached<S: AsRef<std::ffi::OsStr>>(program: &str, args: &[S]) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Não foi possível executar {program}: {error}"))?;
    // Reap the child so it never stays a zombie behind the render loop.
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Opens an installed application through its `.desktop` entry.
pub fn launch_app(desktop_file: &str) -> Result<(), String> {
    let entry = desktop_entry(desktop_file)?;
    if available("gtk-launch") {
        return spawn_detached("gtk-launch", &[entry.id.as_str()]);
    }
    if available("gio") {
        let path = entry.path.to_string_lossy().into_owned();
        return spawn_detached("gio", &["launch", path.as_str()]);
    }
    let text = fs::read_to_string(&entry.path)
        .map_err(|error| format!("Não foi possível ler {}: {error}", entry.path.display()))?;
    let exec = crate::icons::desktop_app(&text)
        .and_then(|app| app.exec)
        .ok_or("Aplicativo sem comando de execução")?;
    let argv = parse_exec_command(&exec)?;
    spawn_detached(argv[0].as_str(), &argv[1..])
}

/// Opens an http(s) link with the desktop handler.
pub fn open_url(url: &str) -> Result<(), String> {
    let value = url.trim();
    if !(value.starts_with("https://") || value.starts_with("http://"))
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Endereço inválido".into());
    }
    if !available("xdg-open") {
        return Err("Instale xdg-utils para abrir links".into());
    }
    spawn_detached("xdg-open", &[value])
}
fn transaction_lock() -> Result<fs::File, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME indisponível")?);
    let owner = fs::metadata(&home).map_err(|e| e.to_string())?.uid();
    let base = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));
    if !base.exists() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&base)
            .map_err(|e| e.to_string())?;
    }
    let metadata = fs::symlink_metadata(&base).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || metadata.uid() != owner {
        return Err("Diretório de transações inválido".into());
    }
    let directory = base.join("pacmanager");
    match fs::DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.to_string()),
    }
    let metadata = fs::symlink_metadata(&directory).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || metadata.uid() != owner || metadata.permissions().mode() & 0o077 != 0 {
        return Err("O diretório de transações deve ser privado".into());
    }
    let path = directory.join("transaction.lock");
    let file = match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !metadata.is_file()
                || metadata.uid() != owner
                || metadata.permissions().mode() & 0o077 != 0
            {
                return Err("Arquivo de bloqueio inválido".into());
            }
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .map_err(|e| e.to_string())?
        }
        Err(error) => return Err(error.to_string()),
    };
    file.try_lock()
        .map_err(|_| "Outra transação do PacManager está em andamento".to_owned())?;
    Ok(file)
}
fn read_plan(path: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("Não foi possível ler o plano: {error}"))?;
    match serde_json::from_str(&text) {
        Ok(plan) => Ok(plan),
        Err(error) => Err(format!("Plano de transação inválido: {error}")),
    }
}

/// Runs each planned command in order and stops at the first failure.
fn execute_plan(plan: &[(String, Vec<String>)]) -> i32 {
    let total = plan.len();
    for (index, (program, args)) in plan.iter().enumerate() {
        if total > 1 {
            println!("=== Etapa {}/{}: {} ===", index + 1, total, program);
        }
        let code = Command::new(program)
            .args(args)
            .status()
            .map(|status| status.code().unwrap_or(1))
            .unwrap_or(1);
        if code != 0 {
            if total > 1 {
                println!(
                    "\nEtapa {}/{} falhou com o código {code}.",
                    index + 1,
                    total
                );
            }
            return code;
        }
        if total > 1 && index + 1 < total {
            println!();
        }
    }
    0
}

fn write_status(path: &Path, code: i32) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(code.to_string().as_bytes())
}

/// Runs the plan under the transaction lock, records the exit code and waits for Enter.
fn run_helper(status_path: &str, plan: &[(String, Vec<String>)]) -> ! {
    let code = match transaction_lock() {
        Ok(lock) => {
            let code = execute_plan(plan);
            drop(lock);
            code
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    };
    if let Err(error) = write_status(Path::new(status_path), code) {
        eprintln!("Não foi possível registrar o resultado: {error}");
        std::process::exit(1);
    }
    println!("\nOperação finalizada (código {code}). Pressione Enter para fechar.");
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    std::process::exit(code);
}

/// Main calls this before opening the GUI. The terminal helper records the actual package-manager exit code.
pub fn transaction_helper(args: &[String]) -> bool {
    let Some(flag) = args.first().map(String::as_str) else {
        return false;
    };
    let plan = match flag {
        "--pacmanager-transaction-helper" => {
            if args.len() < 3 {
                std::process::exit(2);
            }
            vec![(args[2].clone(), args[3..].to_vec())]
        }
        "--pacmanager-transaction-plan" => {
            if args.len() < 3 {
                std::process::exit(2);
            }
            match read_plan(&args[2]) {
                Ok(plan) if !plan.is_empty() => plan,
                Ok(_) => {
                    eprintln!("Plano de transação vazio");
                    std::process::exit(2);
                }
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            }
        }
        _ => return false,
    };
    run_helper(&args[1], &plan)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn helper(name: &str) -> Helper {
        Helper {
            name: name.into(),
            installed: true,
        }
    }

    /// Commands for one operation with a fixed helper, so tests never read PATH.
    fn planned_with(op: &Operation, helper_name: &str) -> Vec<(String, Vec<String>)> {
        operation_commands_with(op, &helper(helper_name)).unwrap()
    }

    fn planned(op: &Operation) -> Vec<(String, Vec<String>)> {
        planned_with(op, "yay")
    }

    fn rejects(op: &Operation) -> bool {
        operation_commands_with(op, &helper("yay")).is_err()
    }

    /// Command line as the interface shows it, with a fixed AUR helper.
    fn line_with(op: &Operation, helper_name: &str) -> String {
        command_line(&operation_commands_with(op, &helper(helper_name)).unwrap()).unwrap()
    }

    fn installed(name: &str, source: Source) -> Package {
        let mut package = package(name, source);
        package.installed_version = Some("1".into());
        package
    }

    #[test]
    fn command_lines_name_the_exact_command_of_each_operation() {
        assert_eq!(
            line_with(
                &Operation::Install(package("firefox", Source::Official("extra".into()))),
                "yay"
            ),
            "sudo pacman -Syu extra/firefox"
        );
        assert_eq!(
            line_with(&Operation::Install(package("spotify", Source::Aur)), "yay"),
            "yay -S --aur --sudoloop spotify"
        );
        assert_eq!(
            line_with(&Operation::Remove(package("firefox", Source::Local)), "yay"),
            "sudo pacman -R firefox"
        );
        assert_eq!(
            line_with(
                &Operation::RemoveRecursive(package("firefox", Source::Local)),
                "yay"
            ),
            "sudo pacman -Rs firefox"
        );
        assert_eq!(line_with(&Operation::Upgrade, "yay"), "yay -Syu --sudoloop");
        // Sem auxiliar do AUR instalado, a atualização completa fica no pacman.
        let pacman_only = Helper {
            name: "yay".into(),
            installed: false,
        };
        assert_eq!(
            command_line(&operation_commands_with(&Operation::Upgrade, &pacman_only).unwrap())
                .unwrap(),
            "sudo pacman -Syu"
        );
        assert_eq!(
            line_with(&Operation::Update(installed("spotify", Source::Aur)), "yay"),
            "yay -S --aur --needed --sudoloop spotify"
        );
        // Etapas da fila, na ordem em que o terminal as executa.
        assert_eq!(
            line_with(
                &Operation::Batch {
                    install: vec![package("firefox", Source::Official("extra".into()))],
                    remove: vec![package("vlc", Source::Local)],
                    remove_recursive: true,
                },
                "yay"
            ),
            "sudo pacman -Syu extra/firefox && sudo pacman -Rs vlc"
        );
        assert_eq!(command_line(&[]), None);
    }

    fn single(op: &Operation) -> (String, Vec<String>) {
        let mut commands = planned(op);
        assert_eq!(commands.len(), 1, "a single command");
        commands.remove(0)
    }

    fn package(name: &str, source: Source) -> Package {
        Package {
            name: name.into(),
            display_name: name.into(),
            version: "1".into(),
            description: String::new(),
            source,
            installed_version: None,
            is_app: true,
            icon_path: None,
            aur_popularity: None,
            desktop_file: None,
        }
    }
    #[test]
    fn info_multiline() {
        let p = parse_info(
            "Name            : firefox\nVersion         : 1.2-1\nDescription     : Web browser\n                  continuation\n\n",
        );
        assert_eq!(p[0].name, "firefox");
        assert_eq!(p[0].description, "Web browser continuation");
    }
    #[test]
    fn aur_reply_preserves_popularity_and_votes() {
        let reply: AurReply = serde_json::from_str(
            r#"{"results":[
            {"Name":"obs-plugin","Version":"1","Description":null,"Popularity":2.5,"NumVotes":42},
            {"Name":"obs-other","Version":"1"}
        ]}"#,
        )
        .unwrap();
        assert_eq!(reply.results[0].popularity, 2.5);
        assert_eq!(reply.results[0].num_votes, 42);
        assert_eq!(reply.results[1].popularity, 0.0);
        assert_eq!(reply.results[1].num_votes, 0);
    }
    #[test]
    fn search_fixture() {
        let p = parse_search(
            "extra/firefox 1.2-1 [installed]\n    Web browser\n    Continued\ncore/bash 5.3\n    Shell\n",
        );
        assert_eq!(p.len(), 2);
        assert!(p[0].is_app);
        assert!(!p[1].is_app);
        assert_eq!(p[0].description, "Web browser Continued");
    }
    #[test]
    fn updates_fixture() {
        let (p, ignored) = parse_updates("firefox 1.0 -> 2.0\nwarning: ignored\n", true);
        assert_eq!(p.len(), 1);
        assert_eq!(ignored.len(), 0);
        assert_eq!(p[0].installed_version.as_deref(), Some("1.0"));
        assert_eq!(p[0].source, Source::Aur);
    }
    /// O `pacman.conf` manda ignorar alguns pacotes: eles vêm marcados e ficam
    /// fora da lista que a atualização do sistema vai cumprir.
    #[test]
    fn ignored_updates_stay_out_of_the_list() {
        let text = "firefox 1.0 -> 2.0\nlinux 6.1 -> 6.2 [ignored]\nglibc 2.38 -> 2.39 [ignored]\nvim 9.0 -> 9.1\n";
        let (p, ignored) = parse_updates(text, false);
        assert_eq!(
            p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["firefox", "vim"]
        );
        assert_eq!(
            ignored.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["linux", "glibc"]
        );
        assert_eq!(ignored[0].installed_version.as_deref(), Some("6.1"));
        assert_eq!(ignored[0].version, "6.2");
        assert_eq!(ignored[0].source, Source::Official("official".into()));
    }
    #[test]
    fn safe_names_and_encoding() {
        for n in ["--help", "a b", "$(id)", "a;id", ""] {
            assert!(!valid_name(n));
        }
        assert!(valid_name("libc++"));
        assert_eq!(encode("a/b &c"), "a%2Fb%20%26c");
    }
    #[test]
    fn installed_desktop_fixture() {
        assert_eq!(
            crate::icons::desktop_app_from_path_for_lang(
                Path::new("/usr/share/applications/firefox.desktop"),
                "[Desktop Entry]\nName=Firefox\nName[pt_BR]=Navegador Firefox\n[Desktop Action Test]\nName=Test",
                true,
            ),
            Some(crate::icons::DesktopApp {
                name: "Navegador Firefox".into(),
                icon: None,
                exec: None,
                desktop_id: Some("firefox.desktop".into()),
            })
        );
        assert_eq!(
            crate::icons::desktop_app("[Desktop Entry]\nName=Hidden\nNoDisplay=true"),
            None
        );
    }
    #[test]
    fn transaction_recipes_preserve_prompts() {
        let mut p = package("firefox", Source::Official("extra".into()));
        assert_eq!(
            single(&Operation::Install(p.clone())),
            (
                "sudo".into(),
                vec!["pacman".into(), "-Syu".into(), "extra/firefox".into()]
            )
        );
        assert_eq!(
            single(&Operation::Remove(p.clone())),
            (
                "sudo".into(),
                vec!["pacman".into(), "-R".into(), "firefox".into()]
            )
        );
        p.source = Source::Aur;
        assert_eq!(
            single(&Operation::Install(p.clone())),
            (
                "yay".into(),
                vec![
                    "-S".into(),
                    "--aur".into(),
                    "--sudoloop".into(),
                    "firefox".into()
                ]
            )
        );
        p.name = "--noconfirm".into();
        assert!(operation_commands_with(&Operation::Install(p), &helper("yay")).is_err());
    }

    /// Um único pacote oficial nunca é atualizado sozinho: `pacman -S repo/pkg`
    /// é uma atualização parcial, que o Arch não suporta. O AUR continua com a
    /// sua atualização por pacote.
    #[test]
    fn single_updates_only_exist_for_the_aur() {
        let (mut package, _) = parse_updates("firefox 1 -> 2", false);
        let package = package.remove(0);
        for source in [
            Source::Local,
            Source::Official("extra".into()),
            Source::Official("installed".into()),
            Source::Official("official".into()),
            Source::Official("extra;id".into()),
            Source::Official("--help".into()),
        ] {
            let mut package = package.clone();
            package.source = source.clone();
            let error = operation_commands_with(&Operation::Update(package), &helper("yay"))
                .expect_err("the official repositories have no single package update");
            if matches!(source, Source::Official(_)) {
                assert_eq!(
                    error,
                    "Pacotes dos repositórios oficiais são atualizados com a atualização do sistema"
                );
            }
        }
        let mut package = package;
        package.source = Source::Aur;
        assert_eq!(
            single(&Operation::Update(package.clone())),
            (
                "yay".into(),
                vec![
                    "-S".into(),
                    "--aur".into(),
                    "--needed".into(),
                    "--sudoloop".into(),
                    "firefox".into()
                ]
            )
        );
        package.installed_version = None;
        assert!(rejects(&Operation::Update(package.clone())));
        package.installed_version = Some("1".into());
        for name in ["--noconfirm", "a/b", "a;id", "$(id)"] {
            package.name = name.into();
            assert!(rejects(&Operation::Update(package.clone())));
        }
    }

    /// As atualizações escolhidas no AUR vão numa única transação do auxiliar.
    #[test]
    fn aur_updates_run_together_in_one_command() {
        let names = ["spotify", "visual-studio-code-bin", "brave-bin"];
        let packages: Vec<Package> = names
            .iter()
            .map(|name| installed(name, Source::Aur))
            .collect();
        assert_eq!(
            single(&Operation::UpdateAur(packages.clone())),
            (
                "yay".into(),
                vec![
                    "-S".into(),
                    "--aur".into(),
                    "--needed".into(),
                    "--sudoloop".into(),
                    "spotify".into(),
                    "visual-studio-code-bin".into(),
                    "brave-bin".into(),
                ]
            )
        );
        assert_eq!(
            line_with(&Operation::UpdateAur(packages.clone()), "paru"),
            "paru -S --aur --needed --sudoloop spotify visual-studio-code-bin brave-bin"
        );
        assert_eq!(
            operation_commands_with(&Operation::UpdateAur(packages), &helper("yay"))
                .expect("one command for every package")
                .len(),
            1
        );
        assert_eq!(
            operation_commands_with(&Operation::UpdateAur(Vec::new()), &helper("yay"))
                .expect_err("an empty selection has nothing to update"),
            "Nenhum pacote selecionado"
        );
        let official = installed("firefox", Source::Official("extra".into()));
        let aur = installed("spotify", Source::Aur);
        assert_eq!(
            operation_commands_with(
                &Operation::UpdateAur(vec![aur.clone(), official.clone()]),
                &helper("yay")
            )
            .expect_err("official packages update with the system"),
            "Somente pacotes do AUR podem ser atualizados juntos"
        );
        assert_eq!(
            operation_commands_with(
                &Operation::UpdateAur(vec![aur, package("brave-bin", Source::Aur)]),
                &helper("yay")
            )
            .expect_err("only installed packages have an update"),
            "Somente pacotes instalados podem ser atualizados"
        );
        let mut invalid = installed("spotify", Source::Aur);
        for name in ["--noconfirm", "a/b", "a;id", "$(id)"] {
            invalid.name = name.into();
            assert_eq!(
                operation_commands_with(
                    &Operation::UpdateAur(vec![invalid.clone()]),
                    &helper("yay")
                )
                .expect_err("package names are validated"),
                "Nome de pacote inválido"
            );
        }
    }

    #[test]
    fn recursive_removal_and_orphans() {
        assert_eq!(
            single(&Operation::RemoveRecursive(package(
                "firefox",
                Source::Official("extra".into())
            ))),
            (
                "sudo".into(),
                vec!["pacman".into(), "-Rs".into(), "firefox".into()]
            )
        );
        assert_eq!(
            single(&Operation::RemoveOrphans(vec!["a".into(), "libc++".into()])),
            (
                "sudo".into(),
                vec!["pacman".into(), "-Rns".into(), "a".into(), "libc++".into()]
            )
        );
        assert!(rejects(&Operation::RemoveOrphans(Vec::new())));
        assert!(rejects(&Operation::RemoveOrphans(vec![
            "--noconfirm".into()
        ])));
        assert!(rejects(&Operation::RemoveOrphans(vec!["a b".into()])));
        assert!(rejects(&Operation::RemoveRecursive(package(
            "a;id",
            Source::Official("extra".into())
        ))));
    }

    #[test]
    fn cache_cleaning_targets() {
        assert_eq!(
            single(&Operation::CleanCache(CacheTarget::PacmanKeepRecent)),
            ("sudo".into(), vec!["paccache".into(), "-r".into()])
        );
        // Antes do `pacman -Sc`, os diretórios de download interrompido, que ele
        // não consegue abrir e denuncia como erro.
        assert_eq!(
            planned(&Operation::CleanCache(CacheTarget::PacmanUnused)),
            vec![
                (
                    "sudo".to_owned(),
                    [
                        "find",
                        "/var/cache/pacman/pkg",
                        "-maxdepth",
                        "1",
                        "-name",
                        "download-*",
                        "-type",
                        "d",
                        "-empty",
                        "-mmin",
                        "+60",
                        "-delete",
                    ]
                    .map(String::from)
                    .to_vec()
                ),
                (
                    "sudo".to_owned(),
                    vec!["pacman".to_owned(), "-Sc".to_owned()]
                ),
            ]
        );
        assert_eq!(
            line_with(&Operation::CleanCache(CacheTarget::PacmanUnused), "yay"),
            "sudo find /var/cache/pacman/pkg -maxdepth 1 -name download-* -type d -empty -mmin +60 -delete && sudo pacman -Sc"
        );
        assert_eq!(
            planned_with(&Operation::CleanCache(CacheTarget::Aur), "paru"),
            vec![("paru".to_owned(), vec!["-Sc".to_owned()])]
        );
    }

    #[test]
    fn batch_runs_official_aur_and_removal_in_order() {
        let install = vec![
            package("firefox", Source::Official("extra".into())),
            package("ack", Source::Aur),
            package("bash", Source::Official("core".into())),
        ];
        let remove = vec![
            package("old-tool", Source::Local),
            package("legacy", Source::Official("extra".into())),
        ];
        assert_eq!(
            planned_with(
                &Operation::Batch {
                    install,
                    remove,
                    remove_recursive: false,
                },
                "paru"
            ),
            vec![
                (
                    "sudo".to_owned(),
                    vec![
                        "pacman".to_owned(),
                        "-Syu".to_owned(),
                        "extra/firefox".to_owned(),
                        "core/bash".to_owned()
                    ]
                ),
                (
                    "paru".to_owned(),
                    vec![
                        "-S".to_owned(),
                        "--aur".to_owned(),
                        "--sudoloop".to_owned(),
                        "ack".to_owned()
                    ]
                ),
                (
                    "sudo".to_owned(),
                    vec![
                        "pacman".to_owned(),
                        "-R".to_owned(),
                        "old-tool".to_owned(),
                        "legacy".to_owned()
                    ]
                ),
            ]
        );
        let mut commands = planned(&Operation::Batch {
            install: Vec::new(),
            remove: vec![package("legacy", Source::Official("extra".into()))],
            remove_recursive: true,
        });
        assert_eq!(commands.len(), 1);
        assert_eq!(commands.remove(0).1[1], "-Rs");
    }

    #[test]
    fn batch_rejects_invalid_input() {
        assert!(rejects(&Operation::Batch {
            install: Vec::new(),
            remove: Vec::new(),
            remove_recursive: false,
        }));
        assert!(rejects(&Operation::Batch {
            install: vec![package("firefox", Source::Local)],
            remove: Vec::new(),
            remove_recursive: false,
        }));
        assert!(rejects(&Operation::Batch {
            install: vec![package("--noconfirm", Source::Official("extra".into()))],
            remove: Vec::new(),
            remove_recursive: false,
        }));
        assert!(rejects(&Operation::Batch {
            install: vec![package("firefox", Source::Official("extra;id".into()))],
            remove: Vec::new(),
            remove_recursive: false,
        }));
        assert!(rejects(&Operation::Batch {
            install: Vec::new(),
            remove: vec![package("a b", Source::Official("extra".into()))],
            remove_recursive: false,
        }));
    }

    #[test]
    fn paru_is_used_when_preferred() {
        let mut p = package("obs-plugin", Source::Aur);
        assert_eq!(
            planned_with(&Operation::Install(p.clone()), "paru"),
            vec![(
                "paru".to_owned(),
                vec![
                    "-S".to_owned(),
                    "--aur".to_owned(),
                    "--sudoloop".to_owned(),
                    "obs-plugin".to_owned()
                ]
            )]
        );
        assert_eq!(
            planned_with(&Operation::Upgrade, "paru"),
            vec![(
                "paru".to_owned(),
                vec!["-Syu".to_owned(), "--sudoloop".to_owned()]
            )]
        );
        p.installed_version = Some("1".into());
        assert_eq!(
            planned_with(&Operation::Update(p), "paru"),
            vec![(
                "paru".to_owned(),
                vec![
                    "-S".to_owned(),
                    "--aur".to_owned(),
                    "--needed".to_owned(),
                    "--sudoloop".to_owned(),
                    "obs-plugin".to_owned()
                ]
            )]
        );
    }

    #[test]
    fn upgrade_without_any_helper_stays_on_pacman() {
        assert_eq!(
            operation_commands_with(
                &Operation::Upgrade,
                &Helper {
                    name: "yay".into(),
                    installed: false
                }
            )
            .unwrap(),
            vec![("sudo".into(), vec!["pacman".into(), "-Syu".into()])]
        );
    }

    #[test]
    fn aur_helper_resolution_prefers_settings_then_auto() {
        assert_eq!(aur_helper_for(Some("paru"), &["yay", "paru"]), "paru");
        assert_eq!(aur_helper_for(Some("yay"), &["yay", "paru"]), "yay");
        assert_eq!(aur_helper_for(Some("paru"), &["yay"]), "yay");
        assert_eq!(aur_helper_for(None, &["paru"]), "paru");
        assert_eq!(aur_helper_for(None, &["yay", "paru"]), "yay");
        assert_eq!(aur_helper_for(None, &[]), "yay");
        assert_eq!(aur_helper_for(Some("paru"), &[]), "paru");
        assert_eq!(aur_helper_for(Some("--help"), &["yay"]), "yay");
    }

    #[test]
    fn package_details_from_pacman_reports() {
        let si = "Repository      : extra\nName            : firefox\nVersion         : 120.0-1\nDescription     : Fast browser\nDownload Size   : 60.5 MiB\nInstalled Size  : 250.0 MiB\nPackager        : Arch <arch@example.org>\nBuild Date      : Tue 21 Nov 2023\nLicenses        : MPL2  GPL\nURL             : https://www.mozilla.org/firefox/\nDepends On      : bash  glibc  gtk3\nOptional Deps   : noto-fonts: better fonts\nConflicts With  : None\n";
        let qi = "Name            : firefox\nVersion         : 120.0-1\nInstalled Size  : 251.0 MiB\nPackager        : Arch <arch@example.org>\nBuild Date      : Tue 21 Nov 2023\nInstall Date    : Wed 22 Nov 2023\nLicenses        : MPL2  GPL\nDepends On      : bash  glibc  gtk3\nOptional Deps   : noto-fonts: better fonts [installed]\n                  ffmpeg: video playback\nRequired By     : None\n";
        let details = parse_package_details_pacman(Some(si), Some(qi));
        assert_eq!(details.download_size.as_deref(), Some("60.5 MiB"));
        assert_eq!(details.installed_size.as_deref(), Some("251.0 MiB"));
        assert_eq!(details.licenses, vec!["MPL2".to_owned(), "GPL".to_owned()]);
        assert_eq!(
            details.url.as_deref(),
            Some("https://www.mozilla.org/firefox/")
        );
        assert_eq!(details.packager.as_deref(), Some("Arch <arch@example.org>"));
        assert_eq!(details.build_date.as_deref(), Some("Tue 21 Nov 2023"));
        assert_eq!(
            details.depends_on,
            vec!["bash".to_owned(), "glibc".to_owned(), "gtk3".to_owned()]
        );
        assert!(details.required_by.is_empty());
        assert_eq!(
            details.optional_deps,
            vec![
                OptionalDep {
                    package: "noto-fonts".into(),
                    description: "better fonts".into(),
                    installed: true
                },
                OptionalDep {
                    package: "ffmpeg".into(),
                    description: "video playback".into(),
                    installed: false
                }
            ]
        );
        assert!(details.aur.is_none());

        let orphan = parse_package_details_pacman(
            None,
            Some(
                "Name            : glibc\nRequired By     : bash  firefox\nOptional Deps   : None\n",
            ),
        );
        assert_eq!(
            orphan.required_by,
            vec!["bash".to_owned(), "firefox".to_owned()]
        );
        assert!(orphan.optional_deps.is_empty());
        assert!(orphan.url.is_none());
        assert!(orphan.packager.is_none());
        assert!(orphan.download_size.is_none());
        assert_eq!(
            parse_package_details_pacman(
                Some("Name            : firefox\nURL             : None\n"),
                None
            ),
            PackageDetails::default()
        );
        assert_eq!(
            parse_package_details_pacman(None, None),
            PackageDetails::default()
        );
    }

    #[test]
    fn aur_info_json_covers_maintainer_out_of_date_and_optdepends() {
        let json = r#"{"resultcount":1,"results":[{
            "Name":"obs-plugin","PackageBase":"obs-plugin","Version":"1.2-1",
            "URL":"https://example.org","License":["GPL"],
            "Depends":["obs-studio","glibc"],"OptDepends":["ffmpeg: encoding","tk: gui"],
            "Maintainer":"someone","OutOfDate":1700000000,"LastModified":1700000100,
            "NumVotes":42,"Popularity":2.5
        }],"type":"multiinfo","version":5}"#;
        let details = parse_aur_info_json(json).unwrap();
        assert_eq!(details.licenses, vec!["GPL".to_owned()]);
        assert_eq!(details.url.as_deref(), Some("https://example.org"));
        assert_eq!(
            details.depends_on,
            vec!["obs-studio".to_owned(), "glibc".to_owned()]
        );
        assert_eq!(details.optional_deps.len(), 2);
        assert_eq!(details.optional_deps[0].package, "ffmpeg");
        assert_eq!(details.optional_deps[0].description, "encoding");
        assert!(!details.optional_deps[0].installed);
        assert!(details.required_by.is_empty());
        assert!(details.download_size.is_none());
        assert!(details.installed_size.is_none());
        let aur = details.aur.unwrap();
        assert_eq!(aur.pkgbase, "obs-plugin");
        assert_eq!(aur.maintainer.as_deref(), Some("someone"));
        assert_eq!(aur.out_of_date, Some(1700000000));
        assert_eq!(aur.last_modified, Some(1700000100));
        assert_eq!(aur.num_votes, 42);
        assert_eq!(aur.popularity, 2.5);

        let orphan = parse_aur_info_json(
            r#"{"results":[{"PackageBase":"abandoned","Maintainer":null,"OutOfDate":null}]}"#,
        )
        .unwrap();
        let aur = orphan.aur.unwrap();
        assert_eq!(aur.pkgbase, "abandoned");
        assert_eq!(aur.maintainer, None);
        assert_eq!(aur.out_of_date, None);
        assert_eq!(aur.num_votes, 0);
        assert_eq!(aur.popularity, 0.0);

        assert!(parse_aur_info_json(r#"{"results":[],"error":"Incorrect request type"}"#).is_err());
        assert!(parse_aur_info_json(r#"{"results":[]}"#).is_err());
        assert!(parse_aur_info_json("not json").is_err());
    }

    #[test]
    fn exec_command_strips_field_codes_and_quotes() {
        assert_eq!(
            parse_exec_command("firefox %u").unwrap(),
            vec!["firefox".to_owned()]
        );
        assert_eq!(
            parse_exec_command("sh -c \"echo hi\" %F").unwrap(),
            vec!["sh".to_owned(), "-c".to_owned(), "echo hi".to_owned()]
        );
        assert_eq!(
            parse_exec_command("code --new-window %f").unwrap(),
            vec!["code".to_owned(), "--new-window".to_owned()]
        );
        assert_eq!(
            parse_exec_command("steam -silent %U").unwrap(),
            vec!["steam".to_owned(), "-silent".to_owned()]
        );
        assert_eq!(
            parse_exec_command("env FOO=bar app %i %c %k").unwrap(),
            vec!["env".to_owned(), "FOO=bar".to_owned(), "app".to_owned()]
        );
        assert_eq!(
            parse_exec_command("flashpoint 'single quoted'").unwrap(),
            vec!["flashpoint".to_owned(), "single quoted".to_owned()]
        );
        assert!(parse_exec_command("%U").is_err());
        assert!(parse_exec_command("").is_err());
        assert!(parse_exec_command("--bad %u").is_err());
        assert!(parse_exec_command("app \"unterminated").is_err());
    }

    #[test]
    fn terminal_arguments_match_each_terminal() {
        assert!(terminal_args("kitty").is_empty());
        assert_eq!(terminal_args("foot"), &["-e"][..]);
        assert_eq!(terminal_args("ghostty"), &["-e"][..]);
        assert_eq!(terminal_args("alacritty"), &["-e"][..]);
        assert_eq!(terminal_args("konsole"), &["-e"][..]);
        assert_eq!(terminal_args("xterm"), &["-e"][..]);
        assert_eq!(terminal_args("wezterm"), &["start", "--"][..]);
        assert_eq!(terminal_args("xfce4-terminal"), &["-x"][..]);
        assert_eq!(terminal_args("gnome-terminal"), &["--wait", "--"][..]);
        // A custom `$TERMINAL` keeps the generic flag.
        assert_eq!(terminal_args("custom-terminal"), &["-e"][..]);
    }

    #[test]
    fn desktop_entry_validation_rejects_escaping_paths() {
        assert_eq!(
            desktop_entry("firefox.desktop").unwrap().id,
            "firefox.desktop"
        );
        assert_eq!(
            desktop_entry("/usr/share/applications/firefox.desktop")
                .unwrap()
                .id,
            "firefox.desktop"
        );
        assert_eq!(
            desktop_entry("  firefox.desktop  ").unwrap().id,
            "firefox.desktop"
        );
        for value in [
            "",
            "firefox",
            "../firefox.desktop",
            "sub/dir.desktop",
            "/etc/passwd.desktop",
            "/usr/share/applications/../../bin/x.desktop",
            "fire\rfox.desktop",
        ] {
            assert!(desktop_entry(value).is_err(), "accepted {value:?}");
        }
    }

    #[test]
    fn open_url_only_accepts_web_links() {
        for url in [
            "",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://example.org/a b",
            "https://example.org/a\nb",
            "ftp://example.org",
        ] {
            assert!(open_url(url).is_err(), "accepted {url:?}");
        }
    }

    #[test]
    fn read_only_process_timeout() {
        let started = Instant::now();
        assert!(run_bounded("/usr/bin/sleep", &["2"], Duration::from_millis(50)).is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn drains_both_large_pipes_without_deadlock() {
        // Test fixture only; production package commands never execute through a shell.
        let output = run_bounded(
            "/bin/sh",
            &[
                "-c",
                "head -c 262144 /dev/zero; head -c 262144 /dev/zero >&2",
            ],
            Duration::from_secs(2),
        )
        .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), 262144);
        assert_eq!(output.stderr.len(), 262144);
    }
    #[test]
    fn file_lock_rejects_concurrent_transaction() {
        let path = env::temp_dir().join(format!(
            "pacmanager-lock-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let second = fs::OpenOptions::new().write(true).open(&path).unwrap();
        first.try_lock().unwrap();
        assert!(second.try_lock().is_err());
        drop(first);
        // Another test may spawn a process while `first` is open: between fork
        // and exec the child shares the open file description, so the lock
        // outlives `drop(first)` until that child execs.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while second.try_lock().is_err() {
            assert!(
                std::time::Instant::now() < deadline,
                "the lock was not released"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(second);
        fs::remove_file(path).unwrap();
    }
}
