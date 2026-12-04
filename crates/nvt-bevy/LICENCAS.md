# Licenças das dependências do `nvt-bevy`

Gerado da auditoria do PRD §2.6 (passo obrigatório a cada mudança do `crates/nvt-bevy/Cargo.lock`),
sem nada a instalar:

```powershell
$m = cargo metadata --manifest-path crates/nvt-bevy/Cargo.toml --locked --format-version 1 | ConvertFrom-Json
$m.packages | Sort-Object name, version | ForEach-Object { "| $($_.name) | $($_.version) | $($_.license) |" }
$m.packages | Group-Object license | Sort-Object Count -Descending | Format-Table Count, Name
```

## Resultado

- **395 pacotes** no lock (todas as plataformas, inclusive o próprio `nvt-bevy` e o `nvt-cena`), **24 expressões** de licença, **nenhuma vazia**.
- Aceitas: expressões satisfeitas por MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0,
  Unicode-DFS-2016, CC0-1.0, MIT-0, 0BSD ou BSL-1.0 (`OR` passa com uma aceita; `AND` exige todas; `/` antigo
  = `OR`; `WITH` conta como não aceita). **Todas as expressões passam**; nada a consultar.
- Licenças fora da lista que só aparecem como alternativa num `OR` (escolhida a aceita):
  - `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`: linux-raw-sys 0.12.1, linux-raw-sys 0.4.15, rustix 0.38.44, rustix 1.1.6.
  - `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception`: blake3 1.8.9.
  - `MIT OR Apache-2.0 OR LGPL-2.1-or-later`: r-efi 6.0.0.
  - `Unlicense OR MIT`: aho-corasick 1.1.5, byteorder 1.5.1, byteorder-lite 0.1.0, memchr 2.8.3, winapi-util 0.1.11.
  - `Unlicense/MIT`: same-file 1.0.6, walkdir 2.5.1.

## Assets embutidos e features

- Features do Bevy (`=0.20.1`, `default-features = false`): `std`, `multi_threaded`, `async_executor`,
  `bevy_asset`, `bevy_log`, `bevy_winit`, `bevy_window`, `bevy_render`, `bevy_core_pipeline`, `bevy_pbr`,
  `bevy_mesh`, `bevy_image`, `bevy_camera`, `bevy_light`, `bevy_material`, `bevy_shader`, `bevy_color`.
  Ficaram de fora as tabelas do tonemapper e os dois formatos que só serviam a elas (PRD §2.1.1, I7); o build
  não precisou delas por outro motivo. A câmera usa `Tonemapping::SomewhatBoringDisplayTransform`, sem LUT.
- Busca de `include_bytes!` de arquivos que não são código em todos os pacotes do lock (fora `tests/`,
  `benches/` e `examples/`):
  - `bevy_core_pipeline` (LUTs `.ktx2` do tonemapper) e `bevy_pbr` (`bluenoise/stbn.ktx2`, `ltc/ltc.ktx2`,
    `environment_map/dfg.ktx2`): atrás das features `tonemapping_luts`, `bluenoise_texture`,
    `area_light_luts` e `dfg_lut`, **desligadas** (features resolvidas de `bevy_core_pipeline` e `bevy_pbr`: nenhuma);
  - `orbclient` (fonte unifont): só no Redox e só com a feature `unifont`, desligada;
  - `image`, `utf8parse`, `regex-automata`, `annotate-snippets`: só em testes ou na documentação;
  - `cc`: fontes C/C++ de detecção do compilador (código, usado no build).
  - **Resultado: nenhum asset de terceiros entra no executável.** A cena é procedural (0 bytes de asset) e o
    os únicos arquivos embutidos são os shaders próprios `src/carga.wesl` e `src/variante.wesl` (MIT, deste repositório).

## Pacotes por expressão de licença

### `MIT OR Apache-2.0` (235)

