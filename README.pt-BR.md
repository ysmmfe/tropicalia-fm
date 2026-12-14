<p align="center">
  <img src="assets/icon.png" alt="Ícone da Tropicália FM: um pôr do sol listrado sobre o mar" width="128">
</p>

<h1 align="center">Tropicália FM</h1>

<p align="center"><b>O seu Spotify como uma estação de verdade na roda de rádio do GTA VI, tocando pelo áudio do próprio jogo.</b></p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="#instalação">Instalação</a> ·
  <a href="#configuração">Configuração</a> ·
  <a href="#solução-de-problemas">Solução de problemas</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="PROJECT_STATUS.md">Status do projeto</a>
</p>

> **Status: em desenvolvimento, sem release ainda.** O núcleo (configuração, máquina de estados da reprodução
> exclusiva, processamento de loudness) está pronto e testado; o plugin do jogo está sendo escrito por fases (veja o
> [ROADMAP.md](ROADMAP.md)). Este README descreve a 0.1.0 como projetada; o [PROJECT_STATUS.md](PROJECT_STATUS.md) diz o
> que funciona hoje.
>
> A Tropicália FM é um projeto independente de fã. Não tem afiliação, endosso nem patrocínio da Rockstar Games, da
> Take-Two Interactive ou do Spotify.

## Por quê

Ouvir o Spotify em outra janela enquanto joga não é o mesmo que ouvir a *sua* música no rádio do carro que você está
dirigindo. A Tropicália FM coloca uma estação na roda de rádio do jogo e a alimenta com o que o Spotify Desktop toca,
pelo motor de áudio do próprio jogo: alto-falantes do carro, distância, interiores e o volume de rádio do jogo
funcionam como nas estações nativas.

## Funcionalidades (0.1.0, como projetada)

- **Uma estação na roda de rádio**, com ícone próprio, ao lado das estações do jogo. As estações nativas não são
  alteradas.
- **Pelo motor de áudio do jogo**: veículos, o rádio da casa, academia, lojas e outros rádios do mundo
  (`world_radios = true`), com os efeitos espaciais do jogo.
- **Música, artistas e capa do álbum** na roda, atualizados ao trocar de faixa. O texto da música só substitui o da
  nossa estação; as outras sempre mantêm o delas.
- **Reprodução exclusiva pelo jogo** (experimental): com o jogo aberto, o Spotify só é ouvido pelo jogo. Selecione a
  estação e ela toca; troque de estação, pause ou feche o jogo e o Spotify pausa; o volume do Spotify só volta depois
  de ele ser *visto* pausado. Controlado por uma máquina de estados explícita e testada.
- **Mesmo volume das rádios do jogo**: o nível do Spotify é medido (ITU-R BS.1770) e ajustado ao loudness do jogo,
  com ganho limitado, rampas lentas e limitador de pico. Arquivos locais também são medidos e normalizados.
- **Atalhos no controle**: segure o direcional para a esquerda (roda de rádio) e aperte B / X para próxima / anterior,
  Y para pausar ou retomar. As teclas de mídia do teclado também funcionam.
- **Seguro por design**: sem acesso à rede, sem telemetria, sem contas, sem credenciais do Spotify, sem permissão de
  administrador.

## Demonstrações

Ainda não há capturas de tela nem vídeos publicados: só capturas reais do jogo serão publicadas. A lista do que falta
está em [docs/media-checklist.md](docs/media-checklist.md).

## Requisitos

- **Windows 11** (capturar o áudio de um único app exige um Windows recente; Windows 10 não foi testado).
- **GTA VI, build 1.0.2.1**, rodando em um runtime de PC que carregue plugins `.asi` (VODKA; larp; ou um loader `.asi`
  como o VISE). Em qualquer outra build o plugin detecta e não altera nada.
- O **Spotify Desktop** baixado do site oficial (Free ou Premium). O player web não serve.
- Controle é opcional.

### Compatibilidade

| Runtime / loader | Situação |
| --- | --- |
| VODKA | Ambiente de referência; validação pendente |
| larp | Não testado por este projeto |
| Loaders VISE / ViceASI | Não testados por este projeto |

## Instalação

