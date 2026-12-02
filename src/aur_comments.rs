//! AUR user comments, read from the package page.
//!
//! The AUR RPC returns no comments: they only exist in the package page HTML,
//! ten at a time, so they are read here with a tolerant string scan. Packages
//! from the official repositories have no comments and never reach this module.
use std::time::Duration;

use crate::backend;
use crate::news::{self, NewsBlock};

/// Same window as `aur_info_json`: the page answers quickly or not at all.
const TIMEOUT: Duration = Duration::from_secs(15);
const LIMIT: u64 = 4 * 1024 * 1024;
const AUR_PACKAGE: &str = "https://aur.archlinux.org/packages/";
/// Comments per page, as the AUR paginates them.
pub const PAGE_SIZE: usize = 10;
/// Start of one comment list, shared by the pinned and the latest sections.
const SECTION: &str = "<div class=\"comments package-comments\">";
const SECTION_TITLE: &str = "class=\"text\">";
const HEADER_ID: &str = "id=\"comment-";
const ARTICLE_CONTENT: &str = "class=\"article-content\"";
const NAV: &str = "<p class=\"comments-header-nav\">";
const NEXT: &str = ">Next";

/// One comment of the package page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AurComment {
    pub id: u64,
    pub author: String,
    /// As the page writes it: date, time and time zone.
    pub date: String,
    pub edited: bool,
    pub pinned: bool,
    /// Body blocks, read with the same parser as the Arch news articles.
    pub body: Vec<NewsBlock>,
}

/// One page of comments, plus whether the AUR has another one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AurCommentsPage {
    pub comments: Vec<AurComment>,
    pub has_more: bool,
}

/// Address of the package page the comments come from.
pub fn page_url(name: &str) -> String {
    format!("{AUR_PACKAGE}{}", backend::encode(name))
}

/// Reads one page of comments from the package page HTML.
///
/// The pinned comments repeat on every page, so they are kept only on the
/// first one. Tolerant by design: unknown markup is skipped and no odd HTML
/// makes this panic.
pub fn parse(html: &str, include_pinned: bool) -> AurCommentsPage {
    let mut page = AurCommentsPage::default();
    let mut rest = html;
    while let Some(index) = rest.find(SECTION) {
        let after = &rest[index + SECTION.len()..];
        let end = after.find(SECTION).unwrap_or(after.len());
        let section = &after[..end];
        rest = &after[end..];
        let pinned = section_title(section).is_some_and(|title| title.contains("Pinned"));
        if pinned {
            if !include_pinned {
                continue;
            }
        } else if has_next(section) {
            page.has_more = true;
        }
        page.comments.extend(section_comments(section, pinned));
    }
    page
}

/// Fetches one page of comments for `name`, starting at `offset`.
pub fn fetch(name: &str, offset: usize) -> Result<AurCommentsPage, String> {
    if !backend::valid_name(name) {
        return Err("Nome de pacote inválido".into());
    }
    let url = format!("{}?O={offset}", page_url(name));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let html = agent
        .get(&url)
        .call()
        .map_err(|error| format!("AUR: {error}"))?
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
        .map_err(|error| format!("Resposta AUR inválida: {error}"))?;
    Ok(parse(&html, offset == 0))
}

/// Title of the section: "Pinned Comments" or "Latest Comments".
fn section_title(section: &str) -> Option<String> {
    let start = section.find(SECTION_TITLE)? + SECTION_TITLE.len();
    let rest = &section[start..];
    let end = rest.find("</span>").unwrap_or(rest.len());
    Some(plain_text(&rest[..end]))
}

/// True when the page navigation of the section offers a next page.
fn has_next(section: &str) -> bool {
    let Some(start) = section.find(NAV) else {
        return false;
    };
    let rest = &section[start + NAV.len()..];
    let end = rest.find("</p>").unwrap_or(rest.len());
    rest[..end].contains(NEXT)
}

