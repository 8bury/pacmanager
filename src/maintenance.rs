//! Read-only maintenance inspection: orphaned packages, package cache usage,
//! pacman history and leftover `.pacnew`/`.pacsave` files.
//!
//! Nothing here changes the system. Failures are collected as warnings so one
//! broken section never hides the others.

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
};

const PACMAN_LOG: &str = "/var/log/pacman.log";
const PACMAN_CACHE: &str = "/var/cache/pacman/pkg";
const CONFIG_ROOT: &str = "/etc";
/// Only the end of the log is read, so a large history stays cheap to load.
const LOG_TAIL: u64 = 512 * 1024;
const HISTORY_LIMIT: usize = 200;
const PACNEW_DEPTH: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrphanPackage {
    pub name: String,
    pub version: String,
    pub description: String,
    pub installed_size: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub pacman_bytes: u64,
    pub pacman_files: usize,
    pub aur_bytes: u64,
    pub aur_files: usize,
    pub has_paccache: bool,
    pub aur_cache_dirs: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryAction {
    Installed,
    Upgraded,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub date: String,
    pub time: String,
    pub action: HistoryAction,
    pub package: String,
    pub details: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacnewFile {
    pub path: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct MaintenanceReport {
    pub orphans: Vec<OrphanPackage>,
    pub cache: CacheStats,
    pub history: Vec<HistoryEntry>,
    pub pacnew_files: Vec<PacnewFile>,
    pub warnings: Vec<String>,
}

/// Cache inspection can fail per directory and still report what it found, so
/// it carries its own warnings instead of a single `Result`.
struct CacheScan {
    stats: CacheStats,
    warnings: Vec<String>,
}

/// Formats a byte count the way pacman tools print sizes: exact bytes below
/// 1 KiB, one decimal up to MiB and two decimals from GiB onwards.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit >= 3 {
        format!("{value:.2} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Reads a size printed by pacman, such as `35.79 MiB` or `1,5 GiB`, back into
/// bytes. Unknown units and garbage give `None`.
pub fn parse_size(text: &str) -> Option<u64> {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    const TIB: u64 = GIB * 1024;
    let text = text.trim();
    let end = text
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == ','))
        .unwrap_or(text.len());
    let number: f64 = text[..end].replace(',', ".").parse().ok()?;
    let factor = match text[end..].trim().to_ascii_lowercase().as_str() {
        "b" => 1,
        "kib" | "kb" => KIB,
        "mib" | "mb" => MIB,
        "gib" | "gb" => GIB,
        "tib" | "tb" => TIB,
        _ => return None,
    };
    Some((number * factor as f64).round() as u64)
}

/// Total installed size of the orphans; sizes that cannot be read count zero.
pub fn orphans_total(orphans: &[OrphanPackage]) -> u64 {
    orphans
        .iter()
        .filter_map(|package| parse_size(&package.installed_size))
        .sum()
}

/// Collects every section. The four lookups are independent, so the slow ones
/// run in parallel and the config scan happens on this thread.
pub fn load() -> MaintenanceReport {
    let (orphans, cache, history, pacnew) = thread::scope(|scope| {
        let orphans = scope.spawn(orphans);
        let cache = scope.spawn(cache_stats);
        let history = scope.spawn(history);
        let pacnew = pacnew_files();
        let cache = cache.join().unwrap_or_else(|_| CacheScan {
            stats: CacheStats::default(),
            warnings: vec!["Não foi possível medir o cache de pacotes".into()],
        });
        (joined(orphans), cache, joined(history), pacnew)
    });
    let mut report = MaintenanceReport {
        cache: cache.stats,
        warnings: cache.warnings,
        ..MaintenanceReport::default()
    };
    match orphans {
        Ok(packages) => report.orphans = packages,
        Err(error) => report.warnings.push(error),
    }
    match history {
        Ok(entries) => report.history = entries,
        Err(error) => report.warnings.push(error),
    }
    report.pacnew_files = pacnew;
    report
}

fn joined<T>(handle: thread::ScopedJoinHandle<'_, Result<T, String>>) -> Result<T, String> {
    handle
        .join()
        .unwrap_or_else(|_| Err("Consulta ao sistema falhou".into()))
}

fn run<I, S>(program: &str, args: I) -> Result<Output, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("Não foi possível executar {program}: {error}"))
}

