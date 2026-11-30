# v0.1.3 全量实验的合格判据

## MODIFIED Requirements

### Requirement: 正式 all 按本轮合格结果结算

使用同一新 campaign，在实际 ESP32-C3 上完成两阶段已定义的 29 个逻辑单元。下表展开为独立预期键。每个键允许有多次尝试，最终只取一个身份兼容、原始证据完整的合格 run。

| 实验 | 模式、输入与重复 | 合格键 |
| --- | --- | ---: |
| Firewall、Just DROP、Just TX 的 Metrics | 每项 HAL/AOT/JIT/rBPF × 13 个 PPS × 3 次。PPS 为 400、600、800、1000、1200、1400、1600、2000、2400、2800、3200、3600、4000。每次发送 30 秒、观察 1 秒，保留抓包导出尾段 | 468 |
| 三项网络 Trace | 四模式各取 Firewall hit/miss、Just DROP、Just TX 各一次 | 16 |
| 固定输入 EXB2 | 四模式 × noop、prime、log2、copy、fletcher32、bsort、strcmp、matmul × 每项 5 次，每次 100 个合格 batch，每 batch 3 个内部轮次 | 160 |
| Case | 按既有设计，只在 AOT 以单次 A→B 发布采一条连续流量 Trace | 1 |
| **合计** | 阶段一 HAL/AOT 322，阶段二 JIT/rBPF 加 AOT Case 323 | **645** |

[原 Full 运行定义](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/procedures/medium.md) · [固定输入和重复参数](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/common/src/exam/exb2.rs)

#### Scenario: 同一设备从 Medium 和独立 Full 入口运行

- **WHEN** 新建两阶段 Medium，使用 400/1400/4000 PPS，每速率两次，发送 5 秒、观察 250 ms。网络 Metrics 共 72 键，网络 Trace 16 键，EXB2 为四模式 × 八项 × 两次、每次一批，共 64 键。逐阶段各验 76 个合格键，合计 152。
- **WHEN** 只选 `exec_bench`，`workloads=[]`、初始 `retry_run_ids=[]`，分别覆盖 HAL 及 AOT/JIT/rBPF 的全部八项。独立 `sampling="medium"` 应有 64 个合格 run（每组合两次，每次一批、三轮）。独立 `sampling="full"` 的 HAL 应有 40 个、XPOST 应有 120 个合格 run（每组合五次、每次一百批）。使用各自实际存储的本轮 run ID、XPOST Full 的 plan manifest、原始行和重试关系对账；与正式 all 及两阶段 Medium 分开结算。

#### Scenario: 一个历史已成功的键与一个新失败的键

- **WHEN** 启动本轮正式采集，数据库中已有相同 workload、速率或模式的旧成功记录，当前又有一次失败或只收了 99 个 batch。
- **THEN** 对每个旧成功键仍发生本轮真实执行。当前失败键在补齐前是缺项。用独立枚举的期望键与所选合格 run 双向做差，报告缺键、重复入选、错版本、错条件、异常额外键和 retry 关系。分开的诊断、先导、独立 Full、历史 attempts 不进入正式 645。固定输入部分应能还原 16,000 个合格 batch 与 48,000 个完成轮次。

#### Scenario: 第八项真正执行了矩阵乘法

- **WHEN** HAL 和三个 XPOST 后端处理 task 7，n=2，rounds=3，seed=1，A 为 `[[1,2],[3,4]]`，B 为 `[[5,6],[7,8]]`。
- **THEN** 矩阵 scratch 完整等于 `[[19,22],[43,50]]`，结果字为 19、50，digest 为 `0x91eee432`，status=0，completed=3；XDP 成功动作是 PASS(2)，HAL 按原生接口核验。将 8,258 字节响应（含 header、输入、scratch、padding）与独立 golden 逐字节比较。用非对称及非 2×2 输入排除写死结果。其余七项也须校验各自完整输出。[EXB2 ABI 与程序](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/docs/benchmarks.md) · [matmul 期望文件](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/tests/fixtures/exb2/matmul.expected.bin)
- **THEN** 用 DUT 时钟从 HAL `execute::<W>` 或 XPOST `exec_call::invoke` 入口计至返回，同一窗口记录完整调用、返回和内部轮数；保留 tick、频率及 boot/epoch。延迟读取串口数据仍应得到相同的已采集 tick。按完成轮次换算 µs/round。

#### Scenario: 网络结果、Trace 与热切换可以复核

