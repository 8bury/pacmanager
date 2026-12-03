# Guia de uso

## Uso

- Digite na busca para consultar pacotes oficiais, ou pressione Enter para buscar imediatamente. O botão de filtros dentro da barra permite incluir o AUR.
- Abra Explorar para conhecer aplicativos disponíveis nos repositórios configurados, ordenados pela popularidade do pkgstats quando disponível.
- Use Categorias para filtrar os aplicativos pelos metadados AppStream.
- Abra Instalados para ver aplicativos. Ative Mostrar componentes do sistema para ver também bibliotecas e ferramentas.
- Clique no aplicativo para abrir a página dele. Use Voltar para retornar à lista.
- Na página, instale, remova ou atualize o aplicativo, abra os instalados com o botão Abrir e consulte os detalhes carregados sob demanda.
- Abra Atualizações para consultar versões novas e atualizar o sistema completo.
- Abra Notícias para ler os avisos do Arch na íntegra: a lista fica de um lado e o texto, do outro. Em janelas estreitas a leitura ocupa a página inteira e Esc volta para a lista.
- Abra Manutenção para revisar pacotes órfãos, o cache de pacotes, arquivos `.pacnew` e o histórico de transações, cada um em uma seção que abre e fecha. O cartão Espaço recuperável, no topo, soma o que dá para liberar e mostra a divisão entre cache do pacman, cache do AUR e órfãos.
- A barra lateral divide as páginas em Descobrir (Explorar e Categorias) e Sistema (Instalados, Atualizações, Notícias e Manutenção), com as contagens de atualizações e de notícias novas. Use Ajustes, no rodapé, para escolher tema, idioma, terminal e auxiliar do AUR; o popover mostra o que está valendo nesta execução, inclusive quando `--theme` ou `--lang` vêm da linha de comando, e só grava o que você escolher ali.
Os atalhos estão na tabela abaixo. As dicas nos botões e nos campos repetem a tecla correspondente, e a navegação por Tab mostra o foco em cada controle.

| Atalho | Ação |
| --- | --- |
| `Ctrl+F` | Foca a busca da barra lateral |
| `Ctrl+1` a `Ctrl+6` | Explorar, Categorias, Instalados, Atualizações, Notícias e Manutenção, na ordem da barra lateral |
| `Ctrl+R` | Recarrega a página atual |
| `Ctrl+,` | Abre os Ajustes |
| `Esc` | Fecha os Ajustes ou volta da página de um aplicativo |

A busca mostra todos os resultados correspondentes, incluindo ferramentas de terminal. O filtro de componentes do sistema se aplica à lista de instalados. Pacotes instalados fora dos repositórios configurados aparecem como Origem externa; essa indicação não confirma que vieram do AUR.

Pacotes com o mesmo nome em várias origens aparecem em uma única linha. Clique nela ou na seta para expandir as opções de repositório, incluindo o AUR quando habilitado. A seta gira para baixo e as opções aparecem com uma animação. Cada opção mostra sua origem e versão, com ações para aquele pacote. Clique novamente na linha principal ou na seta para recolher as opções. A contagem da lista considera cada nome uma vez. Ao passar o mouse, toda a linha fica destacada, incluindo a área da ação.

Consultas são executadas em segundo plano. As operações abrem um terminal para autenticação, confirmação das alterações e revisão dos arquivos do AUR, e cada confirmação mostra o comando completo que será executado, com um botão para copiar. Leia o resumo do gerenciador de pacotes antes de confirmar. O PacManager não armazena senhas nem aprova prompts automaticamente. Nas operações com o `yay` ou o `paru`, a senha do sudo é pedida no início e mantida válida durante a compilação dos pacotes do AUR (`--sudoloop`), para que a instalação não pare esperando a senha de novo.