1. Baixe `tropicalia-fm-<versão>-windows-x64.zip` em [Releases](../../releases) e confira com o `SHA256SUMS.txt`
   (PowerShell: `Get-FileHash .\tropicalia-fm-*.zip`).
2. Extraia o arquivo.
3. Feche o jogo. Copie **`tropicalia-fm.asi`** e **`tropicalia-fm.toml`** para a pasta de onde o seu runtime carrega
   arquivos `.asi` (por exemplo a pasta `mods`).
   - Se você usa outro plugin que adiciona uma estação do Spotify, **remova-o** antes: os dois disputariam o mesmo
     espaço na roda.
4. Abra o Spotify, escolha uma playlist e pause (com a reprodução exclusiva ele é pausado automaticamente).
5. Abra o jogo e escolha a estação na roda de rádio.

Você não precisa de Rust, Visual Studio nem de ferramentas de compilação.

**Desinstalar:** apague `tropicalia-fm.asi`, `tropicalia-fm.toml` e os arquivos `tropicalia-fm*` / `tropicalia_fm_*`
que o plugin criou ao lado deles.

## Configuração

Tudo fica em `tropicalia-fm.toml`, ao lado do `.asi`. O [arquivo distribuído](examples/tropicalia-fm.toml) explica cada
opção (em inglês). Arquivo ausente, erro de digitação ou valor fora da faixa nunca impedem o jogo de abrir: aquele
valor usa o padrão e o motivo vai para o `tropicalia-fm.log`.

| Seção | Opção | Padrão | O que faz |
| --- | --- | --- | --- |
| `[station]` | `world_radios` | `false` (`true` no arquivo distribuído) | Rádios do mundo (casa, academia, lojas) também tocam a sua música |
| `[playback]` | `exclusive` | `false` (`true` no arquivo distribuído) | Reprodução exclusiva pelo jogo (experimental) |
| | `pause_on_start` | `true` | Pausa o Spotify que estiver tocando quando o mundo carrega |
| | `manual_play` | `"pause"` | Modo exclusivo: Spotify iniciado à mão com a estação desligada é pausado de novo, ou devolvido ao desktop com `"release"` |
| | `leave_grace_ms` | `2000` | Quanto tempo a estação pode ficar em silêncio (girando a roda) antes de pausar |
| | `command_timeout_ms` | `2500` | Quando reenviar um play/pause que não apareceu no Spotify |
| `[audio]` | `normalize` | `true` | Normalização de loudness medida até `target_lufs` |
| | `target_lufs` | `-14.0` | As músicas do próprio jogo tocam em torno de -14 LUFS |
| | `max_boost_db` / `max_cut_db` | `12` / `6` | Limites do normalizador |
| | `gain_db` | `0.0` | Ganho fixo extra (-12 a +12 dB) |
| | `prevent_clipping` | `true` | Limitador de pico em -1 dBFS |
| | `normalize_local_files`, `local_files_lufs` | `true`, `-14.0` | Arquivos locais medidos e abaixados |
| `[interface]` | `album_art` | `false` (`true` no arquivo distribuído) | Capa do álbum como ícone da estação |
| `[controls]` | `controller` | `true` | Atalhos do controle |


### Reprodução exclusiva pelo jogo

Com `exclusive = true`:

1. Abra o Spotify, escolha uma playlist e a primeira faixa, pause e minimize o Spotify.
2. Abra o jogo e selecione a estação: a música começa, só pelo jogo.
3. Trocou de estação: pausa (depois de `leave_grace_ms`, para não pausar só por passar pela estação na roda). Pausou o
   jogo: pausa. Voltou: toca.
4. Apertou play no Spotify com a estação desligada: é pausado de novo (`manual_play = "pause"`) ou devolvido ao
   desktop com o volume normal (`"release"`).
5. Fechou o jogo: o Spotify é pausado e o volume só volta depois de ele ser visto pausado. Se o jogo travar, um pequeno
   processo auxiliar deixado pelo plugin faz o mesmo assim que o jogo fecha.

O menu de pausa do jogo ainda não é detectado diretamente; o plugin conta com o jogo parar os streams da estação no
menu de pausa, o que ainda precisa ser confirmado no jogo. Detalhes em
[docs/architecture.md](docs/architecture.md).

