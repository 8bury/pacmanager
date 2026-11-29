//! Official Arch Linux news, highlighting items published after the last upgrade.
//!
//! The feed is fetched from archlinux.org, cached for six hours and compared
//! against the timestamp of the last full system upgrade in `/var/log/pacman.log`
//! so the interface can warn about manual interventions the user has not seen yet.
use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const FEED_URL: &str = "https://archlinux.org/feeds/news/";
const PACMAN_LOG: &str = "/var/log/pacman.log";
const FRESH: Duration = Duration::from_secs(6 * 60 * 60);
const TIMEOUT: Duration = Duration::from_secs(15);
const LIMIT: usize = 2 * 1024 * 1024;
const MAX_ITEMS: usize = 10;
const SUMMARY_CHARS: usize = 220;
const RECENT_SECONDS: i64 = 30 * 24 * 60 * 60;
/// Entities decoded after HTML tags are stripped. `&amp;` stays last so that a
/// doubly escaped ampersand is not turned into markup.
const ENTITIES: &[(&str, &str)] = &[
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&quot;", "\""),
    ("&#39;", "'"),
    ("&apos;", "'"),
    ("&nbsp;", " "),
    ("&amp;", "&"),
];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub link: String,
    pub published: String,
    pub timestamp: i64,
    pub summary: String,
    pub is_new: bool,
}
#[derive(Clone, Debug, Default)]
pub struct NewsFeed {
    pub items: Vec<NewsItem>,
    pub last_upgrade_timestamp: Option<i64>,
    pub warning: Option<String>,
}

pub fn load() -> Result<NewsFeed, String> {
    let path = cache_path();
    let old = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<NewsItem>>(&bytes).ok());
    let (mut items, warning) = match old {
        Some(cached) if is_fresh(&path) => (cached, None),
        old => match fetch() {
            Ok(items) => {
                let mut warning = None;
                if let Err(error) = serde_json::to_vec(&items)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| write_cache(&path, &bytes))
                {
                    warning = Some(format!(
                        "Não foi possível guardar as notícias do Arch: {error}"
                    ));
                }
                (items, warning)
            }
            Err(error) => match old {
                Some(cached) => (
                    cached,
                    Some(format!(
                        "Notícias do Arch: usando cache antigo, atualização indisponível ({error})"
                    )),
                ),
                None => return Err(format!("Notícias do Arch indisponíveis: {error}")),
            },
        },
    };
    let last_upgrade = last_system_upgrade_timestamp(Path::new(PACMAN_LOG));
    mark_new(&mut items, last_upgrade, unix_now());
    items.truncate(MAX_ITEMS);
    Ok(NewsFeed {
        items,
        last_upgrade_timestamp: last_upgrade,
        warning,
    })
}

pub fn parse_rss(xml: &str) -> Result<Vec<NewsItem>, String> {
    let document = roxmltree::Document::parse(xml).map_err(|e| format!("RSS inválido: {e}"))?;
    let mut items = Vec::new();
    for node in document.descendants().filter(|n| n.has_tag_name("item")) {
        let link = element_text(&node, "link");
        if !(link.starts_with("https://") || link.starts_with("http://")) {
            continue;
        }
        let raw_date = element_text(&node, "pubDate");
        let (timestamp, published) = match parse_rfc2822(&raw_date) {
            Some(timestamp) => (timestamp, format_date(timestamp)),
            None => (0, raw_date.trim().to_string()),
        };
        items.push(NewsItem {
            title: collapse(&decode_entities(&element_text(&node, "title"))),
            link,
            published,
            timestamp,
            summary: summary_text(&element_text(&node, "description")),
            is_new: false,
        });
    }
    if items.is_empty() {
        return Err("Feed de notícias do Arch sem itens válidos".into());
    }
    items.sort_by_key(|item| Reverse(item.timestamp));
    Ok(items)
}

pub fn last_system_upgrade_timestamp(log_path: &Path) -> Option<i64> {
    let log = String::from_utf8_lossy(&fs::read(log_path).ok()?).into_owned();
    let mut fallback = None;
    for line in log.rsplit('\n') {
        if line.is_empty() {
            continue;
        }
        let Some(timestamp) = parse_pacman_timestamp(line) else {
            continue;
        };
        if line.contains("starting full system upgrade") {
            return Some(timestamp);
        }
        if fallback.is_none() && line.contains("[ALPM] upgraded ") {
            fallback = Some(timestamp);
        }
    }
    fallback
}

