# PR48 的 HAL 与 AOT 基线

核对对象为 PR48 最终提交 `a6b2fac982d12a77daa43515ccc132663ab9e8df` 的正式 Full 和独立 scale 导出。以下值来自归档的入选 run。本次编写任务书未执行新的板测。

## 固定输入

每个单元格是五个 run 均值的平均 ± 样本标准差，单位 µs/轮。每个 run 有 100 批，每批三轮。

| Workload | HAL | AOT | HAL 五个 run 的均值 |
| --- | ---: | ---: | --- |
| strcmp | 4.243 ± 0.568 | 1.903 ± 0.009 | 4.170、3.843、5.210、3.810、4.180 |
| matmul | 7.210 ± 0.513 | 4.982 ± 0.007 | 6.293、7.427、7.430、7.457、7.443 |

`strcmp` 的 HAL 变异系数为 13.39%。前四次共用 boot 3173986554，第五次使用 3912713808；最高和最低均出现在前一 boot。`matmul` 的五次共用 boot 2580720864。历史 `strcmp` 的请求 SHA-256 是 `4165f0d96cb46f9a2309714298eb45c2f99069cfd7f18a8ba1aff938e27e23e0`，期望响应是 `efda8be4c67f195977a44fec55aadb9c78a26e70c52a12b66fc5846e2b80114a`。从入选表定位原始 run 和设备时钟。[固定输入表](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/exb2-bar-values.json) · [逐 run 的时序](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/exb2-timing-by-epoch.json) · [批次导出](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/full-exb2-batches.jsonl.gz)

按合格 run 的 sample_index 排序，取 end_tick 减 begin_tick。时钟为 1 MHz，每批三轮。40 个 HAL run 中有 36 个的首批为本 run 唯一最慢批。固定 matmul 的首个 run 去掉第 0 批后，奇、偶批中位数分别为 14、22 µs/批，随后四个 run 两组均为 22 µs/批。分别重算五个 run 的均值，去掉首批后，matmul 的 run 间样本标准差从 0.513 升至 0.579 µs/轮，strcmp 从 0.568 升至 0.595 µs/轮。单独剔除首批未解释 run 间波动。1 µs 的时间量化也不足以解释 8 µs/批的中位数差。以上复算使用前述批次导出，不需新板测。

## 规模数据

下表各行来自同一 scale 套件，每点三个 run、每 run 五批。使用该套件内部的相同输入比较模式；独立 Full 和 scale 的采样深度不同。

| Workload | n | HAL（µs/轮） | AOT（µs/轮） |
| --- | ---: | ---: | ---: |
| strcmp | 4 | 7.244 | 2.111 |
| strcmp | 32 | 8.222 | 5.267 |
| strcmp | 128 | 15.422 | 16.200 |
| matmul | 2 | 11.844 | 5.000 |
| matmul | 4 | 18.200 | 22.333 |
| matmul | 8 | 63.489 | 148.667 |

在已测的较大输入上，两个 workload 的均值排序都发生翻转。规模趋势提示应检查小输入固定开销，不能单凭趋势断定根因。[规模结果](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/scale/scale-values.json)

## 可定位的源码与重试

- HAL 同步调用 `execute`，包含输入校验、三轮计算、摘要与响应字段发布。AOT 固件用时钟包围 `invoke` 路径。逐批导出缺少 ISR 计数。[HAL 计时](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/examples/exec_bench_hal/src/firmware.rs) · [HAL 公共执行体](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/examples/exec_bench_hal/src/lib.rs) · [AOT 载体](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/examples/exec_bench/src/bin/main.rs) · [生产端契约](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/docs/benchmarks.md)
- 原生 `strcmp` 会先校验两个终止符。`matmul` 校验输入 u32 的高三字节，用行累加数组计算结果。审查实际生成的 RV32 指令，再估计这些操作的成本。[strcmp](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/examples/exec_bench_hal/src/workloads/strcmp.rs) · [matmul](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/examples/exec_bench_hal/src/workloads/matmul.rs)
- Full 645/645、Medium 152/152，七套合计 1,333 个合格 run。正式 HAL `strcmp` 第五次与独立 XPOST Full 的 JIT `matmul` 第三次各有一次零批中断及后续合格重试。另一次 HAL/AOT 阶段终端回执丢失时，322 项均已落库，恢复只需对账。[正式 Full](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/full-settlement.json) · [独立 XPOST Full](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/standalone/xpost-full/settlement.json) · [操作记录](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/campaign-operation-evidence.json)
