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

> **0.1.0, testada no jogo** com Windows 11, GTA VI 1.0.2.1, VODKA 0.7.5 e Spotify Desktop.
> Projeto independente de fã, sem afiliação com a Rockstar Games, a Take-Two Interactive ou o Spotify.

## No jogo

<p align="center">
  <img src="docs/media/wheel-12.jpg" alt="A roda de rádio com a Tropicalia FM selecionada: a capa do álbum como ícone, a música e o artista embaixo" width="420">
  <img src="docs/media/wheel-18.jpg" alt="A Tropicalia FM na roda depois de pular a música: a capa, a música e o artista seguintes" width="420">
</p>
<p align="center"><i>A Tropicália FM na roda de rádio: a capa do álbum como ícone, a música e o artista, atualizados a cada troca.</i></p>

<p align="center">
  <img src="docs/media/home-radio.jpg" alt="Um rádio num apartamento do jogo, pronto para sintonizar a estação" width="640">
</p>
<p align="center"><i>Os rádios do mundo (casa, academia, lojas) também tocam a estação.</i></p>

Capturas do jogo na configuração acima, tiradas de uma gravação da pessoa que testa o projeto.

## Instalação

1. **Baixe** o `tropicalia-fm-<versão>.zip` da [última release](../../releases/latest).
2. **Extraia** e copie a pasta **`mods`** dele para a pasta do seu carregador. No VODKA, cole
   `%LOCALAPPDATA%\VODKA` na barra de endereço do Explorador de Arquivos e solte a pasta `mods` ali (aceite mesclar).
3. **Jogue**: abra o Spotify, abra o jogo e escolha **Tropicalia FM** na roda de rádio.

Pronto. Se você usava outro plugin que adiciona uma estação do Spotify, apague-o antes, senão aparecem duas estações.

**Desinstalar**: com o jogo fechado, apague os arquivos `tropicalia-fm` da pasta `mods`. Se existir um
`tropicalia-fm-volume.txt`, abra e feche o jogo uma vez antes: ele guarda o volume do Spotify a ser devolvido.

<details>
<summary>Conferir se o download é autêntico (opcional)</summary>

Cada release traz um `SHA256SUMS.txt` ao lado do zip. No PowerShell, na pasta Downloads:

```powershell
Get-FileHash .\tropicalia-fm-0.1.0.zip -Algorithm SHA256
```

O código mostrado tem que ser igual ao da linha do zip no `SHA256SUMS.txt`. Se não for, apague o arquivo. O
`BUILD-REPORT.md` da release diz de qual commit ele saiu e quais testes passaram.
</details>

## O que faz

- **Uma estação própria na roda de rádio**, ao lado das estações do jogo (que não são alteradas), com ícone próprio
  ou com a **capa do álbum** da música que está tocando (`album_art`).
- **Pelo áudio do jogo**: alto-falantes do carro, rádio de casa, academia, lojas (`world_radios`), com distância e
  ambientes como qualquer estação.
- **Música e todos os artistas** na roda ("Ana, Bia & Carla").
- **Mesmo volume das rádios do jogo**: o loudness do Spotify é medido e igualado, com limitador, para músicas do
  streaming e arquivos locais.
- **O Spotify segue o rádio**: sintonizou, toca; trocou de estação, abriu o menu de pausa ou fechou o jogo, pausa.
  Com o jogo aberto ele só é ouvido pelo jogo, e o volume dele volta quando você sai, mesmo se o jogo travar.
- **O pessoal dança na batida** da música que está tocando.
- **Atalhos no controle**: segure o direcional para a esquerda e aperte B (próxima), X (anterior), Y (pausar /
  retomar), RB / LB (volume), L3 (aleatório) ou R3 (repetir).
- **Atalhos no teclado** (opcional): próxima, anterior, pausar / retomar, aleatório, repetir, avançar/voltar na música e
  o volume próprio da estação, nas teclas que você escolher (o teclado numérico por padrão).