O catálogo usa [AppStream do Arch](https://archlinux.org/packages/extra/any/archlinux-appstream-data/) para identificar aplicativos, nomes, descrições e categorias. A seção de sugestões na página de um aplicativo mostra outros aplicativos que compartilham suas categorias. A popularidade vem da [API pública do pkgstats](https://pkgstats.archlinux.de/api/doc), baseada nos relatos voluntários recebidos pelo serviço. O PacManager consulta essas estatísticas sem enviar seus pacotes instalados.

Se houver um catálogo AppStream local, ele será usado. Caso contrário, o PacManager baixa os metadados dos [servidores oficiais do Arch](https://sources.archlinux.org/other/packages/archlinux-appstream-data/), sem instalar pacotes. Os dados processados ficam em `$XDG_CACHE_HOME/pacmanager`, ou `~/.cache/pacmanager`, por 24 horas. Se uma atualização falhar, o cache anterior continua disponível. Sem dados de popularidade, os aplicativos aparecem em ordem alfabética. A busca no AUR continua disponível; as sugestões usam somente o catálogo AppStream dos repositórios oficiais.

A busca ordena os resultados por relevância. O nome exato do pacote aparece primeiro, seguido de correspondências no nome antes de correspondências apenas na descrição. Entre resultados semelhantes, aplicativos principais têm preferência sobre componentes e variantes como `-git` e `-bin`; a popularidade do pkgstats ajuda a desempatar. Nos resultados do AUR, os campos de popularidade e votos também são usados, sem misturar suas escalas com as porcentagens do pkgstats. A busca reaproveita o cache do catálogo e não faz consultas adicionais de popularidade a cada pesquisa. Sem essas estatísticas, mantém a ordenação por relevância e usa o nome como desempate.

## Atualizações e notícias do Arch

A lista de atualizações oficiais é consultada com `checkupdates` quando ele está instalado. A ferramenta vem do pacote `pacman-contrib` e usa um diretório temporário próprio, então a lista pode ser consultada sem sudo e sem sincronizar as bases locais do pacman. Quando o comando não está disponível, a consulta recorre a `pacman -Qu` sobre as bases locais. As atualizações do AUR vêm de `yay -Qua` ou `paru -Qua`, conforme o auxiliar escolhido nos Ajustes.

O PacManager não sincroniza as bases locais: a lista de atualizações vem do `checkupdates` ou, sem ele, de `pacman -Qu`, e Verificar atualizações consulta de novo sem sudo. Atualizar tudo executa a atualização completa do sistema e, quando há um auxiliar do AUR instalado, completa com as atualizações da comunidade. Pacotes protegidos por `IgnorePkg` ou `IgnoreGroup` no `pacman.conf` aparecem num grupo próprio, no fim da lista, porque a atualização do sistema os ignora e eles não entram na contagem.

No grupo AUR, cada linha começa com uma caixa de seleção. Com pelo menos uma marcada, o cabeçalho do grupo oferece Atualizar N selecionados, que roda as escolhidas numa única transação do auxiliar; Selecionar todos marca todas as linhas do grupo e vira Limpar quando já estão todas marcadas. A atualização por linha continua ali para um pacote só. As linhas dos repositórios oficiais e as ignoradas no `pacman.conf` não têm seleção: as primeiras se atualizam com Atualizar tudo.

A aba Notícias mostra até 10 itens do [feed oficial](https://archlinux.org/feeds/news/), do mais recente ao mais antigo. A página se divide entre a lista e a leitura: clique em um item, ou use Enter e Espaço pelo teclado, para abrir ao lado o texto completo publicado no feed, com parágrafos, listas, trechos de código e links. Em janelas estreitas a leitura ocupa a página inteira. Um parágrafo que contém só um comando vira um bloco com o botão Copiar. Abrir no archlinux.org leva à página original no navegador. A busca da barra lateral filtra as notícias pelo título e pelo texto.

Um item recebe o selo NOVA quando foi publicado depois da última linha `starting full system upgrade` do `/var/log/pacman.log`. Sem essa linha, a referência é a última entrada `upgraded`. Quando o log não pode ser lido, os itens dos últimos 30 dias contam como novos. Títulos que pedem intervenção manual ganham a etiqueta INTERVENÇÃO MANUAL. Itens novos ainda não lidos têm um ponto azul, e a contagem aparece ao lado de Notícias na barra lateral. Abrir um item o marca como lido; Marcar todas como lidas faz o mesmo com todos. A lista de lidas fica em `config.json`, então não volta a aparecer na próxima execução.

Enquanto houver notícias novas não lidas, a aba Atualizações mostra um aviso compacto com o título mais recente: Ler abre a notícia em Notícias e o botão de fechar marca as não lidas como lidas. A confirmação de Atualizar tudo também lembra das notícias não lidas e oferece Ler notícias antes de continuar; a decisão de atualizar continua sendo sua.

As notícias ficam em `$XDG_CACHE_HOME/pacmanager/arch-news-v2.json`, ou `~/.cache/pacmanager/arch-news-v2.json`, por 6 horas; Recarregar consulta o feed na hora. Se a consulta falhar, o cache anterior continua sendo exibido com um aviso; sem cache, a aba informa que as notícias estão indisponíveis. Apenas o feed é acessado, sem enviar dados do sistema, e nenhum item é baixado além do texto publicado.

## Página do aplicativo

Os detalhes chegam sob demanda, depois que a página abre, para que a lista continue rápida:

- Origem, versão instalada ou disponível, data da última atualização e site oficial.
- Tamanho do download e tamanho instalado, quando o repositório informa.
- Licença e mantenedor do pacote.
- Descrição longa do AppStream, quando o aplicativo publica uma.
- Até 4 capturas de tela PNG do AppStream, baixadas apenas enquanto a página está aberta e descartadas ao navegar.
- Dependências, dependências opcionais e dependências reversas em "Necessário para".

Dependências opcionais que existem nos repositórios oficiais podem ser instaladas pela própria página, sem sair para a busca. Os botões de ação acompanham o estado do pacote: instalar e remover, atualizar quando há uma versão nova e Abrir nos aplicativos instalados.

## Pacotes do AUR

A página de um pacote do AUR inclui o contexto de segurança da comunidade antes de qualquer instalação:

- Aviso quando o pacote está sinalizado como desatualizado ou órfão, sem mantenedor.
- Votos, popularidade e a data da última modificação no AUR.
- Links Ver página no AUR e Ver PKGBUILD, abertos com `xdg-open` no navegador padrão.
- Lembrete de que o pacote não tem revisão oficial e de que os arquivos de construção aparecem no terminal antes da confirmação.

## Remoção e fila de ações

A confirmação de remoção permite marcar a remoção limpa, que executa `sudo pacman -Rs pacote` e retira as dependências que deixaram de ser usadas. Sem a opção, o comando é `sudo pacman -R pacote`.

A fila reúne várias operações e executa todas em uma única janela de terminal, sem abrir uma sessão nova para cada ação. Use Adicionar à fila nas ações de cada pacote; o botão Fila aparece no rodapé da barra lateral e abre a janela Revisar a fila, com Executar fila e com a opção de remover itens um a um. As instalações oficiais rodam com `sudo pacman -Syu repositório/pacote`, as do AUR com o auxiliar escolhido e as remoções com `sudo pacman -R` ou `sudo pacman -Rs`. Remover da fila ou Limpar fila desfaz a seleção sem tocar no sistema.

Atualização de um único pacote só existe para o AUR, com `yay -S --aur --needed` ou o equivalente do `paru`. Pacotes dos repositórios oficiais não têm esse botão em lugar nenhum: `pacman -S repositório/pacote` sobre as bases locais seria uma atualização parcial, que o Arch não suporta. As linhas desses pacotes dizem que eles são atualizados com a atualização do sistema, e a página do aplicativo oferece Atualizar o sistema no lugar do botão de atualizar. [Orientação do Arch](https://wiki.archlinux.org/title/System_maintenance#Partial_upgrades_are_unsupported).

## Manutenção

A aba reúne quatro verificações, carregadas em paralelo. Cada uma é uma seção recolhível: o cabeçalho resume o resultado (quantos pacotes órfãos e quanto ocupam, o tamanho do cache, quantos arquivos `.pacnew` e a data da última mudança) e mostra um ponto laranja quando algo pede atenção ou uma marca verde quando não há nada a fazer. Clique no cabeçalho, ou use Tab e Enter, para abrir ou fechar a seção. As seções abertas ficam salvas em `config.json`; na primeira vez, todas começam fechadas. Acima das seções, o cartão Espaço recuperável soma cache do pacman, cache do AUR e órfãos, com uma barra proporcional ao que cada um representa; quando não há nada para liberar, ele mostra a marca verde.

- Pacotes órfãos: dependências que nenhum pacote instalado usa, listadas a partir de `pacman -Qdtq`. Remover órfãos executa `sudo pacman -Rns` com os nomes encontrados.
- Cache de pacotes: uso de `/var/cache/pacman/pkg` e dos clones do AUR em `~/.cache/yay` e `~/.cache/paru/clone`. Remover versões antigas executa `sudo paccache -r`, que mantém as três versões mais recentes de cada pacote e exige `pacman-contrib`. Remover pacotes não instalados apaga antes os diretórios `download-*` vazios que um download interrompido deixa no cache, com mais de uma hora, e executa `sudo pacman -Sc`. Limpar cache do AUR executa `-Sc` no auxiliar escolhido.
- Arquivos `.pacnew` e `.pacsave`: listados por `pacdiff -o` quando `pacdiff` está disponível e, sem ele, por uma varredura de `/etc` até cinco níveis. A revisão é manual: compare com o arquivo original e combine as mudanças. Cada arquivo tem um botão para copiar o caminho, e o comando `sudo pacdiff` pode ser copiado do rodapé da seção.
- Histórico de transações: as últimas 512 KB de `/var/log/pacman.log`, com até 200 entradas agrupadas por data e marcadas como instalação, atualização ou remoção. O seletor no topo filtra por tipo, a busca da barra lateral filtra por pacote, e Mostrar mais revela as entradas além das 30 primeiras.

Cada limpeza do cache explica o que faz antes do botão Limpar. Quando falta uma ferramenta, como o `paccache` sem `pacman-contrib` ou um auxiliar do AUR, a linha diz o motivo e o botão fica desativado.

As limpezas abrem o terminal e pedem confirmação, como as demais operações. Nenhum comando é executado sem que você veja a lista de pacotes afetados.

## Ajustes e idioma

O menu Ajustes, no rodapé da barra lateral, reúne:

- Aparência: claro, escuro ou automático, seguindo o tema do sistema.
- Idioma: inglês ou português.
- Auxiliar do AUR: automático, `yay` ou `paru`, conforme o que estiver instalado.
- Terminal: automático ou um dos terminais encontrados no sistema.

O popover destaca o que está valendo nesta execução, inclusive quando `--theme` ou `--lang` vieram da linha de comando, e a escolha feita ali é a única que fica salva.

As escolhas ficam em `$XDG_CONFIG_HOME/pacmanager/config.json`, ou `~/.config/pacmanager/config.json`, gravadas de forma atômica. O mesmo arquivo guarda as notícias já lidas (até 200 links) e as seções da Manutenção que você deixou abertas. O idioma automático segue `LC_ALL`, `LC_MESSAGES` e `LANG`, nessa ordem, usando português quando a locale começa por `pt` e inglês nos demais casos. As opções `--lang pt`, `--lang en` e `--lang system` e as opções `--theme` valem apenas para a execução atual, sem alterar o arquivo de configuração.

O terminal automático começa por `$TERMINAL` quando a variável aponta para um executável válido e depois procura, nesta ordem, por `kitty`, `foot`, `ghostty`, `wezterm`, `alacritty`, `konsole`, `xfce4-terminal`, `gnome-terminal` e `xterm`. O auxiliar automático usa `yay` quando ele existe e `paru` como alternativa.

## Requisitos

Linux com pacman, um terminal compatível e sudo configurado para operações oficiais. Execute a interface como seu usuário normal.

O AUR exige `yay` ou `paru`. O `pacman-contrib` é opcional e fornece `checkupdates`, usado na lista de atualizações sem sudo, `paccache`, usado na limpeza do cache, e `pacdiff`, usado para localizar arquivos `.pacnew` e `.pacsave`. Links do AUR e das notícias usam `xdg-open`, do pacote `xdg-utils`.

Pacotes dos repositórios oficiais se atualizam com Atualizar tudo, junto com o sistema; a atualização por pacote é só do AUR. Na aba Instalados, Recarregar consulta novamente os pacotes instalados.

Os ícones vêm das entradas de desktop e dos temas locais, incluindo arquivos PNG e SVG. Aplicativos sem ícone disponível recebem um símbolo genérico. Nenhum ícone é baixado da internet.

A classificação de aplicativos usa entradas de desktop e regras auxiliares. Ela pode omitir ferramentas de terminal ou programas sem metadados. Mostrar componentes do sistema permite encontrar essas exceções. Ocultar um pacote não o protege contra remoção nem o exclui das atualizações.

## Desenvolvimento

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
target/debug/pacmanager --check
```

O backend e os modelos ficam em `src/backend.rs` e `src/model.rs`. A interface fica em `src/app.rs`. As preferências, os textos e a aba Manutenção ficam em `src/config.rs`, `src/i18n.rs` e `src/maintenance.rs`; as notícias do Arch ficam em `src/news.rs` e a ordenação da busca em `src/search.rs`. Os testes usam dados controlados e não instalam, removem ou atualizam pacotes reais.

A prévia usa `--demo` e aceita `--demo-tab ABA`, `--demo-app NOME`, `--demo-search TEXTO`, `--demo-expand IDS`, `--demo-confirm`, `--demo-select`, `--demo-settings`, que abre o popover de Ajustes para conferir o layout, e `--demo-toast ESTADO`, que mostra o aviso de status em `running`, `done` ou `failed`. Todos exigem `--demo` e nenhum deles consulta ou altera pacotes.

`--check` consulta o sistema real sem executar transações, informando `pacman`, `yay`, `paru`, `checkupdates`, `paccache`, o terminal escolhido, os terminais encontrados e o catálogo. A busca no AUR tem limite de 20 segundos, as consultas a processos têm limite de 30 segundos e o feed de notícias tem limite de 15 segundos. Se a comunidade estiver indisponível, a interface mantém os resultados dos repositórios configurados e exibe o erro.

O teste de integração com o AUR real é opcional e exige pacman e acesso à rede:

```sh
cargo test --test aur_search -- --ignored
```

Para adicionar ao menu do desktop depois de compilar, execute `./install.sh` na raiz do projeto. O instalador copia o binário, a entrada de desktop e os ícones do PacMan para os diretórios do seu usuário.
