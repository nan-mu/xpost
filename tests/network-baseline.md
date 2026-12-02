# PR48 网络实验的实际负载和设备观测边界

依据 PR48 提交 `a6b2fac982d12a77daa43515ccc132663ab9e8df` 的 Full 入选 run。每个目标负载、模式和实验有三个 30 秒负载 run。下表为目标 4,000 包/秒处，先按 run 的实际发送窗口计算，再对三个 run 等权平均所得。发送率单位为包/秒。

| 模式 | Firewall 实际提交 | 合法送达 | 目标键命中 / 已提交非法探针 | Just TX 实际提交 |
| --- | ---: | ---: | ---: | ---: |
| HAL | 3,971.64 | 48.97% | 50.29% | 3,957.57 |
| AOT | 3,999.87 | 97.52% | 100% | 3,953.56 |
| JIT | 3,996.41 | 96.90% | 100% | 3,956.92 |
| rBPF | 3,902.28 | 40.84% | 100% | 3,370.51 |

rBPF 的发送端在 Firewall 低于目标 2.44%，在 Just TX 低 15.74%。送达率以已提交的合法探针为分母，目标键命中使用计数器增量。计数器总量相等不能识别单个包。Just DROP 的 156 个负载 run 中，逐个核对 tagged_ingress 与 normal_drop 均相等。[逐 run 数值](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/network-values.json) · [发送窗口和统计量的计算](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/network_sample_statistics.py)

16 条合格网络 Trace 覆盖 Firewall hit/miss 各四种模式、Just DROP 和 Just TX 各四种模式。此前已按入选 run 从实验库读取 Trace 字节，对照归档 SHA-256、boot、1 MHz 设备时钟及事件字典解码。以 Firewall hit 为例，HAL 从 socket_rx 到 socket_discarded 为 295 µs。AOT、JIT、rBPF 从 driver_rx 到 driver_rx_end 分别为 315、313、783 µs。各自首事件归零可重建同一探针的事件次序和间隔。HAL 缺少驱动入口到 socket 入口的同探针观测，单探针也不能估计运行间方差。需要查原件时，从入选表按 run ID 定位实验库的 Trace artifact，并按对应模式的归档摘要核对。[入选表](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/full-settlement.json) · [HAL/AOT Trace 索引](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/hal-aot-verified-traces.json) · [JIT/rBPF Trace 索引](https://github.com/nan-mu/xpost/blob/a6b2fac982d12a77daa43515ccc132663ab9e8df/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/jit-rbpf-verified-traces.json)