pub fn demo() -> NewsFeed {
    let now = unix_now();
    let fresh = now - 2 * 86_400;
    let old = now - 40 * 86_400;
    NewsFeed {
        items: vec![
            NewsItem {
                title: "Manual intervention required before upgrading pacman".into(),
                link: "https://archlinux.org/news/manual-intervention-required-before-upgrading-pacman/"
                    .into(),
                published: format_date(fresh),
                timestamp: fresh,
                summary: "The pacman package now requires a manual step before the upgrade: \
                          run pacman-key --init and pacman-key --populate archlinux, then reboot \
                          before installing anything else."
                    .into(),
                is_new: true,
            },
            NewsItem {
                title: "Arch Linux ISO images now include archiso 78".into(),
                link: "https://archlinux.org/news/arch-linux-iso-images-now-include-archiso-78/"
                    .into(),
                published: format_date(old),
                timestamp: old,
                summary: "Monthly ISO images are rebuilt with the latest archiso release, which \
                          changes the default boot entries and the installed keyring."
                    .into(),
                is_new: false,
            },
        ],
        last_upgrade_timestamp: Some(now - 10 * 86_400),
        warning: None,
    }
}

fn fetch() -> Result<Vec<NewsItem>, String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .new_agent();
    let mut response = agent.get(FEED_URL).call().map_err(|e| e.to_string())?;
    let body = response
        .body_mut()
        .with_config()
        .limit(LIMIT as u64)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    let xml = String::from_utf8(body).map_err(|e| e.to_string())?;
    parse_rss(&xml)
}

fn mark_new(items: &mut [NewsItem], last_upgrade: Option<i64>, now: i64) {
    let recent = now - RECENT_SECONDS;
    for item in items {
        item.is_new = item.timestamp > 0
            && match last_upgrade {
                Some(timestamp) => item.timestamp > timestamp,
                None => item.timestamp >= recent,
            };
    }
}

fn cache_path() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("pacmanager")
        .join("arch-news-v1.json")
}

fn is_fresh(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < FRESH)
}

fn write_cache(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("Cache inválido")?).map_err(|e| e.to_string())?;
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    fs::rename(temp, path).map_err(|e| e.to_string())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn element_text(node: &roxmltree::Node<'_, '_>, tag: &str) -> String {
    let Some(child) = node.children().find(|c| c.has_tag_name(tag)) else {
        return String::new();
    };
    match child.text() {
        Some(text) => text.trim().to_string(),
        None => {
            let parts: Vec<&str> = child
                .descendants()
                .filter_map(|n| n.text())
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect();
            parts.join(" ")
        }
    }
}

fn summary_text(raw: &str) -> String {
    truncate(&collapse(&decode_entities(&strip_tags(raw))))
}

fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
            }
        } else if c == '<' {
            in_tag = true;
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = text.to_string();
    for (entity, value) in ENTITIES {
        if out.contains(entity) {
            out = out.replace(entity, value);
        }
    }
    out
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate(text: &str) -> String {
    if text.chars().count() <= SUMMARY_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(SUMMARY_CHARS).collect();
    let cut = match cut.rsplit_once(' ') {
        Some((head, _)) if head.chars().count() >= SUMMARY_CHARS / 2 => head.to_string(),
        _ => cut,
    };
    format!("{}...", cut.trim_end())
}

fn parse_rfc2822(raw: &str) -> Option<i64> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let skip = tokens.first().is_some_and(|first| {
        first.ends_with(',') || !first.as_bytes().first().is_some_and(u8::is_ascii_digit)
    });
    let tokens = if skip { &tokens[1..] } else { &tokens[..] };
    if tokens.len() < 4 {
        return None;
    }
    let day: i64 = tokens[0].parse().ok()?;
    let month = month_number(tokens[1])?;
    let year: i64 = tokens[2].parse().ok()?;
    let (hour, minute, second) = parse_clock(tokens[3])?;
    let offset = match tokens.get(4) {
        Some(token) => parse_offset(token)?,
        None => 0,
    };
    Some(epoch_seconds(year, month, day, hour, minute, second)? - offset)
}

fn parse_pacman_timestamp(line: &str) -> Option<i64> {
    let inner = line.trim_start().strip_prefix('[')?.split_once(']')?.0;
    let (date, rest) = inner.split_once(['T', ' '])?;
    let (year, month, day) = parse_iso_date(date)?;
    let (clock, offset) = match rest.find(['+', '-']) {
        Some(index) => (&rest[..index], parse_offset(&rest[index..])?),
        None => (rest, 0),
    };
    let (hour, minute, second) = parse_clock(clock)?;
    Some(epoch_seconds(year, month, day, hour, minute, second)? - offset)
}

fn parse_iso_date(raw: &str) -> Option<(i64, i64, i64)> {
    let (year, rest) = raw.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    Some((year.parse().ok()?, month.parse().ok()?, day.parse().ok()?))
}

fn parse_clock(raw: &str) -> Option<(i64, i64, i64)> {
    let mut parts = raw.split(':');
    let hour = parts.next()?.parse().ok()?;
    let minute = parts.next()?.parse().ok()?;
    let second = match parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some((hour, minute, second))
}

