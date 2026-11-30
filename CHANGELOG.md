# Changelog

## 0.4.0 · 2026-11-30

- Nova base visual: a fonte Inter (Regular, SemiBold e Bold) vem embutida no binário, com a licença OFL ao lado, no lugar das fontes do sistema. As cores usam os mesmos valores do novo desenho, com menu flutuante e janelas arredondadas.
- Barra lateral flutuante com busca e atalho Ctrl+F, seções Descobrir e Sistema, contagens simples e Ajustes no rodapé. As páginas abrem com Ctrl+1 a Ctrl+6, Ctrl+R recarrega a página atual e Ctrl+, abre os Ajustes.
- Botões em cápsula, ícones circulares, filtros, etiquetas, controles segmentados e foco visível pelo teclado redesenhados em todas as telas, com animações de abrir e fechar mais suaves.
- Os cartões do Explorar e das Categorias mostram a descrição em até duas linhas, em vez de cortá-la cedo.
- Os Ajustes mostram o tema e o idioma em uso na execução atual, inclusive quando `--theme` e `--lang` vêm da linha de comando, e continuam salvando só o que você escolher ali.
- Cada operação mostra o comando exato que o terminal vai executar, com o botão de copiar, tanto nas confirmações quanto nos rodapés da Manutenção e na página do aplicativo.
- Nova aba Notícias com o texto completo dos avisos do Arch dentro do app: a lista fica de um lado e a leitura, do outro. Os artigos mantêm parágrafos, listas, trechos de código e links, os comandos aparecem em blocos com o botão Copiar e títulos que pedem intervenção manual ganham uma etiqueta própria.
- Notícias novas não lidas têm um ponto azul e uma contagem ao lado de Notícias na barra lateral. Abrir uma notícia a marca como lida, e a lista de lidas fica salva entre execuções.
- O cartão alto de notícias na aba Atualizações deu lugar a um aviso compacto, mostrado só enquanto há notícias não lidas, com Ler e fechar. A confirmação de Atualizar tudo também lembra das notícias não lidas.
- Manutenção reorganizada em seções recolhíveis, com ícone, resumo e estado no cabeçalho (ponto laranja quando algo pede atenção, marca verde quando está tudo certo). Um cartão no topo soma o espaço recuperável e divide o total entre cache do pacman, cache do AUR e órfãos.
- Cada limpeza do cache explica o que faz e, quando falta uma ferramenta, por que está indisponível. O histórico ganhou filtro por tipo, ícones por ação e Mostrar mais, os arquivos `.pacnew` ganharam o botão de copiar o caminho e o comando `sudo pacdiff` pode ser copiado.
- As telas se adaptam a janelas estreitas: a leitura das notícias ocupa a página inteira, a faixa de metadados esconde colunas opcionais, as linhas de atualização mostram só a versão nova e os cabeçalhos com ação continuam alinhados.
- Opções `--demo-settings` e `--demo-expand` para abrir o popover de Ajustes e seções na prévia, e `scripts/demo-shot.sh` passa a encontrar o binário no diretório de build configurado no Cargo.

## 0.3.1 · 2026-11-29

- Refinamento visual em todas as telas novas: cartão de notícias do Arch com cabeçalho unificado, metadados da página do aplicativo em bloco único com colunas proporcionais, avisos do AUR consolidados com etiquetas de desatualizado e órfão, dependências opcionais em cartão próprio e lista recolhível de dependências longas.
- Aba Manutenção com barra proporcional de uso do cache (pacman e AUR), divisórias sutis nos órfãos e arquivos `.pacnew`, indicação em monoespaçada do `sudo pacdiff` e histórico alinhado por data com etiquetas de ação.
- Menu de Preferências mais legível com divisórias por seção, modal de fila com ícones dos aplicativos e botões de ação alinhados na mesma altura.
- Pipeline de CI e Release mais rápido, usando o linker `mold`, compilação release paralela, remoção de dependências apt desnecessárias e jobs paralelos com cache compartilhado.

## 0.3.0 · 2026-11-29