fn failure(program: &str, output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.trim();
    if !message.is_empty() {
        return message.to_owned();
    }
    match output.status.code() {
        Some(code) => format!("{program} terminou com código {code}"),
        None => format!("{program} foi interrompido"),
    }
}

fn available(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|directory| directory.join(name).is_file()))
}

fn orphans() -> Result<Vec<OrphanPackage>, String> {
    let listing = run("pacman", ["-Qdtq"])?;
    let names: Vec<String> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if !listing.status.success() {
        // pacman exits with 1 and prints nothing when no package matches.
        let empty = listing.status.code() == Some(1) && names.is_empty();
        if !empty || !listing.stderr.is_empty() {
            return Err(format!(
                "Não foi possível listar pacotes órfãos: {}",
                failure("pacman", &listing)
            ));
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    if names
        .iter()
        .any(|name| name.starts_with('-') || name.chars().any(char::is_whitespace))
    {
        return Err("A lista de pacotes órfãos trouxe um nome inválido".into());
    }
    let mut args = vec!["-Qi".to_owned()];
    args.extend(names.iter().cloned());
    let details = run("pacman", &args)?;
    if !details.status.success() {
        return Err(format!(
            "Não foi possível detalhar os pacotes órfãos: {}",
            failure("pacman", &details)
        ));
    }
    Ok(parse_orphan_info(&String::from_utf8_lossy(&details.stdout)))
}

fn cache_stats() -> CacheScan {
    let mut scan = CacheScan {
        stats: CacheStats::default(),
        warnings: Vec::new(),
    };
    for path in aur_cache_paths() {
        let (bytes, files) = dir_usage(&path);
        scan.stats.aur_bytes += bytes;
        scan.stats.aur_files += files;
        scan.stats
            .aur_cache_dirs
            .push(path.to_string_lossy().into_owned());
    }
    let pacman = Path::new(PACMAN_CACHE);
    match fs::symlink_metadata(pacman) {
        Ok(metadata) if metadata.is_dir() => {
            let (bytes, files) = dir_usage(pacman);
            scan.stats.pacman_bytes = bytes;
            scan.stats.pacman_files = files;
        }
        Ok(_) => scan
            .warnings
            .push(format!("{PACMAN_CACHE} não é um diretório")),
        Err(error) => scan.warnings.push(format!(
            "Cache do pacman indisponível ({PACMAN_CACHE}): {error}"
        )),
    }
    scan.stats.has_paccache = available("paccache");
    scan
}

fn cache_home() -> Option<PathBuf> {
    if let Some(path) = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Some(path);
    }
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".cache"))
}

fn aur_cache_paths() -> Vec<PathBuf> {
    let Some(cache) = cache_home() else {
        return Vec::new();
    };
    [cache.join("yay"), cache.join("paru/clone")]
        .into_iter()
        .filter(|path| path.is_dir())
        .collect()
}

fn history() -> Result<Vec<HistoryEntry>, String> {
    let path = Path::new(PACMAN_LOG);
    let mut file = fs::File::open(path)
        .map_err(|error| format!("Log do pacman indisponível ({PACMAN_LOG}): {error}"))?;
    let length = file
        .metadata()
        .map_err(|error| format!("Log do pacman indisponível ({PACMAN_LOG}): {error}"))?
        .len();
    let offset = length.saturating_sub(LOG_TAIL);
    if offset > 0 {
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| format!("Log do pacman ilegível ({PACMAN_LOG}): {error}"))?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| format!("Log do pacman ilegível ({PACMAN_LOG}): {error}"))?;
    let text = String::from_utf8_lossy(&bytes);
    // A partial file read can start in the middle of a line; drop that entry.
    let text = if offset == 0 {
        text.as_ref()
    } else {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    };
    Ok(parse_pacman_log(text, HISTORY_LIMIT))
}

