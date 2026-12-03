#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Official(String),
    Aur,
    Local,
}

#[derive(Clone, Debug, Default)]
pub struct AurPopularity {
    pub popularity: f64,
    pub votes: u64,
}

#[derive(Clone, Debug)]
pub struct Package {
    pub name: String,
    pub display_name: String,
    pub version: String,
    pub description: String,
    pub source: Source,
    pub installed_version: Option<String>,
    pub is_app: bool,
    pub icon_path: Option<String>,
    pub aur_popularity: Option<AurPopularity>,
    /// `.desktop` file name (`firefox.desktop`) or absolute path, for installed apps.
    pub desktop_file: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionalDep {
    pub package: String,
    pub description: String,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AurInfo {
    pub pkgbase: String,
    pub maintainer: Option<String>,
    pub out_of_date: Option<i64>,
    pub last_modified: Option<i64>,
    pub num_votes: u64,
    pub popularity: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackageDetails {
    pub download_size: Option<String>,
    pub installed_size: Option<String>,
    pub licenses: Vec<String>,
    pub url: Option<String>,
    pub packager: Option<String>,
    pub build_date: Option<String>,
    pub depends_on: Vec<String>,
    pub optional_deps: Vec<OptionalDep>,
    pub required_by: Vec<String>,
    pub aur: Option<AurInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheTarget {
    PacmanKeepRecent, // sudo paccache -r (keep last 3 versions)
    PacmanUnused,     // sudo pacman -Sc
    Aur,              // <helper> -Sc
}

#[derive(Clone, Debug)]
pub enum Operation {
    Install(Package),
    Remove(Package),
    RemoveRecursive(Package),
    Update(Package),
    /// Várias atualizações do AUR numa única transação do auxiliar.
    UpdateAur(Vec<Package>),
    Upgrade,
    Batch {
        install: Vec<Package>,
        remove: Vec<Package>,
        remove_recursive: bool,
    },
    RemoveOrphans(Vec<String>),
    CleanCache(CacheTarget),
}

#[derive(Clone, Debug, Default)]
pub struct Capabilities {
    pub pacman: bool,
    pub yay: bool,
    pub paru: bool,
    pub checkupdates: bool,
    pub paccache: bool,
    pub terminal: bool,
    pub aur_helpers: Vec<String>,
    pub terminals: Vec<String>,
}

impl Capabilities {
    pub fn has_aur_helper(&self) -> bool {
        self.yay || self.paru
    }
}

// Backend API: capabilities() -> Capabilities, installed() -> Result<Vec<Package>, String>,
// search(query: &str, include_aur: bool) -> Result<Vec<Package>, String>,
// updates() -> Result<Vec<Package>, String>, execute(&Operation) -> Result<(), String>.
// All blocking functions must be called by UI workers, never in the render loop.
