<p align="center">
  <img src="assets/destino/destino-256.png" width="160" alt="Ícone do Destino Downloader">
</p>

<h1 align="center">Destino Downloader</h1>

<p align="center"><b><i>Seu destino. Suas regras. Seus downloads.</i></b></p>

<p align="center">
Gerenciador de downloads para <b>Windows 10 e 11 (64 bits)</b>, todo em <b>português do Brasil</b>.<br>
Baixa arquivos mais rápido, retoma de onde parou, pega vídeos e torrents e se atualiza sozinho.
</p>

<p align="center">
  <a href="https://github.com/andrezote1-pixel/destino-downloader/releases/latest"><b>⬇ Baixar a versão mais recente</b></a>
</p>

<p align="center">
  <img src="docs/destino/01-janela-principal.png" alt="Janela principal do Destino Downloader" width="900">
</p>

Projeto pessoal do Prof. Me. André Gonzaga Aires, construído sobre o
[Prism](https://github.com/FortoGraphy/prism-download-manager) (licença MIT), com ideias do
[Mister Download Manager](https://github.com/anefzaoui/misterdownloadmanager) e do JDownloader.

---

## Sumário

- [Instalação](#instalação)
- [Conhecendo a tela](#conhecendo-a-tela)
- [Todas as funções](#todas-as-funções)
- [Extensão do navegador](#extensão-do-navegador)
- [Atalhos de teclado](#atalhos-de-teclado)
- [Para quem quer mexer no código](#para-quem-quer-mexer-no-código)
- [Limitações conhecidas](#limitações-conhecidas)
- [Licença e créditos](#licença-e-créditos)

---

## Instalação

1. Abra a página de [versões (Releases)](https://github.com/andrezote1-pixel/destino-downloader/releases/latest) e baixe o arquivo `Destino.Downloader_X.Y.Z_x64-setup.exe`.
2. Rode o instalador. Na primeira vez o Windows pode mostrar *"O Windows protegeu o computador"*, porque o programa não tem certificado pago: clique em **Mais informações › Executar assim mesmo**.
3. Siga as telas. O programa é instalado só para o seu usuário (não pede senha de administrador) e cria o atalho na área de trabalho.
4. Na primeira abertura, três telas rápidas ajudam a ligar a extensão do navegador e confirmar a pasta de downloads e o tema.

**Atualizações:** depois de instalado, o Destino Downloader procura versões novas sozinho. Quando
encontra uma, mostra *"Atualizando sozinho em 20 s"*, baixa, instala e reinicia — os downloads
continuam de onde pararam. Se houver algo baixando, ele espera terminar. Cada versão é assinada
digitalmente, e o programa recusa qualquer arquivo de atualização sem essa assinatura.

---

## Conhecendo a tela

A janela foi pensada para ter só o necessário à vista.

| Parte | Para que serve |
|---|---|
| **Barra de título** | Ícone, nome e os menus *Arquivo, Downloads, Ações, Ferramentas e Ajuda*. |
| **Botão Adicionar** | Cola o link que estiver copiado. A setinha ao lado abre as outras formas de adicionar (veja abaixo). |
| **Busca** | Procura pelo nome do arquivo, endereço ou descrição (`Ctrl K`). |
| **Madrugada · 01:00** | Mostra a fila agendada e abre o Agendador. |
| **Pausar / Continuar tudo, Pasta, Opções** | Os três atalhos do dia a dia. |
| **Abas** | *Todos, Baixando, Na fila, Concluídos, Com erro* (e *Lixeira*). Aba vazia some. O filtro *Todos os tipos* mostra só vídeos, músicas, programas etc. |
| **Lista** | Cada download numa linha: nome, barra de progresso e uma frase fácil (*"620 MB de 1,0 GB · faltam 2 min"*), com o botão certo na própria linha — *Pausar*, *Abrir*, *Renovar link* ou *Tentar de novo*. |
| **Rodapé** | Velocidade total, limite (quando ligado), espaço livre e se o navegador está conectado. |

<table>
  <tr>
    <td width="50%"><img src="docs/destino/02-adicionar.png" alt="Menu do botão Adicionar"><br><sub><b>Botão Adicionar:</b> colar link, abrir .torrent, vários links, vídeo de uma página e a fila da madrugada.</sub></td>
    <td width="50%"><img src="docs/destino/03-detalhes.png" alt="Gaveta de detalhes"><br><sub><b>Gaveta de detalhes:</b> abre com duplo clique — quanto falta, partes do arquivo, pasta, endereço e registro.</sub></td>
  </tr>
</table>

---

## Todas as funções

### ⚡ Baixar mais rápido e sem perder nada

- **Download acelerado:** divide o arquivo em várias partes baixadas ao mesmo tempo (até 32 conexões por arquivo) e vai redistribuindo o trabalho até o último byte, para nenhuma conexão ficar parada.
- **Retomar de onde parou:** queda de energia, PC desligado ou internet caindo — o download continua sem perder o que já foi baixado (quando o servidor permite; a gaveta de detalhes avisa se não permitir).
- **Novas tentativas automáticas:** se a conexão falhar, tenta de novo sozinho (20 vezes por padrão, com espera crescente).
- **Retomar ao abrir o programa:** o que estava baixando quando o programa fechou continua sozinho.
- **Conferência de integridade (checksum):** quando o site informa o código de verificação do arquivo, o programa confere se ele chegou inteiro.
- **Ao terminar este download:** clique com o botão direito num download (ou abra os detalhes) e escolha desligar, suspender, hibernar, bloquear o computador, fechar o Destino ou tocar um som quando **aquele** download terminar — com a mesma contagem regressiva que dá para cancelar. Se ele for um compactado, a ação espera a extração acabar.
- **Link expirado:** muitos links de download valem só por algumas horas. Quando um vence no meio do caminho, abre a janela **"O link expirou"**: mostra o que foi guardado e deixa colar o link novo, abrir a página de origem ou esperar o link novo ser copiado. O download continua do ponto em que parou.

<p align="center"><img src="docs/destino/04-link-expirado.png" alt="Janela O link expirou" width="760"></p>

### 📁 Organização automática

- **Uma pasta para cada download:** tudo vai para a pasta **Downloads** do Windows, numa pasta com o nome do arquivo — `Downloads\Edital SES-TO 2026\Edital SES-TO 2026.pdf`. As partes de um mesmo compactado (`curso.part1.rar`, `curso.part2.rar`) ficam juntas. Dá para desligar em *Opções › Downloads*.
- **Categorias:** Vídeo, Música, Imagens, Compactados, Programas, Documentos, Jogos, Torrents e Outros, escolhidas pela extensão do arquivo. Dá para criar as suas.
- **Quando o arquivo já existe:** perguntar, renomear, substituir ou pular.
- **Selecionar vários:** cada linha tem uma caixinha; marque os downloads que quiser (ou a caixinha do topo, para todos) e a barra de cima vira ações: **Iniciar, Pausar, Abrir, Abrir pasta, Copiar links, Excluir** e **Mais**. Ctrl+clique e Shift+clique também funcionam.
- **Lixeira:** downloads removidos da lista vão para a lixeira e podem ser restaurados.
- **Manter na lista:** um cadeado impede que o download seja apagado sem querer.
- **Arquivo sumido:** se você mover ou apagar um arquivo baixado, a lista avisa.
- **Arrastar para fora:** arraste o ícone de um download concluído para uma pasta, um e-mail ou um chat.

### 📦 Extração automática

- **`.zip`, `.7z` e `.rar` se extraem sozinhos** quando terminam de baixar, inclusive os divididos em partes (`curso.part1.rar`, `filme.7z.001`, `fotos.zip.001`, `.r00`): o programa espera **todas** as partes chegarem e extrai na própria pasta do download.
- **Senhas salvas:** em *Opções › Downloads › Extração de arquivos* você guarda as senhas que costuma usar (as de sites de cursos, por exemplo). Elas são testadas em ordem e ficam **protegidas pelo Windows** para o seu usuário (DPAPI): outro usuário ou outro computador não consegue lê-las.
- **Nenhuma senha serviu?** A linha mostra *"precisa de senha para extrair"* com o botão **Informar senha**; dá para marcar *"Salvar para os próximos arquivos"*.
- **Apagar o compactado depois** (opcional), só quando tudo saiu certo. Arquivos com caminhos perigosos (`..\`) são barrados.

### 🌙 Filas, agendador e limites

<p align="center"><img src="docs/destino/08-agendador.png" alt="Agendador" width="760"></p>

- **Filas:** *Principal* e *Madrugada* já vêm prontas; dá para criar outras e definir quantos downloads cada uma baixa ao mesmo tempo.
- **Agendador:** começa (e para) sozinho num horário, todos os dias, em dias específicos ou numa data só. A *Madrugada* vem marcada para 01:00.
- **Ao terminar a fila:** não fazer nada, tocar um som, fechar o programa, suspender, hibernar, desligar, bloquear a tela ou rodar um comando — com contagem regressiva que dá para cancelar.
- **Despertar o computador** para começar a fila no horário.
- **Limitador de velocidade:** desligado por padrão. Quando precisar, `Ctrl L` liga e o rodapé oferece limites rápidos (10 MB/s, 2 MB/s, 256 KB/s). Também dá para limitar uma fila ou um download só.

### 🎬 Vídeos e transmissões

<table>
  <tr>
    <td width="50%"><img src="docs/destino/10-baixar-video.png" alt="Baixar vídeo"></td>
    <td width="50%"><img src="docs/destino/09-baixar-arquivo.png" alt="Baixar arquivo"></td>
  </tr>
</table>

- **YouTube e centenas de sites:** escolha a qualidade (de 480p a 4K/8K, HDR), o formato (MP4, MKV) ou **só o áudio em MP3**.
- **Só uma parte do vídeo:** marque o início e o fim e baixe apenas o trecho.
- **Playlists:** baixa todos os vídeos de uma lista.
- **Legendas em português:** vídeos do YouTube e de outros sites vêm com a legenda na língua original **e** uma em português do Brasil (a do canal ou a tradução automática do site), dentro do vídeo. **Clipes de música** vêm só com a **letra**, no tempo da música (LRCLIB). **Filmes e séries** baixados por link ou torrent ganham uma legenda `.pt-BR.srt` ao lado, da OpenSubtitles (com a sua chave grátis) ou do Podnapisi — *Opções › Downloads › Legendas em português*.
- **Músicas com cara de álbum:** ao baixar uma música (ou um clipe), o Destino procura no iTunes e no Deezer e grava **capa do álbum, artista, nome, álbum, ano, faixa e gênero** dentro do arquivo, com o nome "Artista - Música". Se não achar com certeza, o arquivo fica como veio. A **letra** é opcional, na própria janela de baixar.
- **Instagram e Facebook:** o vídeo vem inteiro e com som (o site manda áudio e vídeo separados; o Destino junta os dois).
- **Legenda feita por IA, dentro do Destino:** vídeo que veio sem nenhuma legenda (Instagram, aulas…) ganha uma na língua falada, feita no próprio computador, sem outro programa (o reconhecimento de voz whisper.cpp vem embutido; o modelo de voz é baixado uma vez). No clique direito de qualquer vídeo ou áudio: **Criar legenda com IA** ou **Transcrever em texto (IA)**.
- **Legendas, capítulos e SponsorBlock** (pular trechos de patrocínio), configuráveis em *Opções › Navegador › Vídeo e transmissões*.
- **Assistir enquanto baixa:** o botão ▷ **Assistir agora** (na linha, no menu ou nos detalhes) abre o vídeo no **VLC, MPC-HC, MPC-BE, PotPlayer ou mpv** — o primeiro que estiver instalado, ou no navegador se não houver nenhum. O download passa a **baixar em ordem**, do começo para o fim, e se você pular para outro ponto do vídeo uma conexão vai buscar aquele trecho na hora. Funciona com downloads comuns e com torrents.
- **Transmissões HLS e DASH** (`.m3u8`, `.mpd`): o programa junta os pedaços e entrega um arquivo só.
- **Ferramentas de vídeo e áudio:** *Converter* para outro formato e *Diminuir* o tamanho de um arquivo (menu *Ferramentas*).

<p align="center"><img src="docs/destino/14-assistir.png" alt="Assistir agora e Ao terminar este download" width="760"></p>

### 🧲 Torrents

<p align="center"><img src="docs/destino/11-adicionar-torrent.png" alt="Adicionar torrent" width="560"></p>

- **Arquivos `.torrent` e links magnet** (o Chrome pergunta uma vez se pode abrir os links magnet no Destino).
- **Escolher os arquivos** antes de começar, com filtro por extensão (`*.mkv, *.srt`).
- **Saúde do torrent numa frase:** *"Boa: 34 pessoas enviando"*, *"Fraca: 2 pessoas enviando"* ou *"Parada: ninguém enviando agora"*.
- **Rastreadores sempre atualizados:** todo dia o Destino pega a lista da comunidade com os rastreadores que estão funcionando e soma a todo torrent — torrent parado acha gente mais rápido.
- **Rastreadores extras** adicionados a todo torrent (*Opções › Avançado › Conexão*).
- **Compartilhar depois de terminar:** um torrent concluído continua enviando para outras pessoas enquanto o programa está aberto, até a **proporção** (1,0 = devolveu tanto quanto baixou) ou o **tempo** que você escolher; a linha mostra *"compartilhando · ↑ 820 KB/s · proporção 0,52"* e o menu tem **Parar de compartilhar**.
- **Limite de envio só para torrents**, separado do limite de download (*Opções › Velocidade e agenda › Torrents*).
- **Baixar em ordem** (para assistir enquanto baixa), por torrent ou para todos os novos.

### 🔗 Vários links de uma vez

<p align="center"><img src="docs/destino/12-varios-links.png" alt="Vários links" width="760"></p>

- **Colar uma lista de links:** o programa mostra todos, com tipo e tamanho, para marcar o que baixar.
<p align="center"><img src="docs/destino/13-pacotes.png" alt="Pacotes de links verificados" width="660"></p>

- **Pacotes (como no JDownloader):** os links que formam um mesmo arquivo — as partes de um `.rar` ou de um `.7z` — viram um **pacote**, com nome editável e **uma pasta só para ele**. Cada pacote pode ir para uma **fila** diferente (por exemplo, o curso inteiro para a *Madrugada*).
- **Verificar links:** antes de baixar, o botão confere em cada servidor se o arquivo ainda existe e qual o tamanho; os que estão fora do ar ficam com um ponto vermelho e saem da seleção.
- **Padrões numéricos:** `arquivo[001-120].jpg` vira 120 links.
- **Captura de site:** percorre as páginas de um site e lista os arquivos encontrados, com filtros por tipo, tamanho e profundidade (*Ferramentas › Captura de site*).
- **Área de transferência:** quando você copia um link de download, o programa oferece baixar (pode ser desligado). No YouTube, basta clicar com o botão direito num vídeo e escolher **Copiar endereço do link**: o Destino abre na hora a janela para baixar, com as qualidades.
- **Converter na hora de baixar:** na janela de download aparece **Converter para**. Escolha e, ao terminar, fica **só o arquivo final** na pasta:
  - **PDF → Word** (editável), **Word → PDF**, texto puro;
  - **planilhas:** Excel ↔ CSV ↔ ODS ↔ XLS, e planilha → PDF;
  - **PowerPoint → PDF**;
  - **livros:** PDF, Word ou texto viram **EPUB** (Kindle, Kobo…).
  Usa o Word, o Excel e o PowerPoint do próprio computador; os livros usam o pandoc, baixado sozinho na primeira vez. Também dá para converter depois: clique direito › **Converter para**.
- **Livro direto no iPad:** escolha **Livro para o iPad (app Livros)**. Ao terminar, abre um QR code: aponte a câmera do iPad (no mesmo Wi-Fi), toque no botão e em **Abrir em Livros**, e o livro fica salvo no app. Também funciona para EPUB e PDF já baixados (clique direito › **Mandar para o iPad**).
- **Google Drive, MediaFire, Mega, Pixeldrain e Dropbox (como no JDownloader):** cole ou copie o link da página e o Destino baixa **o arquivo de verdade**, não a página. Pastas compartilhadas viram a lista de todos os arquivos para marcar. Documentos, planilhas e apresentações do Google vêm como Word, Excel e PowerPoint. Os arquivos do **Mega** chegam criptografados e o próprio Destino os abre ao terminar.
- **iPhone comanda o PC:** em *Ferramentas › Celular*, aponte a câmera do iPhone para o QR code. Abre uma página (dá para pôr na Tela de Início) onde você cola qualquer link e o computador começa a baixar na hora; a lista mostra o andamento, com Pausar e Continuar, e os arquivos prontos têm **Salvar no iPhone**. Com um Atalho do iPhone, o botão **Compartilhar** de qualquer app manda o link para o PC **de qualquer lugar**, não só de casa (o link passa por um canal secreto do ntfy.sh; mandado com o PC desligado, começa quando ele ligar).
- **Telegram:** copie o link de um post de canal público (`t.me/canal/123`) e o Destino abre a janela para baixar o vídeo.
- **App Destino para iPhone e iPad:** baixa arquivos, torrents e links do Drive, MediaFire, Mega… **no próprio iPhone** (os arquivos ficam no app Arquivos › No meu iPhone › Destino), ou manda o link para o Destino do PC, de qualquer lugar. Vídeos do YouTube e afins vão pelo PC. Instale o `.ipa` da página de versões (*Destino para iPhone*) pelo SideStore ou AltStore. Continua baixando em segundo plano e com a tela bloqueada, com Atividade ao Vivo (tela bloqueada e Ilha Dinâmica) e widgets de tela bloqueada e de tela de início.
- **Tudo na pasta Downloads:** todo download vai direto para a pasta Downloads, sem subpastas (dá para ligar "uma pasta para cada download" nas Configurações). O som de "download concluído" vem desligado.
- **Arrastar e soltar:** solte links ou arquivos `.torrent` em qualquer lugar da janela.

### 🤖 Modelos de IA

- Busca e baixa modelos do **Hugging Face** (incluindo os arquivos `.gguf`), com espelho alternativo para quando o site principal estiver lento (*Ferramentas › Modelos de IA*).

### 🛡️ Segurança e privacidade

- **Antivírus:** pode passar o antivírus em cada arquivo concluído (*Opções › Avançado › Segurança e antivírus*).
- **Proxy:** do sistema, HTTP(S) ou SOCKS5 (*Opções › Avançado › Proxy*).
- **Atualizações assinadas:** só instala versões com a assinatura do projeto.
- Nada é enviado para servidores do projeto: o programa conversa só com os sites de onde você baixa e com o GitHub para ver se há versão nova.

### 🎨 Aparência e conforto

<table>
  <tr>
    <td width="50%"><img src="docs/destino/07-opcoes-aparencia.png" alt="Aparência"></td>
    <td width="50%"><img src="docs/destino/05-opcoes-downloads.png" alt="Opções de downloads"></td>
  </tr>
</table>

- **Tema Destino Dark** (verde-esmeralda e grafite), tema claro ou seguir o Windows, cores de destaque e contraste reforçado.
- **Linhas compactas** e **tamanho da interface** (100% a 200%) no menu *Ferramentas*.
- **Janela mini** (`Ctrl Shift M`): uma janelinha sempre visível com o andamento.
- **Bandeja do Windows:** o botão fechar esconde o programa perto do relógio, onde ele continua baixando; o ícone muda quando há download em andamento.
- **Iniciar com o Windows** (minimizado na bandeja, se quiser).
- **Notificações e sons** ao concluir, com sons próprios ou escolhidos por você.
- **Estatísticas:** quanto foi baixado hoje, nos últimos 7 e 30 dias, os sites mais usados e o volume por categoria.
- **Opções em 6 seções** — *Geral, Downloads, Navegador, Velocidade e agenda, Aparência e Avançado* —, com busca e as partes técnicas dobradas.

### ⚙️ Para usuários avançados

- **Linha de comando e MCP:** outros programas (e assistentes de IA) podem mandar downloads para o Destino (*Opções › Avançado › MCP e CLI*).
- **Conexões por servidor, tentativas, tamanho dos segmentos** e outros ajustes do motor em *Opções › Downloads* e *Avançado*.

---

## Extensão do navegador

<p align="center"><img src="docs/destino/06-opcoes-navegador.png" alt="Ligar a extensão" width="760"></p>

A extensão vem junto com o instalador e faz o navegador entregar os downloads ao Destino:

- **Captura de downloads:** clicou para baixar no Chrome, Edge, Brave, Opera ou Vivaldi? O arquivo vai direto para o Destino. Segurando `Alt`, o navegador baixa normalmente.
- **Vídeos da página:** o ícone da extensão mostra **as duas melhores opções** de vídeo encontradas na página, já com a qualidade escrita — *"4K · MP4 · 10,4 MB"*, *"HD 720p · MP4 · 3,4 MB"* — e um botão *Baixar*.
- **Menu do botão direito:** *Baixar com o Destino Downloader* em links, imagens e vídeos, e também *baixar todos os links*, *todas as imagens* ou *todos os vídeos* da página.
- **Links magnet** abrem no Destino.

**Como ligar (uma vez só):** no programa, abra *Opções › Navegador* e siga os 3 passos:
1. abra `chrome://extensions`;
2. ligue o **Modo do desenvolvedor** (canto superior direito);
3. clique em **Carregar sem compactação** e escolha a pasta indicada pelo programa
   (`%LOCALAPPDATA%\Destino Downloader\extension\chromium`).

Depois disso a extensão se recarrega sozinha a cada atualização do programa.

---

## Atalhos de teclado

| Atalho | O que faz |
|---|---|
| `Ctrl V` | Baixa o link copiado (fora de um campo de texto) |
| `Ctrl N` | Abre *Adicionar link* |
| `Ctrl K` ou `Ctrl F` | Busca |
| `Ctrl ,` | Opções |
| `Ctrl L` | Liga/desliga o limitador de velocidade |
| `Ctrl Shift M` | Janela mini |
| `Espaço` | Pausa ou continua os selecionados |
| `Enter` | Abre o arquivo (ou os detalhes, se ainda estiver baixando) |
| `Del` / `Shift Del` | Remove da lista / remove apagando os arquivos |
| `F2` | Propriedades do download |
| `Ctrl A` | Seleciona todos |
| `Esc` | Fecha a gaveta de detalhes |

---

## Para quem quer mexer no código

O GitHub monta o instalador sozinho: em **Actions › Windows › Run workflow**, marcando
*publicar*, os testes rodam e o instalador assinado vai para a página de versões com o
`latest.json` que o programa usa para se atualizar. A chave de assinatura fica no segredo
`TAURI_SIGNING_PRIVATE_KEY` do repositório.

Para compilar no próprio Windows é preciso [Rust](https://rustup.rs), [Node.js 24](https://nodejs.org)
e as ferramentas de compilação C++ do Visual Studio:

```bat
npm ci --prefix app
npm ci --prefix extension
npm run build --prefix extension
node scripts/build-sidecar.mjs --target x86_64-pc-windows-msvc
cd app
npx tauri build --target x86_64-pc-windows-msvc --bundles nsis
```

O instalador sai em `target\x86_64-pc-windows-msvc\release\bundle\nsis\`.

```
app/                interface (React + TypeScript) e o programa Windows (Tauri 2, em app/src-tauri)
  src/styles/       sistema de design Destino Dark (destino.css e destino-v11.css)
  src/views/        janela principal, gaveta de detalhes, opções e demais janelas
crates/prism-engine motor de download (conexões, segmentos, retomada)
crates/prism-core   núcleo (filas, agendador, categorias, pastas, vídeos, torrents)
extension/          extensão do navegador (só PT-BR)
assets/destino/     ícone oficial em PNG (16 a 1024), ICO e versões da bandeja
docs/destino/       as imagens deste README
```

Os nomes internos `prism-*` foram mantidos de propósito: trocá-los não muda nada para quem usa
e só dificultaria trazer correções do Prism no futuro.

---

## Limitações conhecidas

- **Compartilhar torrent** só acontece com o programa aberto; ao fechar e abrir de novo, os torrents já concluídos não voltam a compartilhar.
- **Assistir enquanto baixa** depende do servidor aceitar pedir partes do arquivo (quase todos aceitam); vídeos do YouTube e transmissões HLS/DASH só podem ser assistidos depois de prontos, porque o programa junta áudio e vídeo no final.
- **Extração:** `.zip`, `.7z` e `.rar` (incluindo RAR5). Outros formatos (`.tar.gz`, `.iso`) ficam como estão.

---

## Licença e créditos

MIT. O Destino Downloader é baseado no Prism — © 2026 Jan Sechovec e colaboradores do Prism —
e mantém o aviso de licença original em [LICENSE](LICENSE). yt-dlp, FFmpeg e librqbit são
projetos à parte, com licenças próprias (ver [THIRD_PARTY.md](THIRD_PARTY.md)).

Ícone, tema Destino Dark e adaptação para o português: Prof. Me. André Gonzaga Aires.