fn pacnew_files() -> Vec<PacnewFile> {
    if available("pacdiff")
        && let Ok(output) = run("pacdiff", ["-o"])
        && output.status.success()
    {
        let listing = String::from_utf8_lossy(&output.stdout);
        let mut files: Vec<PacnewFile> = listing
            .lines()
            .filter_map(|line| {
                let path = line.trim();
                let name = Path::new(path).file_name()?.to_str()?;
                Some(PacnewFile {
                    path: path.to_owned(),
                    kind: pacnew_kind(name)?.to_owned(),
                })
            })
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        return files;
    }
    scan_pacnew_in(Path::new(CONFIG_ROOT), PACNEW_DEPTH)
}

/// Splits a path into the file name and the directory that holds it.
pub fn split_path(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(0) => (&path[1..], "/"),
        Some(index) => (&path[index + 1..], &path[..index]),
        None => (path, ""),
    }
}

fn pacnew_kind(name: &str) -> Option<&'static str> {
    if name.ends_with(".pacnew") {
        Some("pacnew")
    } else if name.ends_with(".pacsave") {
        Some("pacsave")
    } else {
        None
    }
}

/// Reads pacman's log and keeps the newest entries first.
pub fn parse_pacman_log(text: &str, limit: usize) -> Vec<HistoryEntry> {
    // The log is append-only, oldest first, so reversing gives newest first.
    let mut entries: Vec<HistoryEntry> = text.lines().filter_map(parse_history_line).collect();
    entries.reverse();
    entries.truncate(limit);
    entries
}

fn parse_history_line(line: &str) -> Option<HistoryEntry> {
    let rest = line.strip_prefix('[')?;
    let (timestamp, rest) = rest.split_once(']')?;
    let (date, time) = split_timestamp(timestamp)?;
    let rest = rest.trim_start().strip_prefix("[ALPM]")?.trim_start();
    let (action, rest) = rest.split_once(char::is_whitespace)?;
    let action = match action {
        "installed" => HistoryAction::Installed,
        "upgraded" => HistoryAction::Upgraded,
        "removed" => HistoryAction::Removed,
        _ => return None,
    };
    let rest = rest.trim_start();
    let (package, details) = match rest.split_once(" (") {
        Some((package, details)) => (
            package.trim(),
            details.strip_suffix(')').unwrap_or(details).trim(),
        ),
        None => (rest, ""),
    };
    if package.is_empty() {
        return None;
    }
    Some(HistoryEntry {
        date,
        time,
        action,
        package: package.to_owned(),
        details: details.to_owned(),
    })
}

