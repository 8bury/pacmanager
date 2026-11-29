//! Interface text for Brazilian Portuguese and English.
//!
//! Every key is declared once, with the Brazilian Portuguese and the English
//! value side by side, so a key can never exist in only one language. The
//! `strings!` macro generates `Strings` and its two instances, `PT_BR` and
//! `EN`. `active_lang` holds the language chosen for the current process.
use std::sync::atomic::{AtomicU8, Ordering};

macro_rules! strings {
    ($($field:ident => $pt:expr, $en:expr;)*) => {
        /// Interface text for one language.
        pub struct Strings {
            $(pub $field: &'static str,)*
        }

        pub const PT_BR: Strings = Strings { $($field: $pt,)* };

        pub const EN: Strings = Strings { $($field: $en,)* };

        #[cfg(test)]
        impl Strings {
            fn entries(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($field), self.$field),)*]
            }
        }
    };
}

/// Language chosen by the user. `System` follows the locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum LangPreference {
    #[default]
    System,
    PtBr,
    En,
}

/// A language the interface can be shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    PtBr,
    En,
}

const UNSET: u8 = 0;
const PT_BR_ID: u8 = 1;
const EN_ID: u8 = 2;
static ACTIVE_LANG: AtomicU8 = AtomicU8::new(UNSET);