| Pacote | Versão |
|---|---|
| accesskit | 0.24.1 |
| accesskit_consumer | 0.38.0 |
| accesskit_ios | 0.1.2 |
| accesskit_macos | 0.26.3 |
| accesskit_windows | 0.34.0 |
| allocator-api2 | 0.2.22 |
| android-activity | 0.6.1 |
| android_log-sys | 0.3.2 |
| android_system_properties | 0.1.7 |
| annotate-snippets | 0.12.18 |
| anstream | 1.0.1 |
| anstyle | 1.0.15 |
| anstyle-parse | 1.0.1 |
| anstyle-query | 1.1.6 |
| anstyle-wincon | 3.0.12 |
| arrayvec | 0.7.9 |
| ash | 0.38.0+1.3.281 |
| assert_type_match | 0.1.1 |
| async-broadcast | 0.7.2 |
| atomicow | 1.2.0 |
| bevy | 0.20.1 |
| bevy_a11y | 0.20.1 |
| bevy_android | 0.20.1 |
| bevy_app | 0.20.1 |
| bevy_asset | 0.20.1 |
| bevy_asset_macros | 0.20.1 |
| bevy_camera | 0.20.1 |
| bevy_color | 0.20.1 |
| bevy_core_pipeline | 0.20.1 |
| bevy_curve | 0.20.1 |
| bevy_derive | 0.20.1 |
| bevy_diagnostic | 0.20.1 |
| bevy_ecs | 0.20.1 |
| bevy_ecs_macro_logic | 0.20.1 |
| bevy_ecs_macros | 0.20.1 |
| bevy_encase_derive | 0.20.1 |
| bevy_extract | 0.20.1 |
| bevy_extract_macros | 0.20.1 |
| bevy_gizmos | 0.20.1 |
| bevy_gizmos_macros | 0.20.1 |
| bevy_gizmos_render | 0.20.1 |
| bevy_image | 0.20.1 |
| bevy_input | 0.20.1 |
| bevy_input_focus | 0.20.1 |
| bevy_internal | 0.20.1 |
| bevy_light | 0.20.1 |
| bevy_log | 0.20.1 |
| bevy_macro_utils | 0.20.1 |
| bevy_material | 0.20.1 |
| bevy_material_macros | 0.20.1 |
| bevy_math | 0.20.1 |
| bevy_mesh | 0.20.1 |
| bevy_pbr | 0.20.1 |
| bevy_platform | 0.20.1 |
| bevy_ptr | 0.20.1 |
| bevy_reflect | 0.20.1 |
| bevy_reflect_derive | 0.20.1 |
| bevy_render | 0.20.1 |
| bevy_render_macros | 0.20.1 |
| bevy_shader | 0.20.1 |
| bevy_shape | 0.20.1 |
| bevy_state | 0.20.1 |
| bevy_state_macros | 0.20.1 |
| bevy_tasks | 0.20.1 |
| bevy_time | 0.20.1 |
| bevy_transform | 0.20.1 |
| bevy_utils | 0.20.1 |
| bevy_window | 0.20.1 |
| bevy_winit | 0.20.1 |
| bitflags | 2.13.2 |
| bumpalo | 3.20.4 |
| cc | 1.12.0 |
| cfg-if | 1.0.5 |
| colorchoice | 1.0.6 |
| const_soft_float | 0.1.4 |
| constgebra | 0.1.4 |
| core-foundation | 0.9.4 |
| core-foundation-sys | 0.8.7 |
| core-graphics | 0.23.2 |
| core-graphics-types | 0.1.3 |
| cpufeatures | 0.3.1 |
| critical-section | 1.2.0 |
| crossbeam-channel | 0.5.17 |
| crossbeam-queue | 0.3.14 |
| crossbeam-utils | 0.8.23 |
| disqualified | 1.1.0 |
| document-features | 0.2.12 |
| downcast-rs | 2.0.2 |
| either | 1.19.0 |
| erased-serde | 0.4.11 |
| errno | 0.3.15 |
| euclid | 0.22.14 |
| find-msvc-tools | 0.1.16 |
| fixedbitset | 0.5.9 |
| futures-channel | 0.3.34 |
| futures-core | 0.3.34 |
| futures-io | 0.3.34 |
| futures-macro | 0.3.34 |
| futures-task | 0.3.34 |
| futures-util | 0.3.34 |
| getrandom | 0.4.3 |
| glam | 0.33.12 |
| glob | 0.3.4 |
| gpu-allocator | 0.28.0 |
| half | 2.7.1 |
| hash32 | 0.3.1 |
| hashbrown | 0.16.1 |
| hashbrown | 0.17.2 |
| heapless | 0.9.4 |
| hermit-abi | 0.5.3 |
| hexasphere | 19.0.0 |
| image | 0.25.10 |
| inventory | 0.3.25 |
| is_terminal_polyfill | 1.70.2 |
| itertools | 0.14.0 |
| itertools | 0.15.0 |
| jni | 0.22.4 |
| jni-macros | 0.22.4 |
| jni-sys | 0.3.1 |
| jni-sys | 0.4.1 |
| jni-sys-macros | 0.4.1 |
| jobserver | 0.1.35 |
| js-sys | 0.3.107 |
| lazy_static | 1.5.1 |
| libc | 0.2.191 |
| litrs | 1.1.0 |
| lock_api | 0.4.14 |
| log | 0.4.35 |
| logos | 0.16.1 |
| logos-codegen | 0.16.1 |
| logos-derive | 0.16.1 |
| naga | 30.0.2 |
| naga-types | 30.0.2 |
| ndk | 0.9.0 |
| ndk-context | 0.1.1 |
| ndk-sys | 0.6.0+11769913 |
| nonmax | 0.5.5 |
| num-traits | 0.2.19 |
| once_cell | 1.21.4 |
| once_cell_polyfill | 1.70.2 |
| parking_lot | 0.12.5 |
| parking_lot_core | 0.9.12 |
| piper | 0.2.5 |
| presser | 0.3.1 |
| proc-macro-crate | 3.5.0 |
| proc-macro2 | 1.0.107 |
| profiling | 1.0.18 |
| quote | 1.0.47 |
| rand | 0.10.4 |
| rand_core | 0.10.1 |
| rand_distr | 0.6.0 |
| range-alloc | 0.1.5 |
| raw-window-metal | 1.1.0 |
| regex-automata | 0.4.19 |
| regex-syntax | 0.8.12 |
| renderdoc-sys | 1.1.0 |
| ron | 0.12.3 |
| rustc_version | 0.4.1 |
| rustversion | 1.0.23 |
| scopeguard | 1.2.0 |
| semver | 1.0.28 |
| serde | 1.0.229 |
| serde_core | 1.0.229 |
| serde_derive | 1.0.229 |
| serde_spanned | 1.1.3 |
| shlex | 2.0.1 |
| simdutf8 | 0.1.5 |
| smallvec | 1.16.6 |
| smol_str | 0.2.2 |
| stable_deref_trait | 1.2.1 |
| static_assertions | 1.1.0 |
| syn | 2.0.119 |
| syn | 3.0.10 |
| thiserror | 1.0.69 |
| thiserror | 2.0.21 |
| thiserror-impl | 1.0.69 |
| thiserror-impl | 2.0.21 |
| thread_local | 1.1.10 |
| toml | 1.2.3+spec-1.1.0 |
| toml_datetime | 1.1.3+spec-1.1.0 |
| toml_edit | 0.25.21+spec-1.1.0 |
| toml_parser | 1.1.7+spec-1.1.0 |
| toml_writer | 1.2.0+spec-1.1.0 |
| tracing-wasm | 0.2.1 |
| typeid | 1.0.3 |
| unicode-segmentation | 1.13.3 |
| unicode-width | 0.2.3 |
| unicode-xid | 0.2.6 |
| unsynn | 0.3.0 |
| variadics_please | 2.0.0 |
| wasm-bindgen | 0.2.130 |
| wasm-bindgen-futures | 0.4.80 |
| wasm-bindgen-macro | 0.2.130 |
| wasm-bindgen-macro-support | 0.2.130 |
| wasm-bindgen-shared | 0.2.130 |
| web-sys | 0.3.107 |
| web-task | 1.1.3 |
| web-time | 1.1.0 |
| wesl | 0.6.0 |
| wesl-core | 0.1.0 |
| wesl-macros | 0.6.0 |
| wgpu | 30.0.2 |
| wgpu-core | 30.0.2 |
| wgpu-core-deps-apple | 30.0.2 |
| wgpu-core-deps-windows-linux-android | 30.0.2 |
| wgpu-hal | 30.0.2 |
| wgpu-naga-bridge | 30.0.2 |
| wgpu-types | 30.0.2 |
| wgsl-parse | 0.6.0 |
| wgsl-types | 0.6.0 |
| windows | 0.62.2 |
| windows-collections | 0.3.2 |
| windows-core | 0.62.2 |
| windows-future | 0.3.2 |
| windows-implement | 0.60.2 |
| windows-interface | 0.59.3 |
| windows-link | 0.101.0 |
| windows-link | 0.2.1 |
| windows-numerics | 0.3.1 |
| windows-result | 0.4.1 |
| windows-strings | 0.5.1 |
| windows-sys | 0.101.0 |
| windows-sys | 0.52.0 |
| windows-sys | 0.59.0 |
| windows-sys | 0.61.2 |
| windows-targets | 0.52.6 |
| windows-threading | 0.2.1 |
| windows_aarch64_gnullvm | 0.52.6 |
| windows_aarch64_msvc | 0.52.6 |
| windows_i686_gnu | 0.52.6 |
| windows_i686_gnullvm | 0.52.6 |
| windows_i686_msvc | 0.52.6 |
| windows_x86_64_gnu | 0.52.6 |
| windows_x86_64_gnullvm | 0.52.6 |
| windows_x86_64_msvc | 0.52.6 |