/// Every comment of one section, in page order.
fn section_comments(section: &str, pinned: bool) -> Vec<AurComment> {
    let mut comments = Vec::new();
    let mut index = 0;
    while let Some((_, id, tag_end)) = next_header(section, index) {
        // O `</h4>` fecha o cabeçalho; sem ele, o corpo começa no primeiro div.
        let region = &section[tag_end..];
        let header_end = region
            .find("</h4>")
            .or_else(|| region.find("<div"))
            .map_or(section.len(), |end| tag_end + end);
        let header = &section[tag_end..header_end];
        let body_end =
            next_header(section, header_end).map_or(section.len(), |(start, _, _)| start);
        let body = &section[header_end..body_end];
        comments.push(AurComment {
            id,
            author: author_of(header),
            date: date_of(header),
            edited: header.contains("class=\"edited\""),
            pinned,
            body: content(body).map(news::parse_article).unwrap_or_default(),
        });
        index = body_end;
    }
    comments
}

/// Position, id and end of the `<h4>` tag of the next comment header.
fn next_header(html: &str, from: usize) -> Option<(usize, u64, usize)> {
    let mut index = from;
    while let Some(found) = html[index..].find(HEADER_ID) {
        let start = index + found;
        if let Some(header) = header_tag(html, start) {
            return Some((start, header.0, header.1));
        }
        index = start + HEADER_ID.len();
    }
    None
}

/// Reads `id="comment-NNN"` and its `<h4 ...>` when the tag at `start` is a
/// comment header. The body `id="comment-NNN-content"` is not one.
fn header_tag(html: &str, start: usize) -> Option<(u64, usize)> {
    let digits = start + HEADER_ID.len();
    let digits_end = digits + html[digits..].find('"')?;
    let id: u64 = html[digits..digits_end].parse().ok()?;
    let tag_end = digits_end + html[digits_end..].find('>')?;
    let tag = &html[digits_end..tag_end];
    tag.contains("comment-header").then_some((id, tag_end + 1))
}

/// Author of the comment, plain text or wrapped in a link to the account.
fn author_of(header: &str) -> String {
    let text = plain_text(header);
    match text.split_once(" commented on ") {
        Some((author, _)) => author.to_owned(),
        None => text,
    }
}

/// Date the comment was written, as the link text of the header.
fn date_of(header: &str) -> String {
    const DATE: &str = "class=\"date\">";
    let Some(start) = header.find(DATE) else {
        return String::new();
    };
    let rest = &header[start + DATE.len()..];
    let end = rest.find("</a>").unwrap_or(rest.len());
    plain_text(&rest[..end])
}

/// Inner HTML of the comment body, the wrapper `div` of the article content.
fn content(body: &str) -> Option<&str> {
    let start = body.find(ARTICLE_CONTENT)? + ARTICLE_CONTENT.len();
    let open_end = start + body[start..].find('>')? + 1;
    let rest = &body[open_end..];
    if !rest.trim_start().starts_with("<div") {
        let end = rest.find("</div>").unwrap_or(rest.len());
        return Some(&rest[..end]);
    }
    Some(inner_div(rest).unwrap_or(rest))
}

/// Content of the first `div` of `html`, up to its matching close.
fn inner_div(html: &str) -> Option<&str> {
    let start = html.find("<div")?;
    let after = start + html[start..].find('>')? + 1;
    let mut depth = 1usize;
    let mut index = after;
    while let Some(found) = html[index..].find('<') {
        let at = index + found;
        let end = at + html[at..].find('>')? + 1;
        let tag = &html[at..end];
        if tag.starts_with("<div") {
            depth += 1;
        } else if tag.starts_with("</div") {
            depth -= 1;
            if depth == 0 {
                return Some(&html[after..at]);
            }
        }
        index = end;
    }
    // Unbalanced markup: keep everything after the opening tag.
    Some(&html[after..])
}