strings! {
    // Navigation
    nav_explore => "Explorar", "Explore";
    nav_categories => "Categorias", "Categories";
    nav_installed => "Instalados", "Installed";
    nav_updates => "Atualizações", "Updates";
    nav_maintenance => "Manutenção", "Maintenance";
    nav_preferences => "Preferências", "Preferences";

    // Search
    search_packages => "Buscar pacotes", "Search packages";
    searching => "Buscando", "Searching";
    filters => "Filtros", "Filters";
    search_filter_installed => "Filtrar instalados", "Filter installed";
    search_filter_updates => "Filtrar atualizações", "Filter updates";
    search_filter_maintenance => "Filtrar manutenção", "Filter maintenance";
    search_also_in => "Buscar também em", "Also search in";
    aur_label => "AUR", "AUR";
    aur_community_desc => "Pacotes da comunidade, sem revisão oficial", "Community packages, without official review";
    aur_install_helper_hint => "Instale o yay para usar o AUR", "Install yay to use the AUR";

    // Explore and categories
    title_explore => "Explorar", "Explore";
    title_search_results => "Resultados da busca", "Search results";
    title_categories => "Categorias", "Categories";
    subtitle_explore => "Aplicativos disponíveis nos seus repositórios", "Applications available in your repositories";
    section_popular => "Populares", "Popular";
    section_applications => "Aplicativos", "Applications";
    see_all => "Ver todos", "See all";
    all_chip => "Todos", "All";
    all_applications => "Todos os aplicativos", "All applications";
    empty_explore_title => "Nenhum aplicativo por aqui", "No applications here";
    empty_explore_body => "Os repositórios configurados não oferecem aplicativos aqui.", "The configured repositories offer no applications here.";
    empty_category_title => "Nenhum aplicativo nesta categoria", "No applications in this category";
    empty_category_body => "Os repositórios configurados não oferecem aplicativos com metadados. Use a busca para consultar outros pacotes.", "The configured repositories offer no applications with metadata. Use the search to look up other packages.";
    empty_search_title => "Nenhum resultado", "No results";
    empty_search_aur_body => "Tente outro nome ou uma palavra da descrição.", "Try another name or a word from the description.";
    empty_search_no_aur_body => "Tente outro nome ou inclua o AUR nos filtros da busca.", "Try another name or include the AUR in the search filters.";
    empty_filter_title => "Nada encontrado", "Nothing found";
    empty_filter_body => "Nenhum pacote desta lista corresponde ao filtro.", "No package in this list matches the filter.";
    loading => "Carregando…", "Loading…";

    // Installed
    title_installed => "Instalados", "Installed";
    system_packages_toggle => "Pacotes do sistema", "System packages";
    system_packages_tooltip => "Mostrar também bibliotecas e componentes do sistema", "Also show libraries and system components";
    reload => "Recarregar", "Reload";
    empty_installed_title => "Nenhum aplicativo instalado", "No applications installed";
    empty_installed_body => "Ative Pacotes do sistema para ver todos os pacotes.", "Turn on System packages to see all packages.";
    package_one => "pacote", "package";
    package_many => "pacotes", "packages";
    app_one => "aplicativo", "application";
    app_many => "aplicativos", "applications";
    result_one => "resultado", "result";
    result_many => "resultados", "results";
    file_one => "arquivo", "file";
    file_many => "arquivos", "files";
    repo_available_many => "repositórios disponíveis", "repositories available";

    // Updates and Arch news
    title_updates => "Atualizações", "Updates";
    update_all => "Atualizar tudo", "Update all";
    check_updates => "Verificar atualizações", "Check for updates";
    check_updates_tooltip => "Consultar as versões novas dos pacotes instalados", "Check for new versions of installed packages";
    sync_repos => "Atualizar repositórios", "Sync repositories";
    sync_repos_tooltip => "Sincronizar os índices e consultar as atualizações disponíveis", "Sync the indexes and check for available updates";
    up_to_date => "Tudo em dia", "Up to date";
    one_update_available => "1 atualização disponível", "1 update available";
    updates_available_suffix => "atualizações disponíveis", "updates available";
    empty_updates_body => "Seus pacotes estão nas versões mais recentes. Atualize os repositórios para verificar de novo.", "Your packages are on the latest versions. Sync the repositories to check again.";
    updates_error_title => "Não foi possível verificar", "Could not check";
    updates_error_body => "Confira o aviso acima e tente atualizar os repositórios.", "Check the notice above and try syncing the repositories.";
    arch_news_title => "Notícias do Arch", "Arch news";
    arch_news_new_badge => "NOVA", "NEW";
    arch_news_read_more => "Ler mais", "Read more";
    arch_news_dismiss => "Dispensar", "Dismiss";
    arch_news_show_all => "Ver todas", "Show all";
    arch_news_hide => "Ocultar", "Hide";

    // Package details
    back => "Voltar", "Back";
    back_tooltip => "Voltar (Esc)", "Back (Esc)";
    install => "Instalar", "Install";
    update => "Atualizar", "Update";
    remove => "Remover", "Remove";
    open => "Abrir", "Open";
    open_app => "Abrir aplicativo", "Open application";
    details => "Detalhes", "Details";
    installed_badge => "INSTALADO", "INSTALLED";
    installed_label => "Instalado", "Installed";
    meta_package => "PACOTE", "PACKAGE";
    meta_installed => "INSTALADO", "INSTALLED";
    meta_available => "DISPONÍVEL", "AVAILABLE";
    meta_source => "ORIGEM", "SOURCE";
    meta_download_size => "TAMANHO DO DOWNLOAD", "DOWNLOAD SIZE";
    meta_installed_size => "TAMANHO INSTALADO", "INSTALLED SIZE";
    meta_license => "LICENÇA", "LICENSE";
    meta_maintainer => "MANTENEDOR", "MAINTAINER";
    meta_updated => "ATUALIZADO EM", "UPDATED ON";
    meta_homepage => "SITE", "HOMEPAGE";
    link_homepage => "Site oficial", "Homepage";
    label_maintainer => "Mantenedor", "Maintainer";
    label_updated => "Atualizado em", "Updated on";
    not_installed => "Não instalado", "Not installed";
    not_found => "Não encontrado", "Not found";
    local_origin_notice => "Este pacote foi instalado de uma origem externa e não é atualizado por aqui.", "This package was installed from an external source and is not updated here.";
    aur_warning_notice => "Pacote da comunidade AUR, sem revisão oficial. Revise os arquivos de construção no terminal.", "Community AUR package, without official review. Review the build files in the terminal.";
    aur_out_of_date_warning => "Este pacote está sinalizado como desatualizado no AUR.", "This package is flagged as out of date on the AUR.";
    aur_orphan_warning => "Este pacote está órfão no AUR, sem mantenedor.", "This package is orphaned on the AUR, with no maintainer.";
    aur_tag_out_of_date => "Desatualizado", "Out of date";
    aur_tag_orphan => "Órfão", "Orphaned";
    aur_view_page => "Ver página no AUR", "View AUR page";
    aur_view_pkgbuild => "Ver PKGBUILD", "View PKGBUILD";
    aur_votes => "Votos", "Votes";
    aur_popularity => "Popularidade", "Popularity";
    section_description => "Descrição", "Description";
    section_screenshots => "Capturas de tela", "Screenshots";
    section_dependencies => "Dependências", "Dependencies";
    section_optional_deps => "Dependências opcionais", "Optional dependencies";
    section_required_by => "Necessário para", "Required by";
    section_related => "Aplicativos relacionados", "Related applications";
    loading_details => "Carregando detalhes…", "Loading details…";
    open_link_failed => "Não foi possível abrir o link", "Could not open the link";
    source_aur => "Comunidade · AUR", "Community · AUR";
    source_external => "Origem externa", "External source";
    source_official => "Oficial", "Official";

    // Queue
    add_to_queue => "Adicionar à fila", "Add to queue";
    in_queue => "Na fila", "In queue";
    queue_label => "Fila", "Queue";
    queue_review => "Revisar fila", "Review queue";
    queue_clear => "Limpar fila", "Clear queue";
    queue_run => "Executar fila", "Run queue";
    queue_modal_title => "Revisar a fila", "Review the queue";
    queue_modal_body => "Confira as operações que serão executadas no terminal.", "Check the operations that will run in the terminal.";
    queue_to_install => "Para instalar", "To install";
    queue_to_remove => "Para remover", "To remove";
    queue_empty => "A fila está vazia.", "The queue is empty.";
    remove_from_queue => "Remover da fila", "Remove from queue";

    // Confirmations
    cancel => "Cancelar", "Cancel";
    confirm_install_body => "O terminal mostrará os pacotes e as dependências antes da confirmação.", "The terminal will show the packages and dependencies before confirmation.";
    confirm_aur_note => "Revise o PKGBUILD e os arquivos do AUR antes de continuar.", "Review the PKGBUILD and the AUR files before continuing.";
    confirm_update_official_body => "O terminal mostrará a transação antes da confirmação.", "The terminal will show the transaction before confirmation.";
    confirm_update_aur_body => "O terminal mostrará os arquivos de construção do AUR antes da confirmação.", "The terminal will show the AUR build files before confirmation.";
    confirm_partial_upgrade_note => "Atualizar apenas este pacote pode causar incompatibilidades no Arch. A atualização completa é recomendada.", "Updating only this package can cause incompatibilities on Arch. A full update is recommended.";
    confirm_remove_body => "O gerenciador verificará se outros pacotes dependem deste aplicativo. Confira o resumo no terminal.", "The manager will check whether other packages depend on this application. Check the summary in the terminal.";
    confirm_remove_recursive => "Remover também os pacotes que dependem dele", "Also remove the packages that depend on it";
    confirm_upgrade_title => "Atualizar o sistema completo?", "Update the whole system?";
    confirm_upgrade_body => "O terminal atualizará os repositórios e todos os pacotes. Confira a transação e mantenha o terminal aberto até terminar.", "The terminal will update the repositories and every package. Check the transaction and keep the terminal open until it finishes.";
    confirm_sync_title => "Atualizar os repositórios?", "Sync the repositories?";
    confirm_sync_body => "O terminal sincronizará os índices sem instalar pacotes. Ao terminar, a lista de atualizações será recarregada.", "The terminal will sync the indexes without installing packages. When it finishes, the update list reloads.";
    confirm_sync_note => "Depois da sincronização, use Atualizar tudo antes de atualizar pacotes individuais para evitar incompatibilidades no Arch.", "After syncing, use Update all before updating individual packages to avoid incompatibilities on Arch.";
    confirm_sync_action => "Sincronizar", "Sync";
    confirm_orphans_title => "Remover pacotes órfãos?", "Remove orphan packages?";
    confirm_orphans_body => "O terminal mostrará os pacotes órfãos antes da confirmação. Órfãos são dependências que nenhum pacote instalado usa.", "The terminal will show the orphan packages before confirmation. Orphans are dependencies that no installed package uses.";
    confirm_orphans_action => "Remover órfãos", "Remove orphans";
    confirm_cache_title => "Limpar o cache de pacotes?", "Clean the package cache?";
    confirm_cache_body => "O terminal mostrará o que será removido antes da confirmação.", "The terminal will show what will be removed before confirmation.";
    confirm_cache_action => "Limpar cache", "Clean cache";
    demo_no_command_notice => "Esta prévia não executa comandos.", "This preview runs no commands.";

    // Maintenance
    title_maintenance => "Manutenção", "Maintenance";
    subtitle_maintenance => "Limpeza e diagnóstico do sistema", "System cleanup and diagnostics";
    maint_orphans_title => "Pacotes órfãos", "Orphan packages";
    maint_orphans_desc => "Dependências que nenhum pacote instalado usa.", "Dependencies that no installed package uses.";
    maint_orphans_empty => "Nenhum pacote órfão encontrado.", "No orphan packages found.";
    maint_orphans_remove => "Remover órfãos", "Remove orphans";
    maint_cache_title => "Cache de pacotes", "Package cache";
    maint_cache_desc => "Versões antigas baixadas pelo pacman e pelo yay que podem ser removidas.", "Older versions downloaded by pacman and yay that can be removed.";
    maint_cache_pacman => "pacman", "pacman";
    maint_cache_aur => "AUR", "AUR";
    maint_cache_total => "Total", "Total";
    maint_cache_clean_old => "Remover versões antigas", "Remove old versions";
    maint_cache_clean_unused => "Remover pacotes não instalados", "Remove uninstalled packages";
    maint_cache_clean_aur => "Limpar cache do AUR", "Clean the AUR cache";
    maint_history_title => "Histórico de transações", "Transaction history";
    maint_history_empty => "Nenhuma transação registrada.", "No transactions recorded.";
    maint_history_installed => "instalado", "installed";
    maint_history_upgraded => "atualizado", "upgraded";
    maint_history_removed => "removido", "removed";
    maint_pacnew_title => "Arquivos .pacnew", "Pacnew files";
    maint_pacnew_desc => "Arquivos de configuração novos que precisam de revisão manual.", "New configuration files that need a manual review.";
    maint_pacnew_empty => "Nenhum arquivo .pacnew encontrado.", "No pacnew files found.";
    maint_pacnew_hint => "Compare com o arquivo original e combine as mudanças manualmente.", "Compare with the original file and merge the changes by hand.";

    // Preferences
    pref_theme => "Tema", "Theme";
    theme_light => "Claro", "Light";
    theme_dark => "Escuro", "Dark";
    theme_system => "Igual ao sistema", "Same as system";
    pref_language => "Idioma", "Language";
    lang_system => "Igual ao sistema", "Same as system";
    lang_pt => "Português (Brasil)", "Portuguese (Brazil)";
    lang_en => "Inglês", "English";
    pref_terminal => "Terminal", "Terminal";
    pref_aur_helper => "Auxiliar do AUR", "AUR helper";
    pref_auto => "Automático", "Automatic";

    // Status bar
    status_done => "Concluído", "Done";
    status_failed => "Falhou", "Failed";
    status_terminal => "Executando no terminal", "Running in the terminal";
    status_demo_noop => "Prévia: nenhuma operação foi executada.", "Preview: no operation was run.";
    dismiss => "Dispensar", "Dismiss";

    // Categories from catalog::CATEGORY_DEFINITIONS
    cat_graphics => "Criatividade", "Creativity";
    cat_office => "Produtividade", "Productivity";
    cat_development => "Desenvolvimento", "Development";
    cat_audiovideo => "Multimídia", "Multimedia";
    cat_network => "Internet", "Internet";
    cat_game => "Jogos", "Games";
    cat_education => "Educação", "Education";
    cat_science => "Ciência", "Science";
    cat_system => "Sistema", "System";
    cat_utility => "Utilitários", "Utilities";
}