### `MIT` (61)

| Pacote | Versão |
|---|---|
| android-properties | 0.2.2 |
| block2 | 0.5.1 |
| block2 | 0.6.2 |
| bytes | 1.12.2 |
| calloop | 0.13.0 |
| cfg_aliases | 0.2.2 |
| combine | 4.6.9 |
| const-fnv1a-hash | 1.1.0 |
| convert_case | 0.10.0 |
| crunchy | 0.2.4 |
| derive_more | 2.1.1 |
| derive_more-impl | 2.1.1 |
| dispatch | 0.2.0 |
| dlib | 0.5.3 |
| libm | 0.2.16 |
| libredox | 0.1.25 |
| matchers | 0.2.0 |
| mutants | 0.0.3 |
| nix | 0.32.0 |
| nu-ansi-term | 0.50.3 |
| nvt-bevy | 0.12.0 |
| nvt-cena | 0.12.0 |
| objc-sys | 0.3.5 |
| objc2 | 0.5.3 |
| objc2 | 0.6.5 |
| objc2-app-kit | 0.2.2 |
| objc2-cloud-kit | 0.2.2 |
| objc2-contacts | 0.2.2 |
| objc2-core-data | 0.2.2 |
| objc2-core-image | 0.2.2 |
| objc2-core-location | 0.2.2 |
| objc2-encode | 4.1.0 |
| objc2-foundation | 0.2.2 |
| objc2-foundation | 0.3.2 |
| objc2-link-presentation | 0.2.2 |
| objc2-metal | 0.2.2 |
| objc2-quartz-core | 0.2.2 |
| objc2-symbols | 0.2.2 |
| objc2-ui-kit | 0.2.2 |
| objc2-uniform-type-identifiers | 0.2.2 |
| objc2-user-notifications | 0.2.2 |
| offset-allocator | 0.2.0 |
| orbclient | 0.3.55 |
| ordered-float | 5.5.1 |
| redox_syscall | 0.4.1 |
| redox_syscall | 0.5.18 |
| redox_syscall | 0.9.5 |
| sharded-slab | 0.1.7 |
| slab | 0.4.12 |
| spin | 0.12.3 |
| stackfuture | 0.3.1 |
| tokio | 1.54.1 |
| tracing | 0.1.44 |
| tracing-attributes | 0.1.31 |
| tracing-core | 0.1.36 |
| tracing-log | 0.2.0 |
| tracing-subscriber | 0.3.23 |
| valuable | 0.1.1 |
| weak-table | 0.4.0 |
| winnow | 1.0.5 |
| xkbcommon-dl | 0.4.2 |