/// Accepts both `2025-06-14T10:22:31+0000` and the legacy `2025-06-14 10:22`.
fn split_timestamp(timestamp: &str) -> Option<(String, String)> {
    let (date, rest) = timestamp.split_once(['T', ' '])?;
    let date = date.trim();
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !digits {
        return None;
    }
    let time = rest.trim().get(..5)?;
    let bytes = time.as_bytes();
    if bytes[2] != b':' || !bytes[..2].iter().all(u8::is_ascii_digit) {
        return None;
    }
    if !bytes[3..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some((date.to_owned(), time.to_owned()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Version,
    Description,
    InstalledSize,
}

impl Field {
    fn from_key(key: &str) -> Option<Self> {
        match key {
            "Name" => Some(Self::Name),
            "Version" => Some(Self::Version),
            "Description" => Some(Self::Description),
            "Installed Size" => Some(Self::InstalledSize),
            _ => None,
        }
    }

    fn slot(self, package: &mut OrphanPackage) -> &mut String {
        match self {
            Self::Name => &mut package.name,
            Self::Version => &mut package.version,
            Self::Description => &mut package.description,
            Self::InstalledSize => &mut package.installed_size,
        }
    }
}

/// Parses `pacman -Qi` output for one or more packages, sorted by name.
pub fn parse_orphan_info(text: &str) -> Vec<OrphanPackage> {
    let mut packages: Vec<OrphanPackage> = Vec::new();
    let mut last: Option<Field> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        // Keys start at column zero; indented lines continue the previous value.
        if line.starts_with(char::is_whitespace) {
            if let (Some(package), Some(field)) = (packages.last_mut(), last) {
                let slot = field.slot(package);
                if !slot.is_empty() {
                    slot.push(' ');
                }
                slot.push_str(line.trim());
            }
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .map_or((line, ""), |(key, value)| (key.trim(), value.trim()));
        last = Field::from_key(key);
        let Some(field) = last else {
            continue;
        };
        if field == Field::Name {
            packages.push(OrphanPackage {
                name: String::new(),
                version: String::new(),
                description: String::new(),
                installed_size: String::new(),
            });
        }
        if let Some(package) = packages.last_mut() {
            let slot = field.slot(package);
            slot.clear();
            slot.push_str(value);
        }
    }
    packages.retain(|package| !package.name.is_empty());
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Walks a tree looking for `.pacnew` and `.pacsave` files. Symlinks are never
/// followed and unreadable directories are skipped.
pub fn scan_pacnew_in(root: &Path, max_depth: usize) -> Vec<PacnewFile> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    while let Some((directory, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                if depth < max_depth {
                    pending.push((path, depth + 1));
                }
                continue;
            }
            let Some(kind) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(pacnew_kind)
            else {
                continue;
            };
            found.push(PacnewFile {
                path: path.to_string_lossy().into_owned(),
                kind: kind.to_owned(),
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// Recursive size and file count of a directory, without following symlinks.
pub fn dir_usage(root: &Path) -> (u64, usize) {
    let Ok(metadata) = fs::symlink_metadata(root) else {
        return (0, 0);
    };
    if metadata.is_file() {
        return (metadata.len(), 1);
    }
    if !metadata.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0;
    let mut files = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                bytes += metadata.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// Fictional but plausible findings for `--demo`, so the screen can be reviewed
/// without touching the real system.
pub fn demo() -> MaintenanceReport {
    let orphan =
        |name: &str, version: &str, description: &str, installed_size: &str| OrphanPackage {
            name: name.into(),
            version: version.into(),
            description: description.into(),
            installed_size: installed_size.into(),
        };
    let entry = |date: &str, time: &str, action: HistoryAction, package: &str, details: &str| {
        HistoryEntry {
            date: date.into(),
            time: time.into(),
            action,
            package: package.into(),
            details: details.into(),
        }
    };
    MaintenanceReport {
        orphans: vec![
            orphan(
                "javascriptcoregtk-4.1",
                "2.48.2-1",
                "JavaScript Core engine from WebKit",
                "35.79 MiB",
            ),
            orphan(
                "libwpe",
                "1.16.1-1",
                "General-purpose library for WPE WebKit",
                "104.69 KiB",
            ),
            orphan(
                "wpebackend-fdo",
                "1.16.0-1",
                "Freedesktop.org backend for WPE WebKit",
                "226.87 KiB",
            ),
        ],
        cache: CacheStats {
            pacman_bytes: 1_503_238_554,
            pacman_files: 96,
            aur_bytes: 440_401_920,
            aur_files: 148,
            has_paccache: true,
            aur_cache_dirs: vec!["/home/usuario/.cache/yay".into()],
        },
        history: vec![
            entry(
                "2025-06-14",
                "10:22",
                HistoryAction::Installed,
                "mpv",
                "0.40.0-3",
            ),
            entry(
                "2025-06-14",
                "10:20",
                HistoryAction::Upgraded,
                "ffmpeg",
                "2:7.1.1-1 -> 2:7.1.1-2",
            ),
            entry(
                "2025-06-14",
                "10:19",
                HistoryAction::Upgraded,
                "linux",
                "6.15.2.arch1-1 -> 6.15.3.arch1-1",
            ),
            entry(
                "2025-06-14",
                "09:48",
                HistoryAction::Removed,
                "python-pyelftools",
                "0.31-1",
            ),
            entry(
                "2025-06-13",
                "18:05",
                HistoryAction::Installed,
                "obs-studio",
                "31.0.3-1",
            ),
            entry(
                "2025-06-13",
                "18:02",
                HistoryAction::Upgraded,
                "gimp",
                "3.0.2-1 -> 3.0.4-1",
            ),
            entry(
                "2025-06-13",
                "17:59",
                HistoryAction::Upgraded,
                "firefox",
                "139.0.1-1 -> 139.0.4-1",
            ),
            entry(
                "2025-06-13",
                "17:41",
                HistoryAction::Removed,
                "qt5-tools",
                "5.15.16-1",
            ),
        ],
        pacnew_files: vec![
            PacnewFile {
                path: "/etc/mkinitcpio.conf.pacnew".into(),
                kind: "pacnew".into(),
            },
            PacnewFile {
                path: "/etc/pacman.conf.pacnew".into(),
                kind: "pacnew".into(),
            },
        ],
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[2025-06-13T17:41:02+0000] [PACMAN] Running 'pacman -Syu'
[2025-06-13T17:41:09+0000] [ALPM] upgraded firefox (139.0.1-1 -> 139.0.4-1)
[2025-06-13T17:42:10+0000] [ALPM] installed obs-studio (31.0.3-1)
[2025-06-14T09:48:11+0000] [ALPM] removed qt5-tools (5.15.16-1)
[2025-06-14 10:19] [ALPM] upgraded linux (6.15.2.arch1-1 -> 6.15.3.arch1-1)
[2025-06-14T10:22:31+0000] [ALPM] installed mpv (0.40.0-3)
";

    const INFO: &str = "\
Name            : python-pyelftools
Version         : 0.31-1
Description     : Python library for analyzing ELF files
                  and debugging information
Installed Size  : 2.34 MiB

Name            : libwpe
Version         : 1.16.1-1
Description     : General-purpose library for WPE WebKit
Installed Size  : 104.69 KiB
";

    fn temp_root(name: &str) -> PathBuf {
        let root = env::temp_dir().join(format!(
            "pacmanager-maintenance-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn formats_bytes_across_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(14_540), "14.2 KiB");
        assert_eq!(format_bytes(327_575_142), "312.4 MiB");
        assert_eq!(format_bytes(1_073_741_824), "1.00 GiB");
        assert_eq!(format_bytes(2_308_544_921), "2.15 GiB");
    }

    #[test]
    fn parses_history_newest_first() {
        let entries = parse_pacman_log(LOG, 200);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].package, "mpv");
        assert_eq!(entries[0].date, "2025-06-14");
        assert_eq!(entries[0].time, "10:22");
        assert_eq!(entries[0].action, HistoryAction::Installed);
        assert_eq!(entries[0].details, "0.40.0-3");
        assert_eq!(entries[1].package, "linux");
        assert_eq!(entries[1].time, "10:19");
        assert_eq!(entries[1].action, HistoryAction::Upgraded);
        assert_eq!(entries[1].details, "6.15.2.arch1-1 -> 6.15.3.arch1-1");
        assert_eq!(entries[2].action, HistoryAction::Removed);
        assert_eq!(entries[2].details, "5.15.16-1");
        assert_eq!(entries[4].package, "firefox");
        assert_eq!(entries[4].date, "2025-06-13");
        assert_eq!(entries[4].details, "139.0.1-1 -> 139.0.4-1");
    }

    #[test]
    fn history_limit_keeps_the_newest_entries() {
        let entries = parse_pacman_log(LOG, 2);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].package, "mpv");
        assert_eq!(entries[1].package, "linux");
        assert!(parse_pacman_log(LOG, 0).is_empty());
        assert!(parse_pacman_log("sem data nem ação\n", 10).is_empty());
    }

    #[test]
    fn parses_orphan_info_with_multiline_descriptions() {
        let packages = parse_orphan_info(INFO);
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name, "libwpe");
        assert_eq!(packages[0].version, "1.16.1-1");
        assert_eq!(packages[0].installed_size, "104.69 KiB");
        assert_eq!(packages[1].name, "python-pyelftools");
        assert_eq!(
            packages[1].description,
            "Python library for analyzing ELF files and debugging information"
        );
        assert_eq!(packages[1].installed_size, "2.34 MiB");
        assert!(parse_orphan_info("").is_empty());
    }

    #[test]
    fn scans_pacnew_and_pacsave_within_depth() {
        let root = temp_root("pacnew");
        fs::write(root.join("pacman.conf.pacnew"), "").unwrap();
        fs::write(root.join("locale.pacsave"), "").unwrap();
        fs::write(root.join("notes.txt"), "").unwrap();
        let deep = root.join("a/b/c/d/e");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("deep.pacnew"), "").unwrap();
        fs::create_dir_all(deep.join("f")).unwrap();
        fs::write(deep.join("f/too-deep.pacnew"), "").unwrap();

        let found = scan_pacnew_in(&root, PACNEW_DEPTH);
        let expected = vec![
            root.join("a/b/c/d/e/deep.pacnew")
                .to_string_lossy()
                .into_owned(),
            root.join("locale.pacsave").to_string_lossy().into_owned(),
            root.join("pacman.conf.pacnew")
                .to_string_lossy()
                .into_owned(),
        ];
        let paths: Vec<String> = found.iter().map(|file| file.path.clone()).collect();
        assert_eq!(paths, expected);
        assert_eq!(found[0].kind, "pacnew");
        assert_eq!(found[1].kind, "pacsave");

        let shallow = scan_pacnew_in(&root, 0);
        assert_eq!(shallow.len(), 2);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn dir_usage_sums_regular_files_only() {
        let root = temp_root("usage");
        fs::write(root.join("one"), vec![1u8; 1000]).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/two"), vec![2u8; 24]).unwrap();

        assert_eq!(dir_usage(&root), (1024, 2));
        assert_eq!(dir_usage(&root.join("one")), (1000, 1));
        assert_eq!(dir_usage(&root.join("missing")), (0, 0));

        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn dir_usage_does_not_follow_symlinks() {
        let root = temp_root("symlink");
        fs::write(root.join("real"), vec![3u8; 500]).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();

        assert_eq!(dir_usage(&root), (500, 1));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn demo_looks_like_a_real_report() {
        let report = demo();
        assert_eq!(report.orphans.len(), 3);
        assert_eq!(report.history.len(), 8);
        assert_eq!(report.pacnew_files.len(), 2);
        assert!(report.warnings.is_empty());
        assert_eq!(format_bytes(report.cache.pacman_bytes), "1.40 GiB");
        assert_eq!(format_bytes(report.cache.aur_bytes), "420.0 MiB");
        assert!(report.history[0].date >= report.history[7].date);
    }

    #[test]
    fn parses_sizes_printed_by_pacman() {
        assert_eq!(parse_size("512 B"), Some(512));
        assert_eq!(parse_size("104.69 KiB"), Some(107_203));
        assert_eq!(parse_size("35.79 MiB"), Some(37_528_535));
        assert_eq!(parse_size("1,5 GiB"), Some(1_610_612_736));
        assert_eq!(parse_size("2.00 GiB"), Some(2_147_483_648));
        assert_eq!(parse_size(" 1024 KB "), Some(1_048_576));
        assert_eq!(parse_size("1 TiB"), Some(1_099_511_627_776));
        assert_eq!(parse_size("garbage"), None);
        assert_eq!(parse_size(""), None);
        assert_eq!(parse_size("12"), None);
        assert_eq!(parse_size("12 parsecs"), None);
        assert_eq!(format_bytes(parse_size("35.79 MiB").unwrap()), "35.8 MiB");
    }

    #[test]
    fn orphans_total_sums_the_installed_sizes() {
        let report = demo();
        // 35.79 MiB + 104.69 KiB + 226.87 KiB
        assert_eq!(
            orphans_total(&report.orphans),
            37_528_535 + 107_203 + 232_315
        );
        assert_eq!(orphans_total(&[]), 0);
        let unreadable = OrphanPackage {
            name: "x".into(),
            version: "1-1".into(),
            description: String::new(),
            installed_size: "?".into(),
        };
        assert_eq!(orphans_total(&[unreadable]), 0);
    }

    #[test]
    fn splits_paths_into_name_and_directory() {
        assert_eq!(
            split_path("/etc/pacman.conf.pacnew"),
            ("pacman.conf.pacnew", "/etc")
        );
        assert_eq!(
            split_path("/mkinitcpio.conf.pacnew"),
            ("mkinitcpio.conf.pacnew", "/")
        );
        assert_eq!(split_path("pacman.conf.pacnew"), ("pacman.conf.pacnew", ""));
        assert_eq!(split_path("/etc/"), ("", "/etc"));
    }
}