fn locale_lang(value: &str) -> Lang {
    if value.trim().to_ascii_lowercase().starts_with("pt") {
        Lang::PtBr
    } else {
        Lang::En
    }
}

/// Language from the first locale variable that is set: `LC_ALL`,
/// `LC_MESSAGES`, then `LANG`. Anything that is not Portuguese is English.
pub fn detect_system_lang() -> Lang {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default();
    locale_lang(&locale)
}

pub fn resolve_lang(pref: LangPreference) -> Lang {
    match pref {
        LangPreference::System => detect_system_lang(),
        LangPreference::PtBr => Lang::PtBr,
        LangPreference::En => Lang::En,
    }
}

/// Language in use. Before `set_active_lang` it follows the system locale.
pub fn active_lang() -> Lang {
    match ACTIVE_LANG.load(Ordering::Relaxed) {
        PT_BR_ID => Lang::PtBr,
        EN_ID => Lang::En,
        _ => detect_system_lang(),
    }
}

pub fn set_active_lang(lang: Lang) {
    let id = match lang {
        Lang::PtBr => PT_BR_ID,
        Lang::En => EN_ID,
    };
    ACTIVE_LANG.store(id, Ordering::Relaxed);
}

impl Lang {
    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::PtBr => &PT_BR,
            Lang::En => &EN,
        }
    }

    pub fn is_pt(self) -> bool {
        self == Lang::PtBr
    }

    /// Title for an AppStream category id. Unknown ids fall back to the
    /// category list title.
    pub fn category_title(self, id: &str) -> &'static str {
        let strings = self.strings();
        match id {
            "Graphics" => strings.cat_graphics,
            "Office" => strings.cat_office,
            "Development" => strings.cat_development,
            "AudioVideo" => strings.cat_audiovideo,
            "Network" => strings.cat_network,
            "Game" => strings.cat_game,
            "Education" => strings.cat_education,
            "Science" => strings.cat_science,
            "System" => strings.cat_system,
            "Utility" => strings.cat_utility,
            _ => strings.title_categories,
        }
    }

    /// Count followed by the singular or plural label for this language.
    pub fn plural(self, count: usize, one: &str, many: &str) -> String {
        let label = if count == 1 { one } else { many };
        format!("{count} {label}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys whose Brazilian Portuguese and English values are equal on purpose.
    const SHARED: &[&str] = &[
        "aur_label",
        "maint_cache_pacman",
        "maint_cache_aur",
        "maint_cache_total",
        "pref_terminal",
        "cat_network",
    ];

    #[test]
    fn every_key_is_filled_in_both_languages() {
        let pt = PT_BR.entries();
        let en = EN.entries();
        assert_eq!(pt.len(), en.len());
        for ((key, pt), (en_key, en)) in pt.iter().zip(en.iter()) {
            assert_eq!(key, en_key);
            for value in [pt, en] {
                assert!(!value.is_empty(), "{key} is empty");
                assert_eq!(value.trim(), *value, "{key} has surrounding spaces");
                assert!(!value.contains('\u{2014}'), "{key} uses an em dash");
            }
            if pt == en {
                assert!(SHARED.contains(key), "{key} is not translated");
            }
        }
    }

    #[test]
    fn strings_follows_the_language() {
        assert_eq!(Lang::PtBr.strings().nav_installed, PT_BR.nav_installed);
        assert_eq!(Lang::En.strings().nav_installed, EN.nav_installed);
        assert_eq!(Lang::PtBr.strings().nav_installed, "Instalados");
        assert_eq!(Lang::En.strings().nav_installed, "Installed");
        assert!(Lang::PtBr.is_pt());
        assert!(!Lang::En.is_pt());
        assert_eq!(Lang::PtBr.strings().install, "Instalar");
        assert_eq!(Lang::En.strings().install, "Install");
    }

    #[test]
    fn locale_detection_reads_the_language_prefix() {
        assert_eq!(locale_lang("pt_BR.UTF-8"), Lang::PtBr);
        assert_eq!(locale_lang("pt"), Lang::PtBr);
        assert_eq!(locale_lang("PT-pt"), Lang::PtBr);
        assert_eq!(locale_lang(" pt_BR "), Lang::PtBr);
        assert_eq!(locale_lang("en_US.UTF-8"), Lang::En);
        assert_eq!(locale_lang("C.UTF-8"), Lang::En);
        assert_eq!(locale_lang(""), Lang::En);
        assert!(matches!(detect_system_lang(), Lang::PtBr | Lang::En));
    }

    #[test]
    fn preference_resolution_covers_every_choice() {
        assert_eq!(resolve_lang(LangPreference::PtBr), Lang::PtBr);
        assert_eq!(resolve_lang(LangPreference::En), Lang::En);
        assert_eq!(resolve_lang(LangPreference::System), detect_system_lang());
        assert_eq!(LangPreference::default(), LangPreference::System);
    }

    #[test]
    fn active_language_follows_set_active_lang() {
        set_active_lang(Lang::En);
        assert_eq!(active_lang(), Lang::En);
        set_active_lang(Lang::PtBr);
        assert_eq!(active_lang(), Lang::PtBr);
    }

    #[test]
    fn category_titles_cover_the_catalog_definitions() {
        let ids = [
            "Graphics",
            "Office",
            "Development",
            "AudioVideo",
            "Network",
            "Game",
            "Education",
            "Science",
            "System",
            "Utility",
        ];
        let fallback = Lang::En.strings().title_categories;
        for id in ids {
            let pt = Lang::PtBr.category_title(id);
            let en = Lang::En.category_title(id);
            assert!(!pt.is_empty() && !en.is_empty(), "{id} has no title");
            assert!(en != fallback, "{id} uses the fallback title");
        }
        assert_eq!(Lang::PtBr.category_title("Graphics"), "Criatividade");
        assert_eq!(Lang::En.category_title("Graphics"), "Creativity");
        assert_eq!(Lang::En.category_title("Unknown"), fallback);
        assert_eq!(
            Lang::PtBr.category_title("Unknown"),
            Lang::PtBr.strings().title_categories
        );
    }

    #[test]
    fn plural_picks_the_label_for_the_count() {
        let pt = Lang::PtBr.strings();
        assert_eq!(
            Lang::PtBr.plural(0, pt.package_one, pt.package_many),
            "0 pacotes"
        );
        assert_eq!(
            Lang::PtBr.plural(1, pt.package_one, pt.package_many),
            "1 pacote"
        );
        assert_eq!(
            Lang::PtBr.plural(2, pt.package_one, pt.package_many),
            "2 pacotes"
        );
        let en = Lang::En.strings();
        assert_eq!(
            Lang::En.plural(1, en.result_one, en.result_many),
            "1 result"
        );
        assert_eq!(
            Lang::En.plural(5, en.result_one, en.result_many),
            "5 results"
        );
    }
}