/// Text of an HTML fragment, without tags, entities decoded and whitespace
/// collapsed, as the page shows it.
fn plain_text(html: &str) -> String {
    let text = news::decode_entities(&strip_tags(html));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/aur-comments.html");

    fn find(page: &AurCommentsPage, id: u64) -> &AurComment {
        page.comments
            .iter()
            .find(|comment| comment.id == id)
            .unwrap_or_else(|| panic!("no comment {id}"))
    }

    #[test]
    fn reads_the_pinned_and_the_latest_comments_in_page_order() {
        let page = parse(FIXTURE, true);
        let ids: Vec<u64> = page.comments.iter().map(|comment| comment.id).collect();
        assert_eq!(ids, vec![1051655, 690375, 1089903, 1089321]);
        assert_eq!(
            page.comments
                .iter()
                .filter(|comment| comment.pinned)
                .count(),
            2
        );
        let pinned = find(&page, 1051655);
        assert!(pinned.pinned);
        assert_eq!(pinned.author, "jguer");
        assert_eq!(pinned.date, "2025-12-14 20:11 (UTC)");
        assert!(!pinned.edited);
        let latest = find(&page, 1089321);
        assert!(!latest.pinned);
        assert_eq!(latest.author, "the-k");
        assert_eq!(latest.date, "2026-10-28 16:47 (UTC)");
    }

    #[test]
    fn reads_the_edited_mark_and_a_linked_author() {
        let page = parse(FIXTURE, true);
        let comment = find(&page, 1089903);
        assert!(comment.edited);
        assert_eq!(comment.author, "PhotonX");
        assert_eq!(comment.date, "2026-11-04 09:20 (UTC)");
    }

    #[test]
    fn keeps_a_command_as_a_code_block() {
        let page = parse(FIXTURE, true);
        let blocks = &find(&page, 1051655).body;
        let code: Vec<&str> = blocks
            .iter()
            .filter_map(|block| match block {
                NewsBlock::Code(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(code.len(), 2);
        assert!(code[0].starts_with("sudo pacman -S --needed"));
        assert!(code[1].contains("yay-bin"));
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, NewsBlock::Paragraph(_)))
        );
    }

    #[test]
    fn reads_links_and_entities_of_the_body() {
        let page = parse(FIXTURE, true);
        let blocks = &find(&page, 1089903).body;
        let text: String = blocks
            .iter()
            .filter_map(|block| match block {
                NewsBlock::Paragraph(spans) | NewsBlock::ListItem(spans) => Some(spans),
                NewsBlock::Code(_) => None,
            })
            .flatten()
            .map(|span| span.text.as_str())
            .collect();
        assert!(text.contains("compiz-easy-patch"));
        // `&gt;` in the code block becomes a plain character.
        let code = blocks
            .iter()
            .find_map(|block| match block {
                NewsBlock::Code(text) => Some(text.as_str()),
                _ => None,
            })
            .expect("code block");
        assert!(code.contains("==> Sources are ready."));
    }

    #[test]
    fn follows_the_next_link_of_the_navigation() {
        assert!(parse(FIXTURE, true).has_more);
        let last_page = FIXTURE.replace(">Next ›</a>", "");
        assert!(!parse(&last_page, true).has_more);
    }

    #[test]
    fn drops_the_pinned_comments_after_the_first_page() {
        let page = parse(FIXTURE, false);
        assert_eq!(page.comments.len(), 2);
        assert!(page.comments.iter().all(|comment| !comment.pinned));
        assert_eq!(page.comments[1].id, 1089321);
    }

    #[test]
    fn survives_html_that_is_not_a_comment_page() {
        for html in [
            "",
            "<html></html>",
            "<div class=\"comments package-comments\">",
            "<div class=\"comments package-comments\"><div class=\"comments-header\">",
            "<div class=\"comments package-comments\"><h4 id=\"comment-1\" class=\"comment-header\">",
            "<div class=\"comments package-comments\"><div id=\"comment-7-content\" class=\"article-content\">",
            "<div class=\"comments package-comments\"><h4 id=\"comment-7\" class=\"comment-header\">x \
             commented on <a class=\"date\">today</a><div id=\"comment-7-content\" \
             class=\"article-content\"><div><pre><code>a &lt; b",
        ] {
            let page = parse(html, true);
            assert!(!page.has_more);
            assert!(page.comments.len() <= 1);
        }
        let page = parse(
            "<div class=\"comments package-comments\"><h4 id=\"comment-7\" class=\"comment-header\">x \
             commented on <a class=\"date\">today</a><div id=\"comment-7-content\" \
             class=\"article-content\"><div><pre><code>a &lt; b",
            true,
        );
        assert_eq!(page.comments.len(), 1);
        assert_eq!(page.comments[0].id, 7);
        assert_eq!(page.comments[0].author, "x");
        assert_eq!(page.comments[0].date, "today");
        assert_eq!(page.comments[0].body, vec![NewsBlock::Code("a < b".into())]);
    }

    #[test]
    fn builds_the_page_address_of_a_package() {
        assert_eq!(
            page_url("yay-bin"),
            "https://aur.archlinux.org/packages/yay-bin"
        );
    }
}