- **Volume da estação**: aumente ou diminua só a estação, sem mexer no volume do Spotify nem do jogo.
- **Retrospectiva da sessão**: uma página com as músicas, os artistas mais ouvidos e a trilha do dia, gravada ao lado
  do plugin enquanto você joga. Nada é enviado.
- **Seguro por design**: sem internet, sem telemetria, sem login, sem credenciais do Spotify, sem administrador.

## Requisitos

- **Windows 11** (Windows 10 não foi testado).
- **GTA VI build 1.0.2.1** com um carregador de plugins `.asi`: VODKA (testado com a 0.7.5); larp e outros
  carregadores `.asi` não foram testados. Qualquer outra build do jogo é detectada e deixada como está.
- O **app desktop do Spotify** (Free ou Premium), não o player web.
- Controle é opcional (compatível com Xbox ou DualSense).

## Configuração

Tudo fica em `tropicalia-fm.toml`, ao lado do `.asi`; o arquivo distribuído já vem pronto para usar. O [arquivo distribuído](examples/tropicalia-fm.toml) explica cada
opção (em inglês). Arquivo ausente, erro de digitação ou valor fora da faixa nunca impedem o jogo de abrir: aquele
valor usa o padrão e o motivo vai para o `tropicalia-fm.log`.

| Seção | Opção | Padrão | O que faz |
| --- | --- | --- | --- |
| `[station]` | `world_radios` | `false` (`true` no arquivo distribuído) | Rádios do mundo (casa, academia, lojas) também tocam a sua música |
| | `label` | `"Tropicalia FM"` | Nome da estação na roda (letras acentuadas podem não aparecer na fonte do jogo) |
| `[playback]` | `exclusive` | `false` (`true` no arquivo distribuído) | O Spotify segue o rádio e só é ouvido pelo jogo |
| | `pause_on_start` | `true` | Sem a reprodução exclusiva: pausa o Spotify que estiver tocando quando o jogo abre |
| | `manual_play` | `"pause"` | Modo exclusivo: Spotify iniciado à mão com a estação desligada é pausado de novo, ou devolvido ao desktop com `"release"` |
| | `leave_grace_ms` | `2000` | Quanto tempo a estação pode ficar em silêncio (girando a roda) antes de pausar |
| | `command_timeout_ms` | `2500` | Quando reenviar um play/pause que não apareceu no Spotify |
| `[audio]` | `normalize` | `true` | Normalização de loudness medida até `target_lufs` |
| | `target_lufs` | `-14.0` | As músicas do próprio jogo tocam em torno de -14 LUFS |
| | `max_boost_db` / `max_cut_db` | `12` / `6` | Limites do normalizador |
| | `gain_db` | `0.0` | Ganho fixo extra (-12 a +12 dB) |
| | `prevent_clipping` | `true` | Limitador de pico em -1 dBFS |
| | `volume_step_db` | `2.0` | Quanto uma tecla de volume move o volume da estação (0,5 a 6 dB) |
| `[interface]` | `album_art` | `false` (`true` no arquivo distribuído) | A capa do álbum como ícone da estação na roda |
| `[controls]` | `controller` | `true` | Atalhos do controle |
| | `keyboard` | `false` | Atalhos de teclado (as teclas abaixo) |
| | `key_next`, `key_previous`, `key_play_pause`, `key_shuffle`, `key_repeat`, `key_seek_forward`, `key_seek_back`, `key_volume_up`, `key_volume_down` | teclado numérico (veja Controles) | Um nome de tecla como `"F8"`, `"Numpad4"`, `"M"`, ou `"none"` |
| | `seek_seconds` | `10` | Quanto as teclas de avançar/voltar pulam (1 a 120) |
| `[recap]` | `enabled` | `true` | Gravar a página da retrospectiva da sessão |


### Como o Spotify segue o rádio (`exclusive = true`)

1. Selecionou a estação: o Spotify toca, só pelo jogo.
2. Trocou de estação ou abriu o menu de pausa: pausa depois de `leave_grace_ms` (para não pausar só por passar pela
   estação na roda). Voltou: toca de novo.
3. Apertou play no Spotify com a estação desligada: é pausado de novo (`manual_play = "pause"`) ou devolvido ao
   desktop com o volume normal (`"release"`).
