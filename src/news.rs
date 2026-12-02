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
/// Named entities decoded from the article HTML. Numeric ones (`&#8805;` and
/// `&#x2265;`) are decoded by `decode_entity_at`.
const ENTITIES: &[(&str, char)] = &[
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", ' '),
    ("amp", '&'),
];
/// Titles carrying one of these phrases ask for manual steps before upgrading.
const INTERVENTION: &[&str] = &[
    "manual intervention",
    "intervention required",
    "requires manual",
    "manual step",
];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub link: String,
    pub published: String,
    pub timestamp: i64,
    pub summary: String,
    /// Article blocks parsed from the feed description; empty when the feed
    /// only carries a summary.
    #[serde(default)]
    pub body: Vec<NewsBlock>,
    pub is_new: bool,
}
#[derive(Clone, Debug, Default)]
pub struct NewsFeed {
    pub items: Vec<NewsItem>,
    pub last_upgrade_timestamp: Option<i64>,
    pub warning: Option<String>,
}

/// A run of text with a single inline style, as parsed from an article.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewsSpan {
    pub text: String,
    #[serde(default)]
    pub code: bool,
    #[serde(default)]
    pub strong: bool,
    #[serde(default)]
    pub emphasis: bool,
    /// Only http(s) targets are kept.
    #[serde(default)]
    pub link: Option<String>,
}

/// One block of an Arch news article.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NewsBlock {
    Paragraph(Vec<NewsSpan>),
    ListItem(Vec<NewsSpan>),
    /// `<pre>` content, or a paragraph whose only content is one code span
    /// (a command to run). Keeps the line breaks of `<pre>`.
    Code(String),
}

pub fn load() -> Result<NewsFeed, String> {
    load_with(false)
}

/// Same as `load`, but always tries the network before falling back to the
/// cache, so the Reload button can bypass the six hour window.
pub fn refresh() -> Result<NewsFeed, String> {
    load_with(true)
}

fn load_with(force: bool) -> Result<NewsFeed, String> {
    let path = cache_path();
    let old = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<NewsItem>>(&bytes).ok());
    let (mut items, warning) = match old {
        Some(cached) if !force && is_fresh(&path) => (cached, None),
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
        let description = element_text(&node, "description");
        items.push(NewsItem {
            title: collapse(&decode_entities(&element_text(&node, "title"))),
            link,
            published,
            timestamp,
            summary: summary_text(&description),
            body: parse_article(&description),
            is_new: false,
        });
    }
    if items.is_empty() {
        return Err("Feed de notícias do Arch sem itens válidos".into());
    }
    items.sort_by_key(|item| Reverse(item.timestamp));
    Ok(items)
}

/// Converts the article HTML of a feed item into blocks the interface renders.
///
/// Tolerant by design: unknown tags are ignored, unbalanced ones never panic
/// and relative link targets keep their text without the link.
pub fn parse_article(html: &str) -> Vec<NewsBlock> {
    let mut article = Article::default();
    let mut rest = html;
    while let Some(index) = rest.find('<') {
        article.text(&rest[..index]);
        let Some(end) = rest[index..].find('>') else {
            // Tag without a closing angle bracket: keep the rest as text.
            rest = &rest[index..];
            break;
        };
        article.tag(&rest[index + 1..index + end]);
        rest = &rest[index + end + 1..];
    }
    article.text(rest);
    article.finish()
}

/// Says whether a title warns that the upgrade needs manual steps.
pub fn mentions_intervention(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    INTERVENTION.iter().any(|needle| lower.contains(needle))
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
    let older = now - 120 * 86_400;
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
                body: vec![
                    NewsBlock::Paragraph(vec![
                        plain("The "),
                        code_span("pacman"),
                        plain(
                            " package now writes the keyring to a new location. Before the next \
                             upgrade, refresh it in two steps:",
                        ),
                    ]),
                    NewsBlock::ListItem(vec![plain(
                        "Initialize the keyring with pacman-key --init.",
                    )]),
                    NewsBlock::ListItem(vec![plain(
                        "Add the Arch keys with the populate command below.",
                    )]),
                    NewsBlock::Code("pacman-key --init && pacman-key --populate archlinux".into()),
                ],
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
                body: vec![NewsBlock::Paragraph(vec![
                    plain("Monthly ISO images are rebuilt with the latest release. The "),
                    linked(
                        "release notes",
                        "https://gitlab.archlinux.org/archlinux/archiso",
                    ),
                    plain(" list the new boot entries and the refreshed keyring."),
                ])],
                is_new: false,
            },
            NewsItem {
                title: "Arch Linux 2026 Leader Election Results".into(),
                link: "https://archlinux.org/news/arch-linux-2026-leader-election-results/".into(),
                published: format_date(older),
                timestamp: older,
                summary: "The election for the Arch Linux project leader finished with a record \
                          turnout, and the results are published below."
                    .into(),
                body: vec![NewsBlock::Paragraph(vec![plain(
                    "The election for the Arch Linux project leader finished with a record \
                     turnout. Thanks to everyone who voted and to the candidates who stood for \
                     the role.",
                )])],
                is_new: false,
            },
        ],
        last_upgrade_timestamp: Some(now - 10 * 86_400),
        warning: None,
    }
}