- Notícias do Arch Linux na aba Atualizações, com destaque para os avisos publicados depois da última atualização registrada no `/var/log/pacman.log`.
- Atualizações oficiais consultadas com `checkupdates`, sem sudo e sem sincronizar os bancos locais. Quando a ferramenta não está disponível, a consulta usa `pacman -Qu` sobre os bancos locais, e sincronizar os repositórios continua disponível com `pacman -Sy`.
- Página do aplicativo mais completa, carregando sob demanda tamanho de download e de instalação, licença, mantenedor, site oficial, dependências, dependências opcionais instaláveis, dependências reversas em "Necessário para", descrição longa e capturas de tela PNG do AppStream. Aplicativos instalados ganham o botão Abrir.
- Contexto de segurança para pacotes do AUR: avisos de pacote desatualizado ou órfão, votos, popularidade, data da última atualização e links diretos para a página no AUR e para o PKGBUILD.
- Suporte ao `paru` além do `yay`, com detecção de `$TERMINAL` e de mais terminais (`ghostty`, `wezterm`, `konsole`, `xfce4-terminal`). A escolha fica no menu de Preferências e é salva em `~/.config/pacmanager/config.json`.
- Opção de remoção limpa (`pacman -Rs`) na confirmação de remoção e fila de ações para executar várias instalações e remoções em uma única janela de terminal.
- Nova aba Manutenção, com pacotes órfãos, uso e limpeza do cache do pacman e do AUR (`paccache -r` e `pacman -Sc`), arquivos `.pacnew` e `.pacsave` e histórico do `pacman.log` agrupado por data.
- Interface em português e inglês, seguindo o idioma do sistema, com seletor nas Preferências e a opção `--lang`.
- Pipeline de CI/CD com jobs paralelos, validação do pacote de release e teste do instalador antes de publicar.

## 0.2.2 · 2026-11-16

- O Explorar abre em cerca de 1 segundo, em vez de 15: o catálogo não passa mais pela ordenação da busca, que era refeita a cada comparação.
- Instalados e buscas carregam em cerca de metade do tempo, com as consultas ao pacman em paralelo.

## 0.2.1 · 2026-11-16

- Atualizar tudo e as operações do AUR pedem a senha do sudo só no início e a mantêm válida durante a compilação dos pacotes, sem um segundo pedido que expirava enquanto ninguém olhava o terminal.

## 0.2.0 · 2026-11-14

- Cabeçalhos de página com título grande, contagem e ações alinhadas à direita.
- Seções do Explorar separadas por espaço, sem divisórias.
- Ícones genéricos com a inicial do aplicativo sobre uma cor própria.
- Confirmação centralizada com fundo escurecido, ação nomeada e remoção em vermelho.
- Página do aplicativo sem descrição repetida, com metadados em cartão e avisos destacados.
- Chips de categoria com opção Todos, interruptor de pacotes do sistema e botões consistentes.
- Estados vazios ilustrados, avisos de erro em faixa e barra de status dispensável.
- Barra lateral com nome do app, busca com foco visível, contador em cápsula,
  ícone próprio para Atualizações e tema escolhido num menu de Aparência.
- Filtro da busca alinhado ao campo, com indicação quando o AUR está incluído.
- Atalhos Ctrl+F para buscar e Esc para voltar da página do aplicativo.
- Animações suaves de hover em botões, navegação e destaque.
- Opções `--demo-search` e `--demo-confirm` para revisar mais telas no modo demo.

## 0.1.1 · 2026-10-05

- Ícone do PacMan no menu do desktop e na janela do aplicativo.
- Identificador da janela alinhado à entrada de desktop em Wayland e X11.
- Instalador para o usuário, incluindo ícones e caminho absoluto do executável.
- Screenshots refeitas com a interface atual.
- Script para empacotar a release com os recursos de instalação.

## 0.1.0 · 2026-10-05

Primeira versão pública do PacManager.

- Interface gráfica para pacotes do Arch Linux e derivados, escrita em Rust com egui/eframe.
- Catálogo AppStream, categorias e ordenação pela popularidade do pkgstats.
- Busca nos repositórios configurados e no AUR.
- Listas de instalados e atualizações, com páginas de detalhes dos aplicativos.
- Instalação, remoção e atualização pelo terminal, preservando autenticação e confirmação.
- Temas claro, escuro e do sistema, com preferência salva.
- Modo de demonstração e verificação do backend sem transações.
- Binário para Linux x86_64, entrada de desktop e checksums SHA-256.
