# EXB2 machine-code evidence

## HAL strcmp Firmware ELFs

The [run records](timing.json) link each boot to the Firmware ELF SHA-256.
The source for the original firmware matches PR48 merge `8496634aaf3f48b0683b590f02ced013f25aa087`.
The [PR48 Full manifest](../../medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/campaign-manifest.json) records the measured HAL Firmware ELF for each workload.

| HAL workload | Measured Firmware ELF SHA-256 | Rebuilt Firmware ELF SHA-256 |
| --- | --- | --- |
| strcmp | `d4f25486dd998cbda97074fc44139fa022861b0d0b97ed60170f6ba0287916df` | `48ac5a0883904aacb2195750b8b8e173fb4731359bc51bc4ee7b5910887b2f44` |
| matmul | `9fdc311b7548740aa4967239bde0c79e2dc2ea2b073eb5fe74dd77136ca24e7b` | `c4228bf9ffda1274a5eed1c8b1af4068ca4b9666f20357422f6587e69d232932` |

The original Flash condition in the run records uses the rebuilt `strcmp` Firmware ELF.
Its behavior reproduces the archived startup and parity effects.
The digest differences limit claims about exact historical addresses.
The final RAM firmware matches commit `3d3d17e7221fe46ca5922237c5dd69798a2fd21b`.
The rebuilt final pilot used the exact same RAM Firmware ELF digest.

Use LLVM objdump to inspect each carrier:

```sh
llvm-objdump --demangle --disassemble --line-numbers <Firmware-ELF>
```

| HAL strcmp condition | Assembly evidence |
| --- | --- |
| Original flash | The serial task calls `Strcmp::validate` at `0x42013110` and `Strcmp::round` at `0x42013510`. Both targets are in flash. |
| Masked flash | The workload still calls `validate` at `0x42013142` and `round` at `0x42013540`. The callback clears MIE and restores its saved state around the clock and execution path. |
| Inlined flash | The `run_exb2` symbol begins at `0x4201038a` in `.text`. The two `esp_rtos::now` calls are at `0x420103dc` and `0x42010532`. |
| Inlined RAM | The symbol begins at `0x40380664` in `.rwtext`. The same clock calls are at `0x403806b6` and `0x4038080c`. |

For the masked control, wrap the two clock reads and `execute` in `critical_section::with`.
Use the original flash firmware source for this control.
The critical section saves the maskable-interrupt bit (MIE) in the RISC-V machine status register.
Its restore path re-enables interrupts only if the caller entered with MIE set.
The compiler also emits short interrupt masks for atomic counters outside the measurement.
The SystemTimer reads use peripheral registers and do not depend on an ISR increment.
The measured timer ticks advance on the board inside the mask.

For the inlined flash control, replace `esp_hal::ram` with `inline(never)` on `run_exb2`.
Keep the two `#[inline(always)]` annotations in the Rust workload.
The two inlined builds have 359 instructions over 996 bytes in the measured callback symbol.
All instruction offsets agree.
Sixteen instruction encodings differ in address operands for data or external call destinations.
Validation and the six-byte comparison loop run inside that symbol.
The normal valid path has no separate calls to `validate` or `round`.
The clock helper, `esp_rtos::now`, still runs from flash.
The elapsed interval includes parts of its execution after the first latch and before the second.
The flash-to-RAM comparison also changes link addresses and boot ID.

## AOT and HAL matmul

Both AOT native images came from the pinned v0.1.3 archives.
The [asset digest list](../../../xpost-agent/src/libbpf-mcu-v0.1.3.sha256) identifies those archives.
The v3 indexes give zero fixup sites for these native images.
The exact payload SHAs below match the PR48 Full and scale deployment records.

| Workload | Measured AOT payload SHA-256 |
| --- | --- |
| strcmp | `260030ce1ed2428b10c263aac92b53ca3a8073a56843098d432836f1e87aebf0` |
| matmul | `e13ff56dcc297ae6f4f134080faf9b1f53b810d09ee08754879f72882a391098` |

Extract `index.toml` and `images/llvm-aot.bin` from each archive.
Check each binary digest against its index and the measured release digest.
Create an ELF wrapper for disassembly:

```sh
llvm-objcopy --input-target binary --output-target elf32-littleriscv \
  --rename-section .data=.text,alloc,load,readonly,code,contents image.bin image.o
llvm-objdump --disassemble --mattr=+m,+c image.o
```

The published `strcmp` image loads the two terminators at offsets `0x3e0` and `0x3e8`.
Its inner loop loads a pair of bytes and tests bounds before each access.
The published `matmul` image scans the input words before its products.
Its inner multiply at `0x4a2` follows bytewise loads and reconstruction of both u32 operands.
The next loop stores the result bytes in scratch before it advances the output position.
The image reads back the first and last output for the summary fields.
Both AOT images write the header response between entry and return.

The AOT carrier source matches the runtime source at PR48 merge.
A locked offline build from `examples/exec_bench` used `cargo build --release --locked`.
Its Firmware ELF SHA-256 is `62b3ee68688c98824d7a84ed1d560e2db1ea706997c70ad3649706e61a79523f`.
PR48 records `5153a36af1299cabcb6ff89bdc7b14e0dfd1d256b11216ff2bf1f6ac4218a2ad` for the measured AOT carrier.
The rebuild verifies the call order at `0x420118c2`, `0x420118d2`, and `0x420118dc`.
The call order matches the source-level boundary. The measured AOT workload instructions come from the exact release images.

Rebuild the HAL matmul Firmware ELF with the same Rust nightly and locks:

```sh
cd examples/exec_bench_hal
cargo build-hal --locked --features matmul --bin exec_bench_hal_matmul --target-dir target
```

The workload source matches `8496634aaf3f48b0683b590f02ced013f25aa087`.
The strcmp-only attributes do not apply to this HAL matmul build.
The rebuild gives the `matmul` digest in the Firmware ELF table.
The tested source and build settings support inspection.
In the rebuild, `Matmul::round` begins at `0x42019b94`.
It calls `memset` at `0x42019bde` for the 26-word array and at `0x42019c2c` for its active prefix.
Its product loop uses byte loads and word accumulator loads and stores.
It copies the active result row to scratch before the next row.
The varying input sizes do not change the array's initial size.