- **Firewall** 对同一窗口核对发送身份、合法包回复、黑名单已配置且命中计数差值，hit 丢包、miss 放行。按已成功发送的相应类别计算比例，标记无分母、误归属、计数回退或越界。
- **DROP/TX** 用带 run/sequence 的探针归属 DUT ingress、正常动作和 abort。区分 HAL 原生丢包与 XDP DROP。TX 以完整合法回帧、唯一回复数和成功发送数计算丢失与吞吐。用同一捕获时钟的发出与首个正确回复计算 RTT，保留重复、迟到、损坏、capture drop、时钟和尾段。无归属/捕获无效的结果不能当作 100% 丢包或零延时。
- **Case** 持续发送带 run/seq 的 40 字节 JTX1 UDP 探针。A=case_swap（版本 2），B=case_mark_idle（版本 1），检查 CAS2 标记、完整回复和 policy generation。保留同一 run 的 pcap、实际 A/B 身份、DUT 的 publish 边界与 Trace；给出 DUT 切换延时以及主机同钟上观察到的服务中断/可界定区间、丢包和乱序。报告探针间隔与不确定度。预热、主机指令往返或两个 clock domain 直接相减都不能作为切换时间。

## ADDED Requirements

### Requirement: 补齐历史留下的对照，单独保留条件和样本

#### Scenario: helper 与 TX 对照

- **WHEN** 在 Firewall 追踪 hit/miss 时，按实际 helper id 报告调用数、成对 DUT tick 与耗时；按当前正式测量框架做必要的开销对照。适用的 lookup 诊断保留 Firewall 在 400/1400/4000 PPS 的 hit/miss，以及 Just TX 在 1400 PPS 的计时开/关配对；最小 DROP 无 lookup。沿用正式 runner 和 Protocol V1，不恢复已退役的 standalone lookup 入口。
- **WHEN** 比较 Just TX 的 copy/zero-copy，在相同模式、PPS、载荷、队列设置、捕获及预热条件下配对，覆盖 1600、2000 PPS 及相邻对照点。至少在出现退化的 AOT 上做同模式两条路径，报告各结论的模式范围。各条件保留重复、路径身份证据、有效包、吞吐、丢包、RTT 和队列/RX 回收观测。跨模式比较可作为背景。
- **THEN** 独立报告观察到的差异、噪声、证据局限和对 RX buffer 持有假说的结论。结果方向不影响是否合格。[缺项与研究问题](https://github.com/nan-mu/xpost/issues/40)

#### Scenario: 扫描数据规模并复核已报告的计时与传输异常

- **WHEN** 完成固定输入主采集后，对各可变规模 workload 预先记录小、中、大等可区分的合法规模、输入生成规则、seed/variant、轮次与重复数，在四模式使用相同输入和期望。以 ABI 的 `n`、字节数、元素个数或矩阵阶数表达规模。矩阵可取 2、4、8 阶作为可执行起点。noop 只有 n=0，作为固定开销基线。每个采样点有多次独立运行，保留正确输出和 DUT 波动。边界诊断与性能网格分开。
- **THEN** 从输入身份、正确性和采样原始数据能重绘各 workload 的规模曲线。对所选合法规模遇到预算耗尽要定位和修复，保留故障行并重跑；更改 repetitions 或丢掉跑不通的模式不能充当规模实验。
- **THEN** 用本轮未裁剪的样本按 run、batch index、boot/epoch 分层，复核 [首批尖峰](https://github.com/nan-mu/xpost/issues/43)、[matmul/strcmp 奇偶波动](https://github.com/nan-mu/xpost/issues/44)、[DUT 时钟量化](https://github.com/nan-mu/xpost/issues/45)和[传输可靠性](https://github.com/nan-mu/xpost/issues/46)。对可复现故障修复并比较前后证据；若尚不能判别原因，给出已检验假说与证据边界。首批、慢批和失败尝试均可追溯。

### Requirement: 图表和结论从新数据重建

在开放 PR 给出各 suite 命令、退出结果和 skipped/ignored 实际处置，列明所有新 campaign/plan 和 accepted run ID 映射、原始 SQL/数据、采集配置、实现 SHA、固件/发布身份、原始失败与重试。保留本轮台架与阶段耗时、设备操作次数，在 `analysis/` 提供可复现图表和数据入口。

固定输入 EXB2 画八组柱，每组 HAL、AOT、JIT、rBPF 各一柱，颜色按模式固定。柱高取五个 run 均值的平均，误差棒取五个 run 均值的样本标准差（ddof=1），保留首批，标 µs/round。网络按 PPS 与工作负载给出合格曲线、重复数与离散程度，配对 TX 保留路径区分。Case 分别呈现 DUT 与 pcap 时序，另列规模扫描。独立执行者从本轮新库记录能复算每项图值。未齐时图上标明缺项，PR 的全量状态保持未完成。