### `Apache-2.0 OR MIT` (30)

| Pacote | Versão |
|---|---|
| async-channel | 2.5.0 |
| async-executor | 1.14.1 |
| async-fs | 2.2.0 |
| async-io | 2.6.0 |
| async-lock | 3.5.0 |
| async-task | 4.8.0 |
| atomic-waker | 1.1.2 |
| autocfg | 1.5.1 |
| bit-set | 0.10.0 |
| bit-vec | 0.9.1 |
| blocking | 1.7.0 |
| concurrent-queue | 2.5.0 |
| equivalent | 1.0.3 |
| event-listener | 5.4.2 |
| event-listener-strategy | 0.5.4 |
| fastrand | 2.5.0 |
| futures-lite | 2.7.0 |
| indexmap | 2.14.2 |
| lalrpop-util | 0.23.2 |
| parking | 2.2.1 |
| pin-project | 1.2.0 |
| pin-project-internal | 1.2.0 |
| pin-project-lite | 0.2.19 |
| polling | 3.12.0 |
| portable-atomic | 1.15.0 |
| portable-atomic-util | 0.2.8 |
| rustc-hash | 2.1.3 |
| simd_cesu8 | 1.2.0 |
| utf8parse | 0.2.2 |
| uuid | 1.29.3 |

### `MIT/Apache-2.0` (17)