/// Plain demo span.
fn plain(text: &str) -> NewsSpan {
    NewsSpan {
        text: text.into(),
        ..NewsSpan::default()
    }
}

/// Inline code demo span.
fn code_span(text: &str) -> NewsSpan {
    NewsSpan {
        text: text.into(),
        code: true,
        ..NewsSpan::default()
    }
}

/// Demo span that opens `url`.
fn linked(text: &str, url: &str) -> NewsSpan {
    NewsSpan {
        text: text.into(),
        link: Some(url.into()),
        ..NewsSpan::default()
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
        .join("arch-news-v2.json")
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

pub(crate) fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        match decode_entity_at(tail) {
            Some((value, used)) => {
                out.push(value);
                rest = &tail[used..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Decodes the entity at the start of `text`, returning its character and the
/// number of bytes it takes.
fn decode_entity_at(text: &str) -> Option<(char, usize)> {
    let end = text
        .char_indices()
        .skip(1)
        .take(12)
        .find(|(_, ch)| *ch == ';')?
        .0;
    let body = &text[1..end];
    let value = match body.strip_prefix('#') {
        Some(digits) => {
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse().ok()?,
            };
            char::from_u32(code)?
        }
        None => ENTITIES
            .iter()
            .find(|(name, _)| *name == body)
            .map(|(_, value)| *value)?,
    };
    Some((value, end + 1))
}

/// Inline style of the text being read, used to merge adjacent spans.
struct SpanStyle {
    code: bool,
    strong: bool,
    emphasis: bool,
    link: Option<String>,
}

impl SpanStyle {
    /// No style at all, used for the spaces between styled runs.
    const PLAIN: Self = Self {
        code: false,
        strong: false,
        emphasis: false,
        link: None,
    };

    fn span(&self, text: String) -> NewsSpan {
        NewsSpan {
            text,
            code: self.code,
            strong: self.strong,
            emphasis: self.emphasis,
            link: self.link.clone(),
        }
    }

    fn matches(&self, span: &NewsSpan) -> bool {
        span.code == self.code
            && span.strong == self.strong
            && span.emphasis == self.emphasis
            && span.link == self.link
    }
}

#[derive(Clone, Copy)]
enum BlockKind {
    Paragraph,
    ListItem,
}

/// Tokenizer state for one article, filled tag by tag.
#[derive(Default)]
struct Article {
    blocks: Vec<NewsBlock>,
    spans: Vec<NewsSpan>,
    kind: Option<BlockKind>,
    code: usize,
    strong: usize,
    emphasis: usize,
    links: Vec<Option<String>>,
    pre: Option<String>,
    /// Block kind interrupted by a `<pre>`, resumed when it closes, so the text
    /// after a command inside a list item stays in the list.
    resume: Option<BlockKind>,
    space: bool,
}

impl Article {
    /// Adds text, collapsing whitespace unless inside `<pre>`.
    fn text(&mut self, chunk: &str) {
        let text = decode_entities(chunk);
        if let Some(pre) = self.pre.as_mut() {
            pre.push_str(&text);
            return;
        }
        for ch in text.chars() {
            if ch.is_whitespace() {
                self.space = true;
            } else {
                self.push(ch);
            }
        }
    }

    /// Appends `ch` to the current span, opening a new one when the style
    /// changed. The whitespace held back before it goes along.
    fn push(&mut self, ch: char) {
        if self.kind.is_none() {
            self.kind = Some(BlockKind::Paragraph);
        }
        let style = SpanStyle {
            code: self.code > 0,
            strong: self.strong > 0,
            emphasis: self.emphasis > 0,
            link: self.links.last().cloned().flatten(),
        };
        if std::mem::take(&mut self.space) && !self.spans.is_empty() {
            self.attach_space(&style);
        }
        match self.spans.last_mut() {
            Some(last) if style.matches(last) => last.text.push(ch),
            _ => self.spans.push(style.span(ch.to_string())),
        }
    }

    /// Puts a collapsed space in the run that owns it: the last one when the
    /// style does not change, a plain run when it does.
    fn attach_space(&mut self, style: &SpanStyle) {
        match self.spans.last_mut() {
            Some(last) if style.matches(last) || SpanStyle::PLAIN.matches(last) => {
                last.text.push(' ');
            }
            _ => self.spans.push(SpanStyle::PLAIN.span(" ".into())),
        }
    }

    /// Reads one tag, between the angle brackets.
    fn tag(&mut self, tag: &str) {
        let tag = tag.trim();
        if tag.is_empty() || tag.starts_with(['!', '?']) {
            return;
        }
        if let Some(name) = tag.strip_prefix('/') {
            self.close(&name.trim().to_ascii_lowercase());
            return;
        }
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (name, attributes) = match tag.find(char::is_whitespace) {
            Some(index) => (&tag[..index], &tag[index..]),
            None => (tag, ""),
        };
        self.open(&name.to_ascii_lowercase(), attributes, self_closing);
    }

    fn open(&mut self, name: &str, attributes: &str, self_closing: bool) {
        if name == "br" {
            match self.pre.as_mut() {
                Some(pre) => pre.push('\n'),
                None => self.space = true,
            }
            return;
        }
        if self_closing {
            return;
        }
        match name {
            "p" | "div" => {
                self.flush();
                self.kind = Some(BlockKind::Paragraph);
            }
            "li" => {
                self.flush();
                self.kind = Some(BlockKind::ListItem);
            }
            "ul" | "ol" | "blockquote" => self.flush(),
            "pre" => {
                let kind = self.kind;
                self.flush();
                self.resume = kind;
                self.pre = Some(String::new());
            }
            "code" | "tt" => self.code += 1,
            "strong" | "b" => self.strong += 1,
            "em" | "i" => self.emphasis += 1,
            "a" => {
                let href = attribute(attributes, "href").filter(|url| is_http(url));
                self.links.push(href);
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "p" | "div" | "li" | "ul" | "ol" | "blockquote" => self.flush(),
            "pre" => {
                self.flush_pre();
                self.kind = self.resume.take();
            }
            "code" | "tt" => self.code = self.code.saturating_sub(1),
            "strong" | "b" => self.strong = self.strong.saturating_sub(1),
            "em" | "i" => self.emphasis = self.emphasis.saturating_sub(1),
            "a" => {
                self.links.pop();
            }
            _ => {}
        }
    }

    /// Closes the pending block, dropping it when it has no text.
    fn flush(&mut self) {
        let Some(kind) = self.kind.take() else {
            self.spans.clear();
            return;
        };
        let mut spans = std::mem::take(&mut self.spans);
        trim_edges(&mut spans);
        if spans.is_empty() {
            return;
        }
        let block = match (kind, command(&spans)) {
            (BlockKind::Paragraph, Some(command)) => NewsBlock::Code(command),
            (BlockKind::Paragraph, None) => NewsBlock::Paragraph(spans),
            (BlockKind::ListItem, _) => NewsBlock::ListItem(spans),
        };
        self.blocks.push(block);
    }

    fn flush_pre(&mut self) {
        let Some(text) = self.pre.take() else {
            return;
        };
        let text = text.trim();
        if !text.is_empty() {
            self.blocks.push(NewsBlock::Code(text.to_owned()));
        }
    }

    /// Flushes what is left when the HTML ends.
    fn finish(mut self) -> Vec<NewsBlock> {
        self.flush();
        self.flush_pre();
        self.blocks
    }
}

/// Trims the block edges and drops spans that held only whitespace.
fn trim_edges(spans: &mut Vec<NewsSpan>) {
    if let Some(first) = spans.first_mut() {
        first.text = first.text.trim_start().to_owned();
    }
    while spans.first().is_some_and(|span| span.text.is_empty()) {
        spans.remove(0);
    }
    if let Some(last) = spans.last_mut() {
        last.text = last.text.trim_end().to_owned();
    }
    while spans.last().is_some_and(|span| span.text.is_empty()) {
        spans.pop();
    }
}

/// A paragraph holding a single code span is a command to run.
fn command(spans: &[NewsSpan]) -> Option<String> {
    match spans {
        [span] if span.code && !span.strong && !span.emphasis && span.link.is_none() => {
            Some(span.text.clone())
        }
        _ => None,
    }
}

/// Reads `name="value"` or `name='value'` from the attributes of a start tag.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;
    loop {
        let (key, after) = rest.trim_start().split_once('=')?;
        let after = after.trim_start();
        let quote = after.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value = &after[1..];
        let end = value.find(quote)?;
        if key.trim().eq_ignore_ascii_case(name) {
            return Some(value[..end].to_owned());
        }
        rest = &value[end + 1..];
    }
}

fn is_http(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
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

    #[test]
    fn text_after_a_pre_inside_a_list_item_stays_in_the_list() {
        let blocks = parse_article(
            "<ul><li>before <pre>cmd run</pre> after</li><li>next</li></ul><p>tail</p>",
        );
        let text = |spans: &[NewsSpan]| {
            spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>()
        };
        assert_eq!(blocks.len(), 5, "{blocks:?}");
        assert!(matches!(&blocks[0], NewsBlock::ListItem(spans) if text(spans) == "before"));
        assert_eq!(blocks[1], NewsBlock::Code("cmd run".into()));
        assert!(matches!(&blocks[2], NewsBlock::ListItem(spans) if text(spans) == "after"));
        assert!(matches!(&blocks[3], NewsBlock::ListItem(spans) if text(spans) == "next"));
        assert!(matches!(&blocks[4], NewsBlock::Paragraph(spans) if text(spans) == "tail"));
    }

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
        assert_eq!(feed.items.len(), 3);
        assert!(feed.items[0].is_new);
        assert!(!feed.items[1].is_new);
        assert!(!feed.items[2].is_new);
        assert!(feed.items[0].timestamp > feed.items[1].timestamp);
        assert!(feed.items[1].timestamp > feed.items[2].timestamp);
        assert!(
            feed.items[0]
                .link
                .starts_with("https://archlinux.org/news/")
        );
        assert!(!feed.items[0].published.is_empty());
        assert!(feed.warning.is_none());
    }

    const FIXTURE: &str = include_str!("../tests/fixtures/arch-news.xml");

    fn find<'a>(items: &'a [NewsItem], needle: &str) -> &'a NewsItem {
        items
            .iter()
            .find(|item| item.title.contains(needle))
            .unwrap_or_else(|| panic!("no item matching {needle}"))
    }

    fn spans(block: &NewsBlock) -> &[NewsSpan] {
        match block {
            NewsBlock::Paragraph(spans) | NewsBlock::ListItem(spans) => spans,
            NewsBlock::Code(_) => &[],
        }
    }

    #[test]
    fn demo_bodies_cover_every_block_kind() {
        let feed = demo();
        let first = &feed.items[0].body;
        assert!(first.iter().any(|b| matches!(b, NewsBlock::Paragraph(_))));
        assert_eq!(
            first
                .iter()
                .filter(|b| matches!(b, NewsBlock::ListItem(_)))
                .count(),
            2
        );
        assert_eq!(
            first.iter().find_map(|b| match b {
                NewsBlock::Code(text) => Some(text.as_str()),
                _ => None,
            }),
            Some("pacman-key --init && pacman-key --populate archlinux")
        );
        assert!(
            first
                .iter()
                .flat_map(spans)
                .any(|span| span.code && span.text == "pacman")
        );
        assert!(
            feed.items[1]
                .body
                .iter()
                .flat_map(spans)
                .any(|span| span.link.is_some())
        );
        assert!(!feed.items[2].body.is_empty());
        assert!(!mentions_intervention(&feed.items[2].title));
    }

    #[test]
    fn parses_the_real_feed_into_articles() {
        let items = parse_rss(FIXTURE).unwrap();
        assert_eq!(items.len(), 4);
        assert!(items.iter().all(|item| !item.body.is_empty()));

        let virtualbox = find(&items, "virtualbox-ext-vnc");
        assert!(
            virtualbox.body.contains(&NewsBlock::Code(
                "pacman -Syu --overwrite '/usr/lib/virtualbox/ExtensionPacks/VNC/*'".into()
            )),
            "missing the overwrite command: {:?}",
            virtualbox.body
        );
        assert_eq!(
            virtualbox
                .body
                .iter()
                .filter(|block| matches!(block, NewsBlock::ListItem(_)))
                .count(),
            3
        );
        assert!(
            virtualbox
                .body
                .iter()
                .flat_map(spans)
                .any(|span| span.code && span.text == "VBoxManage extpack uninstall 'VNC'")
        );

        let php = find(&items, "php");
        assert!(php.title.contains('≥'));
        assert!(
            php.body
                .iter()
                .flat_map(spans)
                .any(|span| span.link.as_deref()
                    == Some("https://www.cve.org/CVERecord?id=CVE-2026-109618"))
        );
        assert!(
            php.body
                .iter()
                .flat_map(spans)
                .all(|span| !span.text.contains('\n') && !span.text.contains("  "))
        );

        let varnish = find(&items, "varnish");
        assert!(
            varnish.body.iter().flat_map(spans).any(|span| span.code
                && span.link.as_deref()
                    == Some(
                        "https://gitlab.archlinux.org/archlinux/packaging/packages/vinyl-cache"
                    )
                && span.text == "vinyl-cache"),
            "a code span inside a link keeps both styles"
        );

        let nvidia = find(&items, "NVIDIA");
        assert!(
            nvidia
                .body
                .iter()
                .flat_map(spans)
                .any(|span| span.strong && span.text == "Impact:" && span.link.is_none())
        );
        assert!(
            nvidia
                .body
                .iter()
                .any(|block| matches!(block, NewsBlock::ListItem(_)))
        );
    }

    #[test]
    fn decodes_numeric_entities() {
        assert_eq!(
            parse_article("<p>php &#8805; 8.5 and &#x2265; legacy</p>"),
            vec![NewsBlock::Paragraph(vec![plain("php ≥ 8.5 and ≥ legacy")])]
        );
        assert_eq!(decode_entities("a &lt; b &#38; c"), "a < b & c");
        assert_eq!(decode_entities("100% & more"), "100% & more");
        assert_eq!(decode_entities("&#xZZ;"), "&#xZZ;");
    }

    #[test]
    fn collapses_whitespace_but_keeps_pre_line_breaks() {
        assert_eq!(
            parse_article("<p>a\n   b\tc</p>"),
            vec![NewsBlock::Paragraph(vec![plain("a b c")])]
        );
        assert_eq!(
            parse_article("<pre>one\ntwo\n</pre>"),
            vec![NewsBlock::Code("one\ntwo".into())]
        );
        assert_eq!(
            parse_article("texto solto<br>com quebra"),
            vec![NewsBlock::Paragraph(vec![plain("texto solto com quebra")])]
        );
    }

    #[test]
    fn a_paragraph_with_only_code_is_a_command() {
        assert_eq!(
            parse_article("<p><code>ls -l</code></p>"),
            vec![NewsBlock::Code("ls -l".into())]
        );
        assert!(matches!(
            parse_article("<p>run <code>ls</code></p>")[0],
            NewsBlock::Paragraph(_)
        ));
    }

    #[test]
    fn keeps_span_styles_and_drops_relative_links() {
        assert_eq!(
            parse_article(
                "<p>see <a href='/news/x'>this</a> and <a href=\"https://a.b\">that</a></p>"
            ),
            vec![NewsBlock::Paragraph(vec![
                plain("see this and "),
                linked("that", "https://a.b"),
            ])]
        );
    }

    #[test]
    fn merges_adjacent_spans_with_equal_style() {
        assert_eq!(
            parse_article("<p><b>bold</b><b>er</b></p>"),
            vec![NewsBlock::Paragraph(vec![NewsSpan {
                text: "bolder".into(),
                strong: true,
                ..NewsSpan::default()
            }])]
        );

        let blocks = parse_article("<p><em>soft</em> and <i>italic</i></p>");
        let NewsBlock::Paragraph(spans) = &blocks[0] else {
            panic!("expected a paragraph, got {blocks:?}");
        };
        assert_eq!(spans.len(), 3);
        assert!(spans[0].emphasis && spans[0].text == "soft");
        assert!(!spans[1].emphasis && spans[1].text == " and ");
        assert!(spans[2].emphasis && spans[2].text == "italic");
    }

    #[test]
    fn items_without_body_still_deserialize() {
        let json = r#"{"title":"t","link":"l","published":"p","timestamp":1,"summary":"s","is_new":false}"#;
        let item: NewsItem = serde_json::from_str(json).unwrap();
        assert!(item.body.is_empty());
        assert_eq!(item.title, "t");
    }

    #[test]
    fn items_round_trip_through_json_with_bodies() {
        let items = demo().items;
        let json = serde_json::to_string(&items).unwrap();
        let back: Vec<NewsItem> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, items);
        assert!(back[0].body.iter().any(|b| matches!(b, NewsBlock::Code(_))));
    }

    #[test]
    fn intervention_is_detected_case_insensitively() {
        assert!(mentions_intervention(
            "Mkinitcpio >=42 requires manual intervention before upgrading"
        ));
        assert!(mentions_intervention(
            "kea >= 1:3.0.3-6 update requires manual intervention"
        ));
        assert!(mentions_intervention("Manual Steps for the keyring"));
        assert!(!mentions_intervention(
            "Arch Linux 2026 Leader Election Results"
        ));
        assert!(!mentions_intervention(""));
    }
}