fn parse_offset(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("GMT") || raw.eq_ignore_ascii_case("UTC") || raw == "Z" {
        return Some(0);
    }
    let sign = match raw.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = raw[1..].chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 4 {
        return None;
    }
    let hours: i64 = digits[..2].parse().ok()?;
    let minutes: i64 = digits[2..].parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3_600 + minutes * 60))
}

fn month_number(raw: &str) -> Option<i64> {
    let name = raw.get(..3)?.to_ascii_lowercase();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    months
        .iter()
        .position(|m| *m == name.as_str())
        .map(|index| index as i64 + 1)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn epoch_seconds(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<i64> {
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days since 1970-01-01, from Howard Hinnant's civil calendar algorithms.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn format_date(epoch: i64) -> String {
    let (year, month, day) = civil_from_days(epoch.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0">
  <channel>
    <title>Arch Linux News</title>
    <description>Recent news</description>
    <item>
      <title>Manual intervention required for pacman 7.0 &amp; keyring</title>
      <link>https://archlinux.org/news/manual-intervention-pacman-7/</link>
      <pubDate>Mon, 16 Nov 2026 14:30:00 +0000</pubDate>
      <description>&lt;p&gt;The &lt;code&gt;pacman&lt;/code&gt; package needs a manual step:
        run &lt;b&gt;pacman-key --init&lt;/b&gt; &amp;amp; then reboot.&lt;/p&gt;</description>
    </item>
    <item>
      <title>Keyring update</title>
      <link>http://archlinux.org/news/keyring-update/</link>
      <pubDate>Fri, 20 Dec 2024 23:45:00 -0300</pubDate>
      <description>Plain summary with&amp;nbsp;spaces</description>
    </item>
    <item>
      <title>Broken link</title>
      <link>javascript:alert(1)</link>
      <pubDate>Fri, 20 Dec 2024 23:45:00 -0300</pubDate>
      <description>ignored</description>
    </item>
    <item>
      <title>No date</title>
      <link>https://archlinux.org/news/no-date/</link>
      <description>Kept raw</description>
    </item>
  </channel>
</rss>"#;

    fn temp_log(name: &str, content: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("pacmanager-news-{name}-{}.log", std::process::id()));
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn parses_rss_items_with_html_and_offsets() {
        let items = parse_rss(FEED).unwrap();
        assert_eq!(items.len(), 3);
        let newest = &items[0];
        assert_eq!(
            newest.title,
            "Manual intervention required for pacman 7.0 & keyring"
        );
        assert_eq!(
            newest.link,
            "https://archlinux.org/news/manual-intervention-pacman-7/"
        );
        assert_eq!(newest.published, "2026-11-16");
        assert_eq!(newest.timestamp, 1_794_839_400);
        assert_eq!(
            newest.summary,
            "The pacman package needs a manual step: run pacman-key --init & then reboot."
        );
        assert!(!newest.is_new);

        let second = items.iter().find(|i| i.title == "Keyring update").unwrap();
        assert_eq!(second.published, "2024-12-21");
        assert_eq!(second.timestamp, 1_734_749_100);
        assert_eq!(second.summary, "Plain summary with spaces");

        let undated = items.iter().find(|i| i.title == "No date").unwrap();
        assert_eq!(undated.timestamp, 0);
        assert!(undated.published.is_empty());
        assert!(items.iter().all(|i| i.title != "Broken link"));
        assert!(items[0].timestamp >= items[items.len() - 1].timestamp);
    }

    #[test]
    fn rejects_feed_without_valid_items() {
        assert!(parse_rss("<rss><channel></channel></rss>").is_err());
        assert!(parse_rss("not xml").is_err());
    }

    #[test]
    fn summary_is_stripped_collapsed_and_char_safe() {
        let long = format!(
            "<p>{}</p><script>alert(1)</script>",
            "ação e coração ".repeat(40)
        );
        let text = summary_text(&long);
        assert!(!text.contains('<'));
        assert!(!text.contains("alert"));
        assert!(text.ends_with("..."));
        assert!(text.chars().count() <= SUMMARY_CHARS + 3);
        assert!(text.chars().count() > SUMMARY_CHARS - 30);
        assert_eq!(summary_text("  a\n\t b  "), "a b");
    }

    #[test]
    fn parses_rfc2822_dates() {
        assert_eq!(
            parse_rfc2822("Mon, 16 Nov 2026 14:30:00 +0000"),
            Some(1_794_839_400)
        );
        assert_eq!(
            parse_rfc2822("Fri, 20 Dec 2024 23:45:00 -0300"),
            Some(1_734_749_100)
        );
        assert_eq!(
            parse_rfc2822("Sat, 16 Nov 2026 14:30:00 GMT"),
            Some(1_794_839_400)
        );
        assert_eq!(
            parse_rfc2822("Wed, 16 Nov 2026 12:30 UTC"),
            Some(1_794_832_200)
        );
        assert_eq!(parse_rfc2822("garbage"), None);
        assert_eq!(parse_rfc2822("Mon, 32 Nov 2026 14:30:00 +0000"), None);
    }

    #[test]
    fn parses_pacman_log_timestamps() {
        assert_eq!(
            parse_pacman_timestamp("[2024-02-29T12:00:00+0000] [PACMAN] upgrade"),
            Some(1_709_208_000)
        );
        assert_eq!(
            parse_pacman_timestamp("[2024-02-29T12:00:00-0300] [PACMAN] upgrade"),
            Some(1_709_208_000 + 3 * 3_600)
        );
        assert_eq!(
            parse_pacman_timestamp("[2024-03-01 08:15] [PACMAN] starting full system upgrade"),
            Some(1_709_280_900)
        );
        assert_eq!(parse_pacman_timestamp("no timestamp here"), None);
        assert_eq!(parse_pacman_timestamp("[2023-02-29T00:00:00+0000] x"), None);
    }

    #[test]
    fn leap_year_math_is_exact() {
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2100));
        assert!(is_leap_year(2000));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(epoch_seconds(2024, 2, 29, 0, 0, 0), Some(1_709_164_800));
        assert_eq!(format_date(1_709_164_800), "2024-02-29");
        assert_eq!(format_date(1_794_839_400), "2026-11-16");
        assert_eq!(format_date(0), "1970-01-01");
    }

    #[test]
    fn last_upgrade_prefers_full_upgrade_line() {
        let path = temp_log(
            "full",
            "[2024-01-01T10:00:00+0000] [ALPM] upgraded foo (1.0-1 -> 1.1-1)\n\
             [2024-01-02T10:00:00+0000] [PACMAN] starting full system upgrade\n\
             [2024-01-03T10:00:00+0000] [ALPM] upgraded bar (2.0-1 -> 2.1-1)\n\
             [2024-01-04T10:00:00+0000] [PACMAN] starting full system upgrade\n\
             [2024-01-05T10:00:00+0000] [ALPM] upgraded baz (3.0-1 -> 3.1-1)\n",
        );
        assert_eq!(last_system_upgrade_timestamp(&path), Some(1_704_362_400));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn last_upgrade_falls_back_to_alpm_upgraded() {
        let path = temp_log(
            "alpm",
            "[2024-01-03T10:00:00+0000] [ALPM] upgraded bar (2.0-1 -> 2.1-1)\n\
             [2024-01-05T10:00:00+0000] [ALPM] upgraded baz (3.0-1 -> 3.1-1)\n",
        );
        assert_eq!(last_system_upgrade_timestamp(&path), Some(1_704_448_800));
        fs::remove_file(path).unwrap();
        assert_eq!(
            last_system_upgrade_timestamp(Path::new("/nonexistent/pacman.log")),
            None
        );
    }

    #[test]
    fn marks_new_items_after_last_upgrade() {
        let mut items = parse_rss(FEED).unwrap();
        mark_new(&mut items, Some(1_800_000_000), 1_800_000_000);
        assert!(items.iter().all(|i| !i.is_new));

        mark_new(&mut items, Some(1_700_000_000), 1_800_000_000);
        let newest = items.iter().find(|i| i.timestamp == 1_794_839_400).unwrap();
        assert!(newest.is_new);
        let older = items.iter().find(|i| i.timestamp == 1_734_749_100).unwrap();
        assert!(older.is_new);
        let undated = items.iter().find(|i| i.timestamp == 0).unwrap();
        assert!(!undated.is_new);
    }

    #[test]
    fn marks_recent_items_new_without_upgrade_log() {
        let mut items = parse_rss(FEED).unwrap();
        let now = 1_794_839_400 + 10 * 86_400;
        mark_new(&mut items, None, now);
        assert!(
            items
                .iter()
                .find(|i| i.timestamp == 1_794_839_400)
                .unwrap()
                .is_new
        );
        assert!(
            !items
                .iter()
                .find(|i| i.timestamp == 1_734_749_100)
                .unwrap()
                .is_new
        );
    }

    #[test]
    fn demo_has_one_new_item() {
        let feed = demo();
        assert_eq!(feed.items.len(), 2);
        assert!(feed.items[0].is_new);
        assert!(!feed.items[1].is_new);
        assert!(feed.items[0].timestamp > feed.items[1].timestamp);
        assert!(
            feed.items[0]
                .link
                .starts_with("https://archlinux.org/news/")
        );
        assert!(!feed.items[0].published.is_empty());
        assert!(feed.warning.is_none());
    }
}
