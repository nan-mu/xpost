# PR50 首轮审核复算记录

审核对象为 [7f456fed](https://github.com/nan-mu/xpost/tree/7f456fed62edc4eea0e58b9410e8dc5067ef780b)。本记录来自归档复算、生产代码阅读和只读 Trace 回查。当前 PR 缺少网络结果和历史波动的完整验收，新任务书要求把对应分析纳入 PR。

## 固定输入与首批

从 [DEV 原始记录](https://github.com/nan-mu/xpost/blob/7f456fed62edc4eea0e58b9410e8dc5067ef780b/analysis/dev/hal-strcmp/runs.jsonl.gz)解码 NMS1 起止快照，核对 run、boot、固件摘要、计数增量和有序时钟窗口。按独立固定向量重建 8,258 字节的请求与 golden。22 个 run 共 482 批的输出长度、摘要与 golden 相符。每批三轮，1 MHz 设备钟，统计含全部批次。原始 Flash 和最终内联 RAM 的均值分别为 4.731 和 1.294 µs/轮，run 间 CV 分别为 15.38% 和 1.40%。内联 Flash 与内联 RAM 每个 run 的首批分别为 65–96 和 3–4 µs/批，后续批平均 3.704 和 3.887 µs/批。四个主条件各用一个 boot。这项复算支持保留已有板测。

从[历史批次与计时基线](hal-exb2-baseline.md)所指的 Full 导出取五个合格 HAL run。按 sample_index 排序，以设备 tick 差除以三得到 µs/轮。去掉每个 run 的首批后，两个 workload 的 run 间样本标准差均上升；固定 matmul 的第一 run 仍有奇偶差，具体值见该附件。对 scale 的 2×2 matmul，全部批次的 HAL/AOT 是 11.844/5.000 µs/轮，每 run 只取第 2–5 批则为 7.083/4.944 µs/轮。首批放大了平均差距，余下批次也出现倒挂。逐批数据不能把剩余耗时分配给具体指令。

## 4,000 包/s 的实际负载和返回

从 [PR48 Full 归档](https://github.com/nan-mu/xpost/tree/8496634aaf3f48b0683b590f02ced013f25aa087/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267)取 Firewall 和 Just TX 共 24 个指标 run。使用发送事实、实际纳秒窗口、Firewall token 与目标键增量、Just TX 捕获记录复算，按条件等权平均。实际提交、合法送达和目标键比率见[网络基线](network-baseline.md)。补充的 Just TX 结果如下。

| 模式 | 有效回包（包/s） | 丢失比例 |
| --- | ---: | ---: |
| HAL | 938.40 | 76.29% |
| AOT | 1,087.37 | 72.50% |
| JIT | 1,141.79 | 71.14% |
| rBPF | 72.17 | 97.85% |

逐条解码 Just DROP 的 156 个负载 run 的 Metrics，四模式各 39 个，带标签入口数与正常 DROP 数逐 run 相等。另按入选 run ID 从实验库只读取得 16 条 network_trace 的原始字节。核对摘要、run、boot、epoch、probe、事件顺序和 1 MHz 设备时钟。以 Firewall hit 为例，HAL 的 socket_rx 到 socket_discarded 是 295 µs，AOT、JIT、rBPF 的 driver_rx 到 driver_rx_end 分别为 315、313、783 µs。不同起点之间缺少同探针时间差。任务书要求执行端补全所有条件的分析并链接复算依据。
