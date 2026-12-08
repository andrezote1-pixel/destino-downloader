<p align="center">
  <img src="assets/destino/destino-256.png" width="128" alt="Destino Downloader">
</p>

<h1 align="center">Destino Downloader</h1>

<p align="center"><b><i>Seu destino. Suas regras. Seus downloads.</i></b></p>

<p align="center">
Gerenciador de downloads para <b>Windows 10 e 11 (x64)</b>, todo em <b>português do Brasil</b>,
com a praticidade do IDM, a organização do Windows 98, o vidro do Aero/Liquid Glass e o tema
<b>Destino Dark</b> (verde-esmeralda, prata e grafite).
</p>

Projeto pessoal do Prof. Me. André Gonzaga Aires, construído sobre o
[Prism](https://github.com/FortoGraphy/prism-download-manager) (licença MIT).

---

## O que ele faz

| Recurso | Como funciona |
|---|---|
| **Download acelerado** | Divide o arquivo em até 32 partes baixadas ao mesmo tempo e redistribui as partes até o último byte. |
| **Retomar de onde parou** | Queda de energia, PC desligado ou internet caindo: continua sem perder o que já baixou. |
| **Pasta automática** | Tudo vai para a pasta **Downloads** do Windows, numa pasta com o nome do arquivo: `Downloads\ubuntu-26.04\ubuntu-26.04.iso`. As partes de um mesmo compactado (`curso.part1.rar`, `curso.part2.rar`) ficam juntas em `Downloads\curso\`. Dá para desligar em *Opções › Downloads*. |
| **Link expirado** | Abre a janela *O link expirou*: mostra o que foi preservado, cola o link novo, abre a página de origem ou espera o link aparecer na área de transferência. |
| **Vídeos** | YouTube e outros sites: MP4 na qualidade escolhida ou só o áudio em MP3, legendas, capítulos e trechos de patrocínio. |
| **Torrent** | Arquivos `.torrent` e links magnéticos, com escolha de arquivos, filtro por extensão (`*.mkv, *.srt`) e categoria *Torrents*. |
| **Capturar links** | Cola vários links de uma vez e mostra a lista para escolher o que baixar. |
| **Organização** | Categorias (Vídeos, Músicas, Imagens, Compactados, Programas, Documentos, Jogos, Torrents, Outros), filas *Principal* e *Madrugada* (01:00) e agendador. |
| **Navegador** | Extensão para Chrome, Edge, Brave, Opera e Vivaldi: os downloads vão para o programa, e os links magnéticos abrem nele (o Chrome pergunta uma vez). |

## Como ficou

| | |
|---|---|
| ![Janela principal](docs/destino/01-janela-principal.png) | ![Progresso](docs/destino/02-progresso.png) |
| ![Link expirado](docs/destino/03-link-expirado.png) | ![Aparência](docs/destino/04-aparencia.png) |

## Como gerar o instalador (.exe)

Não precisa instalar nada de programação no PC. O GitHub monta o instalador sozinho:

1. Crie um repositório **vazio** na sua conta do GitHub (por exemplo, `destino-downloader`).
2. Envie esta pasta para ele (ou peça para o Claude enviar, com o GitHub conectado).
3. Abra a aba **Actions**: o fluxo **Windows** roda os testes e monta o instalador em uns 15–25 minutos.
4. Baixe o artefato **Destino-Downloader-Windows-x64** e rode o `.exe`.

Na primeira vez, o Windows mostra *"O Windows protegeu o computador"* (o programa não tem
certificado pago). Clique em **Mais informações › Executar assim mesmo**.

Para publicar uma versão: crie a tag `v1.0.0` — o instalador vai para a página *Releases*.

### Compilar no próprio Windows (opcional)

Precisa de [Rust](https://rustup.rs), [Node.js 24](https://nodejs.org) e das ferramentas de
compilação do Visual Studio (C++). Depois:

```bat
npm ci --prefix app
npm ci --prefix extension
npm run build --prefix extension
node scripts/build-sidecar.mjs --target x86_64-pc-windows-msvc
cd app
npx tauri build --target x86_64-pc-windows-msvc --bundles nsis
```

O instalador sai em `target\x86_64-pc-windows-msvc\release\bundle\nsis\`.

## Extensão do navegador

O instalador já traz a extensão. Em **Opções › Integração com o navegador** o programa mostra o
passo a passo: abrir `chrome://extensions`, ligar o **Modo do desenvolvedor**, clicar em
**Carregar sem compactação** e escolher a pasta que ele indica. ID fixo da extensão:
`lmehlmnhdknmhjohmaifbcfgofpkmdno`.

## Organização do código

```
app/                interface (React + TypeScript) e o programa Windows (Tauri 2, em app/src-tauri)
  src/styles/destino.css        sistema de design Destino Dark (cores, fontes, vidro, componentes)
  src/views/DestinoChrome.tsx    barra de título, menu, faixa temática e barra de ferramentas
  src/components/GlossIcons.tsx  ícones coloridos com relevo
  src/components/LogoMark.tsx    emblema oficial
crates/prism-engine motor de download (conexões, segmentos, retomada)
crates/prism-core   núcleo (filas, agendador, categorias, pastas, vídeos, torrents)
extension/          extensão do navegador (só PT-BR)
assets/destino/     ícone oficial em PNG (16 a 1024), ICO e versões da bandeja
```

Os nomes internos `prism-*` das bibliotecas foram mantidos de propósito: trocar tudo não muda
nada para quem usa e só dificultaria trazer correções do Prism no futuro.

## Limitações conhecidas (próximas etapas)

- **Torrent:** baixar em ordem, limite de envio e proporção de compartilhamento ainda não têm
  opção própria na janela (o motor de torrent do Prism não expõe esses ajustes). Entram na etapa
  de *Torrent completo*.
- **Desligar ao terminar:** existe por fila (*Agendador › Ao terminar a fila*), com contagem
  regressiva de 60 s que dá para cancelar; ainda não há a opção por download individual.
- **Descompactar automaticamente e senhas salvas**, **assistir enquanto baixa** e o capturador
  com pacotes no estilo JDownloader continuam no plano (etapas 3, 4 e 6).
- **Atualização automática** está desligada (as versões do Prism não servem para ele); uma
  versão nova é instalada por cima com o instalador novo.

## Licença

MIT. O Destino Downloader é baseado no Prism — © 2026 Jan Sechovec e colaboradores do Prism —
e mantém o aviso de licença original em [LICENSE](LICENSE). yt-dlp, FFmpeg e librqbit são
projetos à parte, com licenças próprias (ver [THIRD_PARTY.md](THIRD_PARTY.md)).
