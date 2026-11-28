# 用发布镜像完成 XPOST EXB2

独立 EXB2 需要用同一版发布产物覆盖三个 XPOST 后端，并交付能与现有 HAL 对照的真机数据。发布版 `v0.1.2` 把目标地址绑定留给消费者。XPOST Agent 负责按实际 Firmware ELF 的布局生成可装载的 XDP ELF。

本轮覆盖 EXB2 的 AOT、JIT 和 rBPF，以及它们依赖的部署、串口收包和采集路径。既有 HAL 数据作为对照。网络、Case 和现有 HAL 入口继续沿用各自配置。新增结果写入 Protocol V1 的 `experiments.release`，已有记录保留原产物和时钟身份。