4. Fechou o jogo: o Spotify é pausado e o volume volta. Se o jogo travar, um pequeno processo auxiliar deixado pelo
   plugin faz o mesmo assim que o jogo fecha.

Com `exclusive = false` o Spotify continua um app do desktop sempre que a estação não o está tocando.

## Controles

| Ação | Controle | Teclado |
| --- | --- | --- |
| Próxima faixa | Segure direcional esquerdo + **B** (Círculo) | Tecla de mídia *Próxima* |
| Faixa anterior | Segure direcional esquerdo + **X** (Quadrado) | Tecla de mídia *Anterior* |
| Pausar / retomar | Segure direcional esquerdo + **Y** (Triângulo) | Tecla de mídia *Play/Pause* |
| Volume da estação + / − | Segure direcional esquerdo + **RB** / **LB** (R1 / L1) | |
| Aleatório | Segure direcional esquerdo + clique do analógico esquerdo (L3) | |
| Repetir | Segure direcional esquerdo + clique do analógico direito (R3) | |

Com `keyboard = true` as teclas abaixo também funcionam (mude com as configurações `key_*`):

| Ação | Tecla padrão |
| --- | --- |
| Anterior / pausar-retomar / próxima | Numpad 4 / 5 / 6 |
| Voltar / avançar na música (`seek_seconds`) | Numpad 7 / 9 |
| Volume da estação menos / mais (`volume_step_db`) | Numpad 1 / 3 |
| Aleatório liga-desliga / repetir (desligado, playlist, música) | Numpad 8 / 2 |

O volume da estação é só dela: fica depois do normalizador de loudness e antes do limitador, então nunca distorce, e
começa em 0 dB toda vez que o jogo abre.

## Retrospectiva da sessão

Enquanto você joga, o plugin mantém `recaps/recap-<data>-<hora>.html` ao lado do `.asi` atualizado: o tempo ouvido, os
artistas e músicas mais ouvidos e a trilha da sessão em ordem. Abra em qualquer navegador ou compartilhe o arquivo.
Uma música conta depois de 15 segundos ouvidos pelo jogo. Ela é feita só com o que o Spotify mostra na sessão de
mídia do Windows, fica no seu PC e pode ser desligada com `[recap] enabled = false`. Ela não sabe onde no jogo você
estava em cada música.

Os atalhos só agem enquanto o jogo toca a estação e a janela do jogo está em primeiro plano. Como o botão do próprio
Spotify, *anterior* primeiro volta ao começo da música quando ela já tocou por alguns segundos.

## Solução de problemas

- **A estação não aparece na roda**: veja o `tropicalia-fm.log` ao lado do `.asi`. Ele informa a build encontrada; em
  qualquer build diferente da 1.0.2.1 o plugin não altera nada.
- **Estação em silêncio**: o Spotify é o app desktop e está aberto? As linhas `playback:` do log mostram o que o
  plugin vê (`Spotify NotRunning` se não), e uma linha `capture:` diz se o áudio do Spotify pôde ser capturado.
- **Baixo demais / alto demais**: deixe o volume do próprio Spotify em 100 %. A linha `stats:` do log (uma por minuto)
  mostra o nível medido e o ganho; `gain_db` soma um valor fixo.
- **O Spotify toca no desktop depois de fechar o jogo**: com `exclusive = true` isso não deveria acontecer; abra uma
  issue com o log. Com `exclusive = false` é o esperado.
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
- Letras acentuadas no nome da estação podem não aparecer na fonte do jogo.
- Testada em uma única configuração (acima); o [PROJECT_STATUS.md](PROJECT_STATUS.md) lista o que foi e o que não foi
  testado.

## Licença e créditos

MIT, veja [LICENSE](LICENSE). Dependências e suas licenças: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Spotify é
marca do Spotify AB. Grand Theft Auto é marca da Take-Two Interactive. Nenhum arquivo do jogo, música ou arte de
terceiros é distribuído; as imagens são capturas do jogo e mostram capas de álbum como o Spotify as fornece.
