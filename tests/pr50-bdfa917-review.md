# PR50 在 bdfa917 的审核实测

在 [GitHub bdfa917](https://github.com/nan-mu/xpost/tree/bdfa91747adb338ae7434179b31d161c48144ad9) 上，审核者核对了原始 DEV 和网络记录，并在隔离 PostgreSQL 复现了合法批次写入失败。已归档板测有效；下列反例用于修复验收逻辑。

## DEV 原件与错误副本

从既定 `strcmp` 向量重建 8,258 字节请求和 golden，摘要分别为 `4165f0d96cb46f9a2309714298eb45c2f99069cfd7f18a8ba1aff938e27e23e0` 和 `efda8be4c67f195977a44fec55aadb9c78a26e70c52a12b66fc5846e2b80114a`。逐 run 解码 44 个 NMS1 快照，核对 22 个 run 的固件、boot、epoch、时钟窗口和调用计数。482 批的输出摘要和固定 golden 相符。四个主条件依次为原始 Flash、屏蔽中断的 Flash、内联 Flash 和内联 RAM；每组单 boot 的均值为 4.731、4.056、2.203、1.294 µs/轮。[DEV 记录和向量](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/README.md#L10-L29)

以 RAM run `27bc36f5-7c9a-461f-bb1e-95b7a54e59ac` 为输入，在独立副本分别做两项验证。仅把 run 的 `firmware_sha256` 从 RAM 的 `33871f6f…` 改成原始 Flash 的 `48ac5a08…`，旧版 `replay_timing` 通过，得到同一张计时表。单独取另一份原始副本，删除其末批并将该 run 的 `expected_batches` 从 24 改为 23，旧版也接受。两次均保留外部条件清单和设备快照原样。[条件和 run ID](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/timing.json#L185-L205)

## PostgreSQL 写入

在隔离 PostgreSQL 16.2 载入完整规范 DDL，向 HAL EXB2 表写入一条 8,258 字节的合格记录。保留规范等式，再加 `CHECK (octet_length(actual_bytes) < 8258) NOT VALID`。目录中两条约束同时存在，下一条合法写入被附加约束以 SQLSTATE `23514` 拒绝，原合格行仍在。现有校验器会过滤这条附加约束。修前的三条 Rust 入口在此次审核中经源码核对，执行端需补实际入口结果。[校验器](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/db/protocol_v1.rs#L152-L184) · [采集后持久化](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/exam/exec_bench.rs#L584-L608)

只读查询 `experiments.release` 的四张 EXB2 批次表，各有三条已验证的规范长度等式，未见未验证的 CHECK。该结果反映审核时的正式库状态。

## 固件摘要

下表核对了 HAL Firmware ELF。历史身份取自 PR48 Full 的入选配置，重建身份取自相应 workload 的构建记录。[Full manifest](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/campaign-manifest.json) · [matmul 重建](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/machine-code.md#L80-L91) · [strcmp 原始 Flash 构建](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/timing.json#L29-L35)

| HAL workload | 历史实测 SHA-256 | 重建 SHA-256 |
| --- | --- | --- |
| strcmp | `d4f25486dd998cbda97074fc44139fa022861b0d0b97ed60170f6ba0287916df` | `48ac5a0883904aacb2195750b8b8e173fb4731359bc51bc4ee7b5910887b2f44` |
| matmul | `9fdc311b7548740aa4967239bde0c79e2dc2ea2b073eb5fe74dd77136ca24e7b` | `c4228bf9ffda1274a5eed1c8b1af4068ca4b9666f20357422f6587e69d232932` |

## 四份输出与恢复记录

从 PR48 Full 归档按[复算入口](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/medium/pr50/README.md#L8-L24)在新的输出目录重放。Python 3.12.16 下，三个网络文件与提交完全一致，`exb2-timing.json` 仅有五个样本标准差值各相差一个浮点间距。固定 HAL strcmp 的标准差由文件中的 0.5682448611489788 复算为 0.5682448611489789 µs/轮。两者在报告精度下均为 0.568。

468 个网络负载 run 与入选集合对应。156 个 Just DROP run 的带标签入口数与正常 DROP 数相等。16 条 Trace 的原始长度与摘要已和正式库只读回查对照。目标 4,000 包/s 的 rBPF Just TX 实际提交 3,370.51 包/s，得到 72.17 个有效回包/s，相对成功提交的丢失为 97.85%。2×2 matmul 保留首批与逐 run 去首批后的 HAL−AOT 差分别为 6.844 和 2.139 µs/轮。[网络与计时表](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/medium/pr50/README.md)

Full HAL strcmp 与 standalone JIT matmul 各有一个零批失败及关联重试；后者重试完成 100 批、300 轮。另一次只是终端回执丢失，322 个键已经入库，对账时设备写操作为零。[恢复与原始记录入口](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/README.md#L175-L197)