| Pacote | Versão |
|---|---|
| bitflags | 1.3.2 |
| ctrlc | 3.5.3 |
| foreign-types | 0.5.0 |
| foreign-types-macros | 0.2.4 |
| foreign-types-shared | 0.3.1 |
| guillotiere | 0.7.0 |
| lexical | 7.0.5 |
| lexical-core | 1.0.6 |
| lexical-parse-float | 1.0.6 |
| lexical-parse-integer | 1.0.6 |
| lexical-util | 1.0.7 |
| lexical-write-float | 1.0.6 |
| lexical-write-integer | 1.0.6 |
| plain | 0.2.3 |
| rectangle-pack | 0.4.2 |
| send_wrapper | 0.6.0 |
| version_check | 0.9.5 |

### `Zlib OR Apache-2.0 OR MIT` (9)

| Pacote | Versão |
|---|---|
| bytemuck | 1.25.2 |
| bytemuck_derive | 1.12.1 |
| dispatch2 | 0.3.1 |
| objc2-core-foundation | 0.3.2 |
| objc2-core-graphics | 0.3.2 |
| objc2-io-surface | 0.3.2 |
| objc2-metal | 0.3.2 |
| objc2-quartz-core | 0.3.2 |
| tinyvec | 1.13.3 |

### `Apache-2.0` (5)

| Pacote | Versão |
|---|---|
| accesskit_winit | 0.33.2 |
| approx | 0.5.1 |
| codespan-reporting | 0.13.1 |
| spirv | 0.4.0+sdk-1.4.341.0 |
| winit | 0.30.13 |

### `Unlicense OR MIT` (5)

| Pacote | Versão |
|---|---|
| aho-corasick | 1.1.5 |
| byteorder | 1.5.1 |
| byteorder-lite | 0.1.0 |
| memchr | 2.8.3 |
| winapi-util | 0.1.11 |

### `Zlib` (5)

| Pacote | Versão |
|---|---|
| const_panic | 0.2.17 |
| foldhash | 0.2.0 |
| slotmap | 1.1.1 |
| tracing-oslog | 0.3.0 |
| typewit | 1.15.2 |

### `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` (4)

| Pacote | Versão |
|---|---|
| linux-raw-sys | 0.12.1 |
| linux-raw-sys | 0.4.15 |
| rustix | 0.38.44 |
| rustix | 1.1.6 |

### `MIT OR Apache-2.0 OR Zlib` (3)

| Pacote | Versão |
|---|---|
| cursor-icon | 1.2.0 |
| raw-window-handle | 0.6.2 |
| xkeysym | 0.2.1 |

### `MIT-0` (3)

| Pacote | Versão |
|---|---|
| encase | 0.12.1 |
| encase_derive | 0.12.1 |
| encase_derive_impl | 0.12.1 |

### `Apache-2.0/MIT` (2)

| Pacote | Versão |
|---|---|
| console_error_panic_hook | 0.1.7 |
| rustc-hash | 1.1.0 |

### `BSD-2-Clause OR Apache-2.0 OR MIT` (2)

| Pacote | Versão |
|---|---|
| zerocopy | 0.8.66 |
| zerocopy-derive | 0.8.66 |

### `BSD-3-Clause OR Apache-2.0` (2)

| Pacote | Versão |
|---|---|
| moxcms | 0.8.1 |
| pxfm | 0.1.30 |

### `BSD-3-Clause OR MIT OR Apache-2.0` (2)

| Pacote | Versão |
|---|---|
| num_enum | 0.7.6 |
| num_enum_derive | 0.7.6 |

### `Unlicense/MIT` (2)

| Pacote | Versão |
|---|---|
| same-file | 1.0.6 |
| walkdir | 2.5.1 |

### `(MIT OR Apache-2.0) AND Unicode-3.0` (1)

| Pacote | Versão |
|---|---|
| unicode-ident | 1.0.27 |

### `Apache-2.0 / MIT` (1)

| Pacote | Versão |
|---|---|
| fnv | 1.0.7 |

### `Apache-2.0 AND MIT` (1)

| Pacote | Versão |
|---|---|
| dpi | 0.1.2 |

### `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` (1)

| Pacote | Versão |
|---|---|
| blake3 | 1.8.9 |

### `CC0-1.0 OR MIT-0 OR Apache-2.0` (1)

| Pacote | Versão |
|---|---|
| constant_time_eq | 0.6.2 |

### `ISC` (1)

| Pacote | Versão |
|---|---|
| libloading | 0.8.9 |

### `MIT OR Apache-2.0 OR LGPL-2.1-or-later` (1)

| Pacote | Versão |
|---|---|
| r-efi | 6.0.0 |

### `Zlib AND (MIT OR Apache-2.0)` (1)

| Pacote | Versão |
|---|---|
| bevy_mikktspace | 1.0.0 |
