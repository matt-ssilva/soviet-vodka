# soviet-vodka

Fork do [VODKA](https://github.com/skuza-oss/vodka) v0.7.3 feito para rodar no **Intel Core i7-3770** (Ivy Bridge, 2012: 4 núcleos / 8 threads, 8 MB de L3, DDR3, PCIe 3.0). O VODKA oficial exige uma CPU x86-64-v3, com AVX2, FMA e BMI. O Ivy Bridge tem AVX e F16C, mas não tem essas extensões, e por isso o `vodka.exe` oficial nem abre nele.

## O que muda em relação ao VODKA

| Área | Mudança |
| --- | --- |
| Compilação | `vodka.exe` sai com `-C target-cpu=ivybridge` (`scripts/build-release.ps1`, `linux/build.sh`). O compilador usa AVX e SSE4.2 e agenda as instruções para o Ivy Bridge, sem emitir AVX2, FMA, BMI, LZCNT nem MOVBE. As bibliotecas que têm caminhos AVX2 (zlib-rs, blake3, memchr, opus, libdeflate) escolhem o caminho em tempo de execução e caem nos caminhos SSE. |
| Marcador de CPU | O executável leva `VODKA-CPU:ivybridge;` no lugar de `VODKA-CPU:x86-64-v3;`. Uma build feita para x86-64-v3 continua levando o marcador antigo. |
| Launcher | `launcher/src-tauri/src/cpu.rs` confere a CPU contra o marcador que o `vodka.exe` carrega: Ivy Bridge (AVX, F16C, SSE4.2, POPCNT, PCLMUL, XSAVE) ou x86-64-v3. A mensagem nova está traduzida nos 12 idiomas do launcher. |
| Texturas BCPack | `third-party/fast-bcpack-0.2.0` é o fast-bcpack 0.2.0 com um decodificador rANS em SSE4.1 (`src/rans/sse41.rs`). É o código AVX2 sem nenhuma mudança na lógica, compilado sobre um shim que faz cada vetor de 256 bits virar duas metades de 128 bits. Sem ele, CPUs sem AVX2 usam o decodificador escalar, 3 a 5 vezes mais lento. |
| Atualizações | O launcher procura versões em `matt-ssilva/soviet-vodka` e não consulta o espelho do VODKA, para nunca instalar por cima uma build x86-64-v3. Os links de releases e de relato de bug também apontam para este repositório. |
| Linux | `linux/common.sh` pede AVX e F16C em vez de AVX2. |

### Decodificação BCPack: AVX2, SSE4.1 e escalar

Medido com `examples/synth_bench.rs` (chunks sintéticos de 65.536 blocos, sem dados do jogo) num Xeon de 2,1 GHz. A coluna mostra o MB/s de saída do chunk inteiro:

| Formato | AVX2 | **SSE4.1 (novo)** | Escalar (o que o Ivy Bridge usaria) |
| --- | ---: | ---: | ---: |
| BC1 | 163 | **141** | 51 |
| BC3 | 161 | **137** | 41 |
| BC5 | 168 | **148** | 41 |
| BC6H | 99 | **89** | 27 |
| BC7 | 71 | **55** | 28 |

A saída é idêntica byte a byte nos três caminhos. `examples/simd_parity.rs` decodifica cerca de 150 MB em 7 formatos, 24 sementes e 27 tamanhos e compara os hashes. A suíte de testes do crate passa com `FAST_BCPACK_SIMD=sse41`, incluindo o teste que roda o passo vetorial em todos os 65.536 slots de cada modelo.

`FAST_BCPACK_SIMD=sse41` ou `FAST_BCPACK_SIMD=scalar` força um caminho mais lento, para comparar ou diagnosticar. Sem a variável, o melhor caminho que a CPU suporta é escolhido sozinho.

Para regenerar `sse41.rs` depois de mexer em `avx2.rs`, rode `python3 tools/make_sse41.py` dentro de `third-party/fast-bcpack-0.2.0`.

## O que já se ajusta sozinho a 4 núcleos / 8 threads

O VODKA já dimensiona as threads pela contagem de processadores lógicos. Revisei esses padrões para 8 threads e mantive todos, porque mudar sem medir no i7-3770 seria chute:

- tradutores de listas de comandos: metade das threads lógicas, ou seja **4** (`LARP_THIN_THREADS`);
- workers de pipeline durante o jogo: **1** (`LARP_IN_WORLD_PIPELINE_WORKERS`);
- streaming (DirectStorage emulado): **2** principais + até **2** de reserva em prioridade baixa (`LARP_DSTORAGE_WORKERS`);
- prioridade das threads do jogo limitada a ABOVE_NORMAL em CPUs de até 12 threads;
- sem núcleos P/E, a colocação de threads não amarra nada e o Windows distribui as threads.

Se a CPU ficar saturada, vale testar `LARP_THIN_THREADS=3` primeiro.

## O que continua valendo

- **Placa de vídeo:** os requisitos da GPU são os mesmos do VODKA: Direct3D 12 com Shader Model 6.6, enhanced barriers, Resource Binding Tier 3 e mesh shaders. Na prática, uma GeForce RTX 20 ou mais nova (ou Radeon RX 6000 ou mais nova, experimental). A HD Graphics 4000 integrada do i7-3770 não serve.
- **Resizable BAR:** as placas-mãe do Ivy Bridge (série 7) não têm. O VODKA detecta isso (`GPUUploadHeapSupported`) e usa o caminho sem GPU upload heaps.
- **RAM:** o PC Setup do launcher pede 16 GB ou mais, com o arquivo de paginação gerenciado pelo sistema.
- **Preparação de shaders:** com 4 núcleos, o modo Full leva bem mais tempo na primeira vez. O cache é reaproveitado nas execuções seguintes.

## Compilar no Linux

O `vodka.exe` e o `vodka-launcher.exe` são compilados por cross-compilação com o [cargo-xwin](https://github.com/rust-cross/cargo-xwin), o clang 18 e o [DXC para Linux](https://github.com/microsoft/DirectXShaderCompiler/releases) v1.8.2505.1:

```bash
export DXC=/caminho/para/dxc RUSTFLAGS='-C target-cpu=ivybridge' \
  CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  CXXFLAGS=-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH CFLAGS=-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH \
  VODKA_BUILD_ID=<commit12>-<aaaaMMddHHmmss>
cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p larp
(cd launcher && pnpm install --frozen-lockfile && pnpm run build)
(cd launcher/src-tauri && RUSTFLAGS= cargo xwin build --locked --release --target x86_64-pc-windows-msvc)
```

Depois, `scripts/package-soviet.sh VODKA_EXE LAUNCHER_EXE` monta `dist/vodka-win64.zip` no mesmo formato do release oficial. `scripts/ivy-audit.py vodka.exe` desmonta o executável e lista, por função, toda instrução que o Ivy Bridge não executa. Na build `eac1983b6bd9` elas aparecem só em 28 funções com checagem de CPU em tempo de execução (blake3, libdeflate, memchr, zlib-rs, opus e o caminho AVX2 do fast-bcpack), e não há nenhuma instrução BMI, LZCNT ou MOVBE.

O `-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH` é necessário porque a STL do MSVC que o cargo-xwin baixa pede clang 19. No Windows, `scripts/build-release.ps1` continua funcionando e já usa `target-cpu=ivybridge`.

## Créditos

- [VODKA](https://github.com/skuza-oss/vodka), de skuza e colaboradores (GPL-3.0-or-later), base deste fork.
- [fast-bcpack](https://github.com/SergeAx/fast-bcpack), de Sergey Aksenov (MIT OR Apache-2.0). O caminho SSE4.1 é uma tradução mecânica do decodificador AVX2 dele.
