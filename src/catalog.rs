//! Desktop applications from Arch AppStream, ordered by public pkgstats counts.
use crate::{backend, model::Package};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Default)]
pub struct Catalog {
    pub packages: Vec<Package>,
    pub metadata: HashMap<String, AppMetadata>,
    pub warnings: Vec<String>,
    pub popularity_available: bool,
    pub package_popularity: HashMap<String, f64>,
}
#[derive(Clone, Debug, Default)]
pub struct AppMetadata {
    pub categories: Vec<String>,
    pub popularity: Option<f64>,
    pub long_description: Option<String>,
    pub screenshots: Vec<String>,
    pub homepage: Option<String>,
}
pub struct Category {
    pub id: &'static str,
    pub title: &'static str,
}
pub const CATEGORY_DEFINITIONS: &[Category] = &[
    Category {
        id: "Graphics",
        title: "Criatividade",
    },
    Category {
        id: "Office",
        title: "Produtividade",
    },
    Category {
        id: "Development",
        title: "Desenvolvimento",
    },
    Category {
        id: "AudioVideo",
        title: "Multimídia",
    },
    Category {
        id: "Network",
        title: "Internet",
    },
    Category {
        id: "Game",
        title: "Jogos",
    },
    Category {
        id: "Education",
        title: "Educação",
    },
    Category {
        id: "Science",
        title: "Ciência",
    },
    Category {
        id: "System",
        title: "Sistema",
    },
    Category {
        id: "Utility",
        title: "Utilitários",
    },
];
const SOURCE: &str = "https://sources.archlinux.org/other/packages/archlinux-appstream-data/";
const PKGSTATS: &str = "https://pkgstats.archlinux.de/api/packages?limit=10000";
const LIMIT: usize = 128 * 1024 * 1024;
const FRESH: Duration = Duration::from_secs(86400);
const SCREENSHOT_LIMIT: usize = 8 * 1024 * 1024;
const MAX_SCREENSHOTS: usize = 4;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Rank of text that declares no language, after the four served languages.
const UNTAGGED: u8 = 4;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Component {
    package: String,
    name: String,
    summary: String,
    categories: Vec<String>,
    description: Option<String>,
    screenshots: Vec<String>,
    homepage: Option<String>,
}
fn valid_package(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@._+-".contains(&c))
}
/// Languages the catalog serves, best first. Positions 0 and 1 belong to the
/// requested language family, 2 and 3 to the other one.
fn language_chain(prefer_pt: bool) -> [&'static str; 4] {
    if prefer_pt {
        ["pt_br", "pt", "en_us", "en"]
    } else {
        ["en_us", "en", "pt_br", "pt"]
    }
}
/// Rank of a declared language, `None` when the catalog cannot serve it.
fn language_rank(lang: &str, prefer_pt: bool) -> Option<u8> {
    let lang = lang.trim().replace('-', "_").to_ascii_lowercase();
    language_chain(prefer_pt)
        .iter()
        .position(|candidate| *candidate == lang.as_str())
        .map(|index| index as u8)
}
/// Rank of a node's text: its own `xml:lang`, the inherited rank when it has
/// none, or `None` when it declares a language the catalog cannot serve.
fn content_rank(node: roxmltree::Node<'_, '_>, inherited: u8, prefer_pt: bool) -> Option<u8> {
    match node.attribute(("http://www.w3.org/XML/1998/namespace", "lang")) {
        None => Some(inherited),
        Some(lang) => language_rank(lang, prefer_pt),
    }
}
/// Rank of the text to keep: the requested language family wins, then untagged
/// text, then any other language that happens to be present.
fn chosen_rank(ranks: &[u8]) -> Option<u8> {
    let best = ranks.iter().copied().min()?;
    if best < 2 || !ranks.contains(&UNTAGGED) {
        return Some(best);
    }
    Some(UNTAGGED)
}
fn localized(node: roxmltree::Node<'_, '_>, tag: &str, prefer_pt: bool) -> String {
    let candidates: Vec<(u8, &str)> = node
        .children()
        .filter(|n| n.has_tag_name(tag))
        .filter_map(|n| {
            let rank = content_rank(n, UNTAGGED, prefer_pt)?;
            let text = n.text().unwrap_or_default().trim();
            (!text.is_empty()).then_some((rank, text))
        })
        .collect();
    let ranks: Vec<u8> = candidates.iter().map(|(rank, _)| *rank).collect();
    match chosen_rank(&ranks) {
        Some(rank) => candidates
            .iter()
            .find(|(r, _)| *r == rank)
            .map(|(_, text)| (*text).to_owned())
            .unwrap_or_default(),
        None => String::new(),
    }
}
/// Text of an element and its inline children with whitespace runs collapsed.
fn flat_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut text = String::new();
    for child in node.descendants().filter(|n| n.is_text()) {
        text.push_str(child.text().unwrap_or_default());
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Join the blocks of one language: paragraphs separated by a blank line, list
/// items already separated by newlines.
fn join_blocks(blocks: &[(u8, String)]) -> Option<String> {
    let ranks: Vec<u8> = blocks.iter().map(|(rank, _)| *rank).collect();
    let rank = chosen_rank(&ranks)?;
    let text = blocks
        .iter()
        .filter(|(r, _)| *r == rank)
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    (!text.is_empty()).then_some(text)
}
/// Long description made of `<p>` paragraphs and `- item` bullet lines.
fn localized_description(node: roxmltree::Node<'_, '_>, prefer_pt: bool) -> Option<String> {
    let (rank, description) = node
        .children()
        .filter(|n| n.has_tag_name("description"))
        .filter_map(|n| Some((content_rank(n, UNTAGGED, prefer_pt)?, n)))
        .min_by_key(|(rank, _)| *rank)?;
    let mut blocks: Vec<(u8, String)> = Vec::new();
    for child in description.children().filter(|n| n.is_element()) {
        if child.has_tag_name("p") {
            if let Some(paragraph_rank) = content_rank(child, rank, prefer_pt) {
                let text = flat_text(child);
                if !text.is_empty() {
                    blocks.push((paragraph_rank, text));
                }
            }
        } else if child.has_tag_name("ul") || child.has_tag_name("ol") {
            let mut items: Vec<(u8, String)> = child
                .children()
                .filter(|n| n.has_tag_name("li"))
                .filter_map(|n| {
                    let rank = content_rank(n, rank, prefer_pt)?;
                    let text = flat_text(n);
                    (!text.is_empty()).then(|| (rank, format!("- {text}")))
                })
                .collect();
            items.sort_by_key(|(rank, _)| *rank);
            if let Some(best) = items.first().map(|(rank, _)| *rank) {
                let lines: Vec<&str> = items
                    .iter()
                    .filter(|(rank, _)| *rank == best)
                    .map(|(_, line)| line.as_str())
                    .collect();
                blocks.push((best, lines.join("\n")));
            }
        }
    }
    if blocks.is_empty() {
        let text = flat_text(description);
        return (!text.is_empty()).then_some(text);
    }
    join_blocks(&blocks)
}
fn is_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}
fn is_png_url(url: &str) -> bool {
    is_http_url(url) && url.to_ascii_lowercase().ends_with(".png")
}
/// PNG URLs, one per `<screenshot>`, preferring thumbnails over sources.
fn localized_screenshots(node: roxmltree::Node<'_, '_>) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for screenshot in node
        .children()
        .filter(|n| n.has_tag_name("screenshots"))
        .flat_map(|n| n.children())
        .filter(|n| n.has_tag_name("screenshot"))
    {
        let mut images: Vec<(u8, String)> = screenshot
            .children()
            .filter(|n| n.has_tag_name("image"))
            .filter_map(|n| {
                let url = n.text().unwrap_or_default().trim();
                let rank = match n.attribute("type") {
                    Some("thumbnail") => 0,
                    Some("source") => 1,
                    _ => 2,
                };
                is_png_url(url).then(|| (rank, url.to_owned()))
            })
            .collect();
        images.sort_by_key(|(rank, _)| *rank);
        if let Some((_, url)) = images.into_iter().next()
            && !urls.contains(&url)
        {
            urls.push(url);
        }
    }
    urls.truncate(MAX_SCREENSHOTS);
    urls
}
fn localized_homepage(node: roxmltree::Node<'_, '_>) -> Option<String> {
    node.children()
        .filter(|n| n.has_tag_name("url"))
        .filter(|n| n.attribute("type") == Some("homepage"))
        .filter_map(|n| n.text())
        .map(str::trim)
        .find(|url| is_http_url(url))
        .map(str::to_owned)
}
fn parse_xml_for_lang(bytes: &[u8], prefer_pt: bool) -> Result<Vec<Component>, String> {
    let xml = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut components: HashMap<String, Component> = HashMap::new();
    for node in doc.descendants().filter(|n| {
        n.has_tag_name("component") && n.attribute("type") == Some("desktop-application")
    }) {
        let categories: Vec<String> = node
            .children()
            .filter(|n| n.has_tag_name("categories"))
            .flat_map(|n| n.children())
            .filter(|n| n.has_tag_name("category"))
            .filter_map(|n| n.text())
            .map(str::to_owned)
            .collect();
        let description = localized_description(node, prefer_pt);
        let screenshots = localized_screenshots(node);
        let homepage = localized_homepage(node);
        for package in node
            .children()
            .filter(|n| n.has_tag_name("pkgname"))
            .filter_map(|n| n.text())
        {
            let package = package.trim();
            if !valid_package(package) {
                continue;
            }
            let component = Component {
                package: package.into(),
                name: localized(node, "name", prefer_pt),
                summary: localized(node, "summary", prefer_pt),
                categories: categories.clone(),
                description: description.clone(),
                screenshots: screenshots.clone(),
                homepage: homepage.clone(),
            };
            components
                .entry(package.into())
                .and_modify(|old| {
                    for category in &component.categories {
                        if !old.categories.contains(category) {
                            old.categories.push(category.clone());
                        }
                    }
                })
                .or_insert(component);
        }
    }
    let mut result: Vec<_> = components.into_values().collect();
    result.sort_by(|a, b| a.package.cmp(&b.package));
    Ok(result)
}
#[cfg(test)]
fn parse_xml(bytes: &[u8]) -> Result<Vec<Component>, String> {
    parse_xml_for_lang(bytes, true)
}
fn read_xml(path: &Path, prefer_pt: bool) -> Result<Vec<Component>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|e| e == "gz") {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut bytes = Vec::new();
    reader
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("AppStream excedeu o limite de tamanho".into());
    }
    parse_xml_for_lang(&bytes, prefer_pt)
}
fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("pacmanager")
}
fn is_fresh(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < FRESH)
}
fn download(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .map_err(|e| e.to_string())
}
fn write_cache(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("Cache inválido")?).map_err(|e| e.to_string())?;
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    fs::rename(temp, path).map_err(|e| e.to_string())
}
/// Cache file holding the components already localized for one language.
fn appstream_cache(prefer_pt: bool) -> PathBuf {
    cache_dir().join(if prefer_pt {
        "appstream-v2-pt.json"
    } else {
        "appstream-v2-en.json"
    })
}
/// FNV-1a 64 bit hash, used to name a cached screenshot after its URL.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
/// Download a PNG screenshot once and reuse it from the screenshot cache.
pub fn load_screenshot(url: &str) -> Result<Vec<u8>, String> {
    if !is_http_url(url) {
        return Err("Endereço de captura inválido".into());
    }
    let path = cache_dir()
        .join("screenshots")
        .join(format!("{:016x}.png", fnv1a(url.as_bytes())));
    if let Ok(bytes) = fs::read(&path)
        && bytes.starts_with(PNG_MAGIC)
    {
        return Ok(bytes);
    }
    let bytes = download(url, SCREENSHOT_LIMIT)?;
    if !bytes.starts_with(PNG_MAGIC) {
        return Err("Captura de tela não está em PNG".into());
    }
    // The cache only saves a second download, so a write failure keeps the image.
    let _ = write_cache(&path, &bytes);
    Ok(bytes)
}
fn cached<T: serde::de::DeserializeOwned + serde::Serialize>(
    path: &Path,
    label: &str,
    warnings: &mut Vec<String>,
    fetch: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let old = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<T>(&b).ok());
    if is_fresh(path)
        && let Some(old) = old
    {
        return Ok(old);
    }
    match fetch() {
        Ok(value) => {
            match serde_json::to_vec(&value)
                .map_err(|e| e.to_string())
                .and_then(|b| write_cache(path, &b))
            {
                Ok(()) => {}
                Err(e) => warnings.push(format!("Não foi possível guardar {label}: {e}")),
            }
            Ok(value)
        }
        Err(error) => match old {
            Some(value) => {
                warnings.push(format!(
                    "{label}: usando cache antigo, atualização indisponível ({error})"
                ));
                Ok(value)
            }
            None => Err(format!("{label} indisponível: {error}")),
        },
    }
}
fn remote_components(prefer_pt: bool) -> Result<Vec<Component>, String> {
    let index = String::from_utf8(download(SOURCE, 1024 * 1024)?).map_err(|e| e.to_string())?;
    let date = index
        .split("href=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter_map(|s| s.strip_suffix('/'))
        .filter(|s| s.len() == 8 && s.bytes().all(|c| c.is_ascii_digit()))
        .max()
        .ok_or("Versão de AppStream não encontrada")?;
    let mut all = Vec::new();
    for repo in ["core", "extra", "multilib"] {
        let url = format!("{SOURCE}{date}/{repo}/Components-x86_64.xml.gz");
        let bytes = download(&url, 24 * 1024 * 1024)?;
        let mut xml = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..])
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut xml)
            .map_err(|e| e.to_string())?;
        if xml.len() > LIMIT {
            return Err("AppStream excedeu o limite de tamanho".into());
        }
        all.extend(parse_xml_for_lang(&xml, prefer_pt)?);
    }
    Ok(all)
}
fn local_components(warnings: &mut Vec<String>, prefer_pt: bool) -> Vec<Component> {
    let mut all = Vec::new();
    for root in [
        "/usr/share/swcatalog/xml",
        "/usr/share/app-info/xmls",
        "/var/cache/swcatalog/xml",
        "/var/cache/app-info/xmls",
    ] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.file_name().is_some_and(|s| {
                s.to_string_lossy().ends_with(".xml") || s.to_string_lossy().ends_with(".xml.gz")
            }) {
                continue;
            }
            match read_xml(&path, prefer_pt) {
                Ok(c) => all.extend(c),
                Err(e) => warnings.push(format!("AppStream {}: {e}", path.display())),
            }
        }
    }
    all
}
fn parse_popularity(bytes: &[u8]) -> Result<HashMap<String, f64>, String> {
    let json: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let entries = json
        .get("packagePopularities")
        .and_then(|v| v.as_array())
        .ok_or("Resposta pkgstats inválida")?;
    let map: HashMap<_, _> = entries
        .iter()
        .filter_map(|v| {
            Some((
                v.get("name")?.as_str()?.to_owned(),
                v.get("popularity")?.as_f64()?,
            ))
        })
        .filter(|(name, p)| valid_package(name) && p.is_finite() && (0.0..=100.0).contains(p))
        .collect();
    if map.is_empty() {
        return Err("pkgstats sem dados válidos".into());
    }
    Ok(map)
}
fn names_search(batch: &[String]) -> Result<Vec<Package>, String> {
    let (packages, warning) = backend::search_unranked(&format!("^({})$", batch.join("|")), false)?;
    match warning {
        Some(warning) => Err(warning),
        None => Ok(packages),
    }
}
pub fn load() -> Result<Catalog, String> {
    load_for_lang(true)
}
/// Load the catalog, picking names and descriptions for the requested language.
pub fn load_for_lang(prefer_pt: bool) -> Result<Catalog, String> {
    let mut warnings = Vec::new();
    let mut components = local_components(&mut warnings, prefer_pt);
    if components.is_empty() {
        components = cached(
            &appstream_cache(prefer_pt),
            "AppStream",
            &mut warnings,
            || remote_components(prefer_pt),
        )?;
    }
    let popularity = match cached(
        &cache_dir().join("pkgstats-v1.json"),
        "Popularidade",
        &mut warnings,
        || parse_popularity(&download(PKGSTATS, 8 * 1024 * 1024)?),
    ) {
        Ok(map) => map,
        Err(e) => {
            warnings.push(e);
            HashMap::new()
        }
    };
    let records: HashMap<_, _> = components
        .into_iter()
        .map(|c| (c.package.clone(), c))
        .collect();
    let mut seen = std::collections::HashSet::new();
    // Query only AppStream names so the backend resolves icons for applications,
    // rather than walking icon directories for every repository package.
    let mut names: Vec<_> = records.keys().map(String::as_str).collect();
    names.sort_unstable();
    let mut packages = Vec::new();
    let mut batch = Vec::new();
    let mut length = 4;
    for name in names {
        let escaped: String = name
            .chars()
            .flat_map(|c| {
                if ".+".contains(c) {
                    vec!['\\', c]
                } else {
                    vec![c]
                }
            })
            .collect();
        if length + escaped.len() + 1 > 32 * 1024 && !batch.is_empty() {
            packages.extend(names_search(&batch)?);
            batch.clear();
            length = 4;
        }
        length += escaped.len() + 1;
        batch.push(escaped);
    }
    if !batch.is_empty() {
        packages.extend(names_search(&batch)?);
    }
    let mut metadata = HashMap::new();
    packages.retain_mut(|p| {
        let Some(c) = records.get(&p.name) else {
            return false;
        };
        if !seen.insert(p.name.clone()) {
            return false;
        }
        p.is_app = true;
        if !c.name.is_empty() {
            p.display_name = c.name.clone();
        }
        if !c.summary.is_empty() {
            p.description = c.summary.clone();
        }
        metadata.insert(
            p.name.clone(),
            AppMetadata {
                categories: c.categories.clone(),
                popularity: popularity.get(&p.name).copied(),
                long_description: c.description.clone(),
                screenshots: c.screenshots.clone(),
                homepage: c.homepage.clone(),
            },
        );
        true
    });
    packages.sort_by(|a, b| {
        let ap = metadata[&a.name].popularity;
        let bp = metadata[&b.name].popularity;
        bp.partial_cmp(&ap)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    if packages.is_empty() {
        warnings
            .push("Nenhum aplicativo AppStream corresponde aos repositórios configurados.".into());
    }
    let popularity_available = metadata.values().any(|m| m.popularity.is_some());
    Ok(Catalog {
        packages,
        metadata,
        warnings,
        popularity_available,
        package_popularity: popularity,
    })
}
/// Sample descriptions and homepages used by the demo catalog.
fn demo_details(name: &str) -> (Option<String>, Option<String>) {
    match name {
        "firefox" => (
            Some("Navegador da Mozilla com bloqueio de rastreadores, abas verticais e leitura em voz alta. Sincroniza favoritos, senhas e histórico entre dispositivos.".into()),
            Some("https://www.mozilla.org/firefox/".into()),
        ),
        "gimp" => (
            Some("Editor de imagens para retoque de fotos, composição e desenho. Trabalha com camadas, máscaras, caminhos e uma coleção grande de filtros.".into()),
            Some("https://www.gimp.org/".into()),
        ),
        "vlc" => (
            Some("Reprodutor de mídia que abre quase qualquer formato de vídeo e áudio sem codecs extras. Também transmite pela rede e converte arquivos.".into()),
            Some("https://www.videolan.org/vlc/".into()),
        ),
        "code" => (
            Some("Editor de código com depuração integrada, controle de versão e milhares de extensões para as linguagens mais usadas.".into()),
            Some("https://code.visualstudio.com/".into()),
        ),
        _ => (None, None),
    }
}
pub fn demo(packages: Vec<Package>) -> Catalog {
    let groups = [
        ("Graphics", &["gimp", "inkscape", "blender", "krita"][..]),
        (
            "Office",
            &["libreoffice-fresh", "okular", "keepassxc", "ghostwriter"][..],
        ),
        ("Development", &["code", "kate", "geany", "kitty"][..]),
        ("AudioVideo", &["vlc", "mpv", "audacity", "kdenlive"][..]),
        (
            "Network",
            &["firefox", "chromium", "thunderbird", "telegram-desktop"][..],
        ),
        (
            "Game",
            &["steam", "lutris", "retroarch", "supertuxkart"][..],
        ),
    ];
    let metadata = packages
        .iter()
        .map(|p| {
            let (long_description, homepage) = demo_details(&p.name);
            (
                p.name.clone(),
                AppMetadata {
                    categories: groups
                        .iter()
                        .filter(|(_, names)| names.contains(&p.name.as_str()))
                        .map(|(id, _)| id.to_string())
                        .collect(),
                    popularity: None,
                    long_description,
                    screenshots: vec![],
                    homepage,
                },
            )
        })
        .collect();
    Catalog {
        packages,
        metadata,
        warnings: vec![],
        popularity_available: false,
        package_popularity: HashMap::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xml_filters_localizes_merges_and_validates() {
        let xml = br#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><name xml:lang="pt">Pintura</name><name xml:lang="pt_BR">Desenho</name><summary>Draw</summary><categories><category>Graphics</category></categories></component><component type="desktop-application"><pkgname>paint</pkgname><categories><category>Utility</category></categories></component><component type="console-application"><pkgname>cli</pkgname></component><component type="desktop-application"><pkgname>--bad</pkgname></component></components>"#;
        let c = parse_xml(xml).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].name, "Desenho");
        assert_eq!(c[0].summary, "Draw");
        assert_eq!(c[0].categories, vec!["Graphics", "Utility"]);
    }
    #[test]
    fn xml_uses_english_and_rejects_malformed_documents() {
        let c = parse_xml(br#"<components><component type="desktop-application"><pkgname>app</pkgname><pkgname>app-extra</pkgname><name xml:lang="de">Deutsch</name><name xml:lang="en">English</name><summary xml:lang="pt">Resumo</summary></component></components>"#).unwrap();
        assert_eq!(c.len(), 2);
        assert!(
            c.iter()
                .all(|c| c.name == "English" && c.summary == "Resumo")
        );
        assert!(parse_xml(b"<components>").is_err());
    }
    #[test]
    fn popularity_rejects_invalid_entries() {
        let p=parse_popularity(br#"{"packagePopularities":[{"name":"paint","popularity":12.5},{"name":"bad","popularity":200}]}"#).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p["paint"], 12.5);
        assert!(parse_popularity(b"{}").is_err());
    }
    #[test]
    fn stale_cache_survives_network_failure_and_fresh_skips_fetch() {
        let p = std::env::temp_dir().join(format!("pacmanager-cache-test-{}", std::process::id()));
        write_cache(&p, b"[1,2]").unwrap();
        let mut w = vec![];
        let value: Vec<u32> = cached(&p, "test", &mut w, || {
            panic!("fresh cache should skip network")
        })
        .unwrap();
        assert_eq!(value, vec![1, 2]);
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(SystemTime::now() - FRESH - Duration::from_secs(1)),
            )
            .unwrap();
        let old: Vec<u32> = cached(&p, "test", &mut w, || Err("offline".into())).unwrap();
        assert_eq!(old, value);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("cache antigo"));
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn descriptions_keep_paragraphs_and_bullets() {
        let xml = br#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><description><p>  First   paragraph. </p><p>Second paragraph.</p><ul><li>one</li><li>two</li></ul></description></component></components>"#;
        let c = parse_xml(xml).unwrap();
        assert_eq!(
            c[0].description.as_deref(),
            Some("First paragraph.\n\nSecond paragraph.\n\n- one\n- two")
        );
    }
    #[test]
    fn descriptions_prefer_the_requested_language() {
        let xml = r#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><description><p>English text.</p><p xml:lang="pt_BR">Texto em português.</p><p xml:lang="de">Deutsch.</p></description></component></components>"#;
        assert_eq!(
            parse_xml_for_lang(xml.as_bytes(), true).unwrap()[0]
                .description
                .as_deref(),
            Some("Texto em português.")
        );
        assert_eq!(
            parse_xml_for_lang(xml.as_bytes(), false).unwrap()[0]
                .description
                .as_deref(),
            Some("English text.")
        );
        let only_portuguese = r#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><description><p xml:lang="pt">Só português.</p></description></component></components>"#;
        assert_eq!(
            parse_xml_for_lang(only_portuguese.as_bytes(), false).unwrap()[0]
                .description
                .as_deref(),
            Some("Só português.")
        );
    }
    #[test]
    fn names_follow_the_requested_language() {
        let xml = br#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><name xml:lang="pt_BR">Pintura</name><name xml:lang="en">Paint EN</name><summary xml:lang="pt">Desenhe</summary></component></components>"#;
        assert_eq!(parse_xml_for_lang(xml, true).unwrap()[0].name, "Pintura");
        assert_eq!(parse_xml_for_lang(xml, true).unwrap()[0].summary, "Desenhe");
        assert_eq!(parse_xml_for_lang(xml, false).unwrap()[0].name, "Paint EN");
        assert_eq!(
            parse_xml_for_lang(xml, false).unwrap()[0].summary,
            "Desenhe"
        );
        let untagged = br#"<components><component type="desktop-application"><pkgname>paint</pkgname><name>Paint</name><name xml:lang="pt">Pintura</name></component></components>"#;
        assert_eq!(
            parse_xml_for_lang(untagged, false).unwrap()[0].name,
            "Paint"
        );
    }
    #[test]
    fn screenshots_keep_png_http_urls_only() {
        let xml = br#"<components><component type="desktop-application"><pkgname>app</pkgname><name>App</name><screenshots><screenshot type="default"><image type="source">https://example.org/big.png</image><image type="thumbnail">https://example.org/small.png</image></screenshot><screenshot><image type="source">https://example.org/small.png</image></screenshot><screenshot><image type="source">https://example.org/photo.jpg</image><image type="source">ftp://example.org/x.png</image></screenshot><screenshot><image type="source">https://example.org/Third.PNG</image></screenshot><screenshot><image type="source">https://example.org/fourth.png</image></screenshot><screenshot><image type="source">https://example.org/fifth.png</image></screenshot><screenshot><image type="source">https://example.org/sixth.png</image></screenshot></screenshots></component></components>"#;
        assert_eq!(
            parse_xml(xml).unwrap()[0].screenshots,
            vec![
                "https://example.org/small.png",
                "https://example.org/Third.PNG",
                "https://example.org/fourth.png",
                "https://example.org/fifth.png",
            ]
        );
    }
    #[test]
    fn homepage_requires_an_http_url() {
        let xml = br#"<components><component type="desktop-application"><pkgname>app</pkgname><name>App</name><url type="bugtracker">https://bugs.example.org</url><url type="homepage"> https://example.org/app </url></component></components>"#;
        assert_eq!(
            parse_xml(xml).unwrap()[0].homepage.as_deref(),
            Some("https://example.org/app")
        );
        let unreachable = br#"<components><component type="desktop-application"><pkgname>app</pkgname><name>App</name><url type="homepage">javascript:alert(1)</url></component></components>"#;
        assert!(parse_xml(unreachable).unwrap()[0].homepage.is_none());
        let missing = br#"<components><component type="desktop-application"><pkgname>app</pkgname><name>App</name></component></components>"#;
        assert!(parse_xml(missing).unwrap()[0].homepage.is_none());
    }
    #[test]
    fn language_variants_use_separate_cache_files() {
        assert!(appstream_cache(true).ends_with("appstream-v2-pt.json"));
        assert!(appstream_cache(false).ends_with("appstream-v2-en.json"));
        assert_ne!(appstream_cache(true), appstream_cache(false));
    }
    #[test]
    fn screenshot_cache_names_are_stable() {
        let url = "https://example.org/shot.png";
        assert_eq!(fnv1a(url.as_bytes()), fnv1a(url.as_bytes()));
        assert_ne!(
            fnv1a(b"https://example.org/a.png"),
            fnv1a(b"https://example.org/b.png")
        );
        assert_eq!(format!("{:016x}", fnv1a(url.as_bytes())).len(), 16);
        assert!(load_screenshot("file:///tmp/shot.png").is_err());
        assert!(load_screenshot("ftp://example.org/shot.png").is_err());
        assert!(load_screenshot("").is_err());
    }
    #[test]
    fn demo_ships_descriptions_and_homepages() {
        let package = |name: &str| Package {
            name: name.into(),
            display_name: name.into(),
            version: "1.0".into(),
            description: String::new(),
            source: crate::model::Source::Official("extra".into()),
            installed_version: None,
            is_app: true,
            icon_path: None,
            aur_popularity: None,
            desktop_file: None,
        };
        let catalog = demo(vec![package("firefox"), package("kitty")]);
        let firefox = &catalog.metadata["firefox"];
        assert!(firefox.long_description.is_some());
        assert_eq!(
            firefox.homepage.as_deref(),
            Some("https://www.mozilla.org/firefox/")
        );
        assert!(firefox.screenshots.is_empty());
        let kitty = &catalog.metadata["kitty"];
        assert!(kitty.long_description.is_none());
        assert!(kitty.homepage.is_none());
        assert!(kitty.screenshots.is_empty());
    }
}
