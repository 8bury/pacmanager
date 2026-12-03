<div align="center">

# PacManager

Uma loja de aplicativos para Arch Linux e derivados, feita em Rust.

[![Release](https://img.shields.io/github/v/release/8bury/pacmanager?color=2563eb)](https://github.com/8bury/pacmanager/releases/latest)
[![CI](https://github.com/8bury/pacmanager/actions/workflows/ci.yml/badge.svg)](https://github.com/8bury/pacmanager/actions/workflows/ci.yml)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue.svg)](LICENSE)

[Baixar](https://github.com/8bury/pacmanager/releases/latest) · [Guia de uso](docs/usage.md) · [Reportar um problema](https://github.com/8bury/pacmanager/issues)

</div>

![PacManager mostrando o catálogo de aplicativos com dados reais de AppStream e pkgstats](docs/design/pacmanager-explore-live.png)

Encontre aplicativos, consulte os pacotes instalados e acompanhe as atualizações em uma interface inspirada na Mac App Store. O PacManager usa os repositórios configurados no seu sistema e permite buscar no AUR.

## O que você pode fazer

- Explorar aplicativos por categoria e popularidade, com metadados do AppStream e pkgstats.
- Buscar pacotes oficiais e incluir resultados do AUR, que também entram na ordenação por relevância.
- Ver aplicativos instalados, com a opção de mostrar bibliotecas e componentes do sistema.
- Abrir a página de um aplicativo com tamanhos de download e instalação, licença, mantenedor, site oficial, dependências, dependências reversas, capturas de tela do AppStream e o botão Abrir nos aplicativos instalados.
- Consultar atualizações com `checkupdates`, sem sudo, e ler as notícias do Arch na íntegra em uma aba própria, com a lista de um lado e o texto do outro, os comandos prontos para copiar e um aviso das notícias não lidas antes de atualizar.
- Avaliar pacotes do AUR com avisos de pacote desatualizado ou órfão, votos, popularidade, última atualização e links para a página no AUR e o PKGBUILD.
- Instalar, remover e atualizar pacotes pelo terminal, com remoção limpa (`pacman -Rs`) e uma fila que reúne várias ações em uma única janela.
- Cuidar da manutenção do sistema em uma aba própria, com seções recolhíveis que resumem cada verificação: pacotes órfãos, cache do pacman e do AUR, arquivos `.pacnew` e `.pacsave` e o histórico do `pacman.log`. Um cartão no topo soma o espaço recuperável e divide o total entre cache do pacman, cache do AUR e órfãos.
- Navegar pela barra lateral, dividida em Descobrir e Sistema, e abrir os Ajustes no rodapé para trocar tema, idioma, terminal e auxiliar do AUR. Os Ajustes mostram o que está em uso nesta execução, inclusive quando `--theme` e `--lang` vêm da linha de comando.
- Conferir o comando exato de cada operação antes de confirmar: as confirmações, os rodapés da Manutenção e a página do aplicativo mostram a linha que o terminal vai executar, com o botão de copiar.
- Alternar entre os temas claro, escuro e do sistema e entre português e inglês. As preferências ficam salvas.
- Experimentar a interface no modo de demonstração, sem alterar pacotes.

A interface usa egui/eframe com OpenGL e funciona em sessões Wayland e X11. A versão atual é `0.4.0`.

## Screenshots

As capturas desta seção usam o modo de demonstração, com dados fictícios. Os ícones disponíveis dependem dos aplicativos e temas instalados no sistema.

| Explorar no tema claro | Explorar no tema escuro |
| --- | --- |
| ![Catálogo no tema claro](docs/design/pacmanager-explore.png) | ![Catálogo no tema escuro](docs/design/pacmanager-dark.png) |

| Detalhes de um aplicativo | Atualizações disponíveis |
| --- | --- |
| ![Página do GIMP no tema escuro](docs/design/pacmanager-dark-app.png) | ![Lista de atualizações](docs/design/pacmanager-updates.png) |

<details>
<summary>Ver categorias e janela compacta</summary>

![Navegação por categorias](docs/design/pacmanager-categories.png)

![Interface em uma janela compacta](docs/design/pacmanager-compact.png)

</details>

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+1` a `Ctrl+6` | Abre Explorar, Categorias, Instalados, Atualizações, Notícias e Manutenção |
| `Ctrl+F` | Foca a busca da barra lateral, que filtra a página aberta |
| `Ctrl+R` | Recarrega a página atual |
| `Ctrl+,` | Abre os Ajustes |
| `Esc` | Fecha os Ajustes ou volta da página de um aplicativo |

As dicas nos botões e nos campos repetem o atalho correspondente, e a navegação por Tab mostra o foco em cada controle.

## Instalação

### Requisitos

- Arch Linux ou uma distribuição baseada em Arch, com `pacman`.
- Sessão gráfica Wayland ou X11 com suporte a OpenGL.
- `sudo` configurado para as operações dos repositórios oficiais.
- Um terminal compatível. O PacManager respeita `$TERMINAL` e procura, nesta ordem, por `kitty`, `foot`, `ghostty`, `wezterm`, `alacritty`, `konsole`, `xfce4-terminal`, `gnome-terminal` e `xterm`.
- `yay` ou `paru`, caso você queira instalar, remover ou atualizar pacotes do AUR. As Preferências permitem escolher qual usar.
- `pacman-contrib` é opcional: fornece `checkupdates`, usado para consultar atualizações sem sudo, e `paccache`, usado na limpeza do cache.
- `xdg-utils` é opcional: fornece `xdg-open`, usado nos links do AUR, do site oficial e das notícias.
- Para as notícias do Arch, o acesso à rede é opcional. Sem ele, o PacManager usa o cache local e informa o problema.

Execute o PacManager como seu usuário normal. Ele abre um terminal quando precisa autenticar ou confirmar uma operação.

### Binário da release

Baixe `pacmanager-v0.4.0-linux-x86_64.tar.gz` e `SHA256SUMS` na [página da release](https://github.com/8bury/pacmanager/releases/tag/v0.4.0). Na pasta dos downloads:

```sh
sha256sum --check SHA256SUMS
tar -xzf pacmanager-v0.4.0-linux-x86_64.tar.gz
cd pacmanager-v0.4.0-linux-x86_64
./install.sh
```

O instalador copia o binário e o ícone do PacMan para os diretórios do seu usuário e registra o aplicativo no menu do desktop. Ele usa Python 3 para configurar o caminho do executável. Para executar `pacmanager` no terminal, mantenha `~/.local/bin` no seu `PATH`.

O binário é destinado a Linux x86_64 com glibc. A versão inicial foi compilada e verificada no CachyOS. Para outras arquiteturas, compile a partir do código.

### Compilar a partir do código

Você precisa de Rust 1.98 ou mais recente, Cargo e ferramentas de compilação. No Arch, `base-devel` fornece essas ferramentas.

```sh
git clone https://github.com/8bury/pacmanager.git
cd pacmanager
cargo build --locked --release
./target/release/pacmanager
```

Para instalar o binário compilado e seu ícone no menu do desktop, execute `./install.sh` na raiz do projeto.

## Experimente sem alterar o sistema

```sh
pacmanager --demo
pacmanager --demo --theme dark
pacmanager --demo --lang en
pacmanager --demo --demo-app firefox
pacmanager --demo --demo-tab updates
pacmanager --demo --demo-tab updates --demo-select
pacmanager --demo --demo-tab news --demo-expand news1
pacmanager --demo --demo-tab maintenance --demo-expand orphans,history
pacmanager --demo --demo-search editor
pacmanager --demo --demo-app gimp --demo-confirm
pacmanager --demo --demo-tab updates --demo-toast running
```

`--demo-confirm` abre a confirmação da ação principal do aplicativo aberto ou, sem aplicativo, a da atualização completa. `--demo-expand` abre seções na prévia, separadas por vírgula: `orphans`, `cache`, `pacnew` e `history` na Manutenção e `news1`, `news2`... na ordem das notícias. `--demo-select` marca as duas primeiras atualizações do AUR, para conferir a seleção da aba Atualizações. `--demo-toast ESTADO` mostra o aviso de status flutuante em `running`, `done` ou `failed`, sem executar nada.

Ao executar pelo Cargo, passe os argumentos depois de `--`:

```sh
cargo run --release -- --demo --theme dark
```

Use `--theme light`, `--theme dark` ou `--theme system` para escolher a aparência apenas naquela execução, e `--lang pt`, `--lang en` ou `--lang system` para o idioma. As duas opções ficam salvas quando escolhidas em Preferências na barra lateral; na linha de comando valem apenas para aquela execução. `--help` mostra as opções disponíveis.

## Como as operações funcionam

As consultas rodam em segundo plano. Instalações, remoções e atualizações abrem um terminal para você conferir o comando, autenticar e confirmar as mudanças. Antes de cada operação, a confirmação mostra o comando completo, com um botão para copiar. O PacManager não armazena senhas nem responde aos prompts automaticamente. As ações marcadas na fila rodam em sequência, em uma única janela de terminal.

A lista de atualizações usa `checkupdates` quando ele está instalado, sem sudo e sem tocar nas bases locais; sem `pacman-contrib`, ela lê as bases locais com `pacman -Qu`. As notícias do Arch ficam na aba Notícias. Enquanto houver notícias publicadas depois da última atualização registrada no `/var/log/pacman.log` que você ainda não leu, a aba Atualizações e a confirmação de Atualizar tudo mostram um aviso.

As atualizações individuais existem só para o AUR, porque atualizar um pacote oficial sozinho seria uma atualização parcial, que o Arch não suporta. Pacotes dos repositórios oficiais se atualizam com **Atualizar sistema completo**, e o que o `pacman.conf` manda ignorar aparece num grupo separado. Consulte o [guia de uso](docs/usage.md) para os comandos executados, as limitações e os detalhes do catálogo e cache.

## Desenvolvimento

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
```

Os testes usam dados controlados e não executam transações reais. O teste opcional de integração com o AUR exige `pacman` e acesso à rede:

```sh
cargo test --locked --test aur_search -- --ignored
```

`pacmanager --check` consulta o backend e o catálogo do sistema sem instalar, remover ou atualizar pacotes.

### Lançar uma versão

As releases são compiladas pelo GitHub Actions e só quando acionadas manualmente. Atualize `version` no `Cargo.toml` e adicione a seção `## X.Y.Z · data` ao `CHANGELOG.md`, envie o commit e abra **Actions → Release → Run workflow**. A opção **rascunho** (padrão) cria a release `vX.Y.Z` como rascunho, com o pacote, `SHA256SUMS` e as notas tiradas do changelog, para revisar e publicar pela página de releases. **publicada** publica direto. O workflow falha se a versão já tiver release ou tag.

### Janelas fora da área de trabalho

Capturas e testes com janela rodam numa sessão sway headless, para não abrir janelas nem roubar o foco no desktop. Instale `sway` e `grim` (e `gdb` para o teste de travamento):

```sh
bash scripts/demo-shot.sh .cache/updates.png --demo-tab updates --theme dark
python3 scripts/test-wayland-focus.py
bash scripts/headless.sh COMANDO   # qualquer outro comando com janela
```

`demo-shot.sh` salva só a janela do modo demo. `test-wayland-focus.py` oculta a janela no scratchpad do sway, força novos frames e falha se a thread da janela ficar presa em `eglSwapBuffers`, a causa do aviso de "não está respondendo" no Wayland. Por isso o PacManager desativa a espera de VSync do EGL.

| Arquivo | Responsabilidade |
| --- | --- |
| `src/app.rs` | Interface, navegação, preferências e fila de ações |
| `src/backend.rs` | Consultas e operações com pacman, `yay` e `paru` |
| `src/catalog.rs` | AppStream, popularidade, capturas de tela e cache |
| `src/config.rs` | Preferências salvas em `~/.config/pacmanager/config.json` |
| `src/design.rs` | Temas e componentes visuais |
| `src/i18n.rs` | Textos em português e inglês |
| `src/icons.rs` | Ícones locais e entradas de desktop |
| `src/maintenance.rs` | Órfãos, cache, `.pacnew` e histórico do pacman |
| `src/model.rs` | Modelos de pacotes |
| `src/news.rs` | Notícias do Arch, texto completo dos artigos e data da última atualização |
| `src/search.rs` | Ordenação dos resultados da busca |

Encontrou um erro? [Abra uma issue](https://github.com/8bury/pacmanager/issues) com a versão do PacManager, sua distribuição, o terminal usado e os passos para reproduzir. Contribuições são bem-vindas.

## Licença

[MIT](LICENSE). As referências visuais estão documentadas em [docs/design/references.md](docs/design/references.md).