## Controles

| Ação | Controle | Teclado |
| --- | --- | --- |
| Próxima faixa | Segure direcional esquerdo + **B** (Círculo) | Tecla de mídia *Próxima* |
| Faixa anterior | Segure direcional esquerdo + **X** (Quadrado) | Tecla de mídia *Anterior* |
| Pausar / retomar | Segure direcional esquerdo + **Y** (Triângulo), *novo, ainda não validado* | Tecla de mídia *Play/Pause* |

Os atalhos só agem enquanto o jogo toca a estação e a janela do jogo está em primeiro plano. Atalhos de teclado
configuráveis estão no [roadmap](ROADMAP.md).

## Solução de problemas

- **A estação não aparece na roda**: veja o `tropicalia-fm.log` ao lado do `.asi`. Ele informa a build encontrada; em
  qualquer build diferente da 1.0.2.1 o plugin não altera nada.
- **Estação em silêncio**: o Spotify é o app desktop e está aberto? Senão o log mostra `spotify=not running`.
- **Baixo demais / alto demais**: deixe o volume do Spotify em 100 % e o *Normalizar volume* ligado (nível *Normal*).
  O normalizador corrige até `max_boost_db`; a linha `inject:` do log mostra o nível medido e o ganho.
- **O Spotify toca no desktop depois de fechar o jogo**: com `exclusive = true` isso não deveria acontecer; abra uma
  issue com o log. Sem ele, esse é o comportamento clássico.
- **Antivírus ou aviso de microfone**: capturar o áudio do Spotify usa o loopback por aplicativo do Windows, que alguns
  antivírus mostram como acesso ao microfone. Nenhum áudio sai do seu PC.
- **Outra coisa**: [abra um bug report](../../issues/new?template=bug_report.yml) com o `tropicalia-fm.log` (ele tem
  nomes de músicas; apague o que não quiser compartilhar).

## Perguntas frequentes

**Precisa fazer login no Spotify ou de chave de API?** Não. O plugin lê o que o app desktop compartilha com os
controles de mídia do Windows e captura o áudio localmente.

**Funciona com Spotify Free?** Sim, o app toca normalmente, com anúncios.

**É seguro usar online?** O plugin é para ambientes locais de jogo compatíveis com modding. Ele não mexe em
anti-cheat, DRM nem autenticação, e você não deve usar mods onde os termos do jogo proíbem.

**Envia dados para algum lugar?** Não. O plugin não faz nenhuma conexão de rede. Versões novas são publicadas na
página de Releases deste repositório, com checksums SHA-256.

## Como compilar

Requisitos: Rust (a versão exata está fixada em `rust-toolchain.toml`) com o target MSVC, no Windows.

```powershell
cargo test -p tropicalia-fm-core          # lógica independente de plataforma (roda também em Linux/macOS)
cargo test -p tropicalia-fm --lib         # testes do plugin (Windows)
cargo build --release -p tropicalia-fm    # target\release\tropicalia_fm.dll -> renomeie para tropicalia-fm.asi
```

O CI faz o mesmo a cada push (fmt, clippy, testes, build de release, SHA-256, relatório); veja
[.github/workflows/ci.yml](.github/workflows/ci.yml) e o [CONTRIBUTING.md](CONTRIBUTING.md).

## Limitações conhecidas

- Só a build 1.0.2.1 do GTA VI é suportada; todos os endereços são específicos dela.
- O nome da estação na roda é fixo na 0.1.0; um nome configurável está no roadmap.
- O menu de pausa é inferido pelo jogo parar os streams da estação, não detectado diretamente.
- Atalhos de teclado configuráveis ainda não existem; as teclas de mídia funcionam.
- Nada foi validado no jogo ainda: veja o [PROJECT_STATUS.md](PROJECT_STATUS.md).

## Licença e créditos

MIT, veja [LICENSE](LICENSE). Dependências e suas licenças: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Spotify é
marca do Spotify AB. Grand Theft Auto é marca da Take-Two Interactive. Nenhum arquivo do jogo, música ou arte de
terceiros é distribuído.
