# Memic

基于 **RP2040 Pico mini（`2MB Flash`）** 与 **INMP441** 的免焊低成本 USB MEMS 麦克风，面向语音输入场景（约 ¥20）。  
免驱单声道 · `48 kHz / 24 位` · 默认 `0 dB` 原始 PCM 直传（系统音量可调 `-8 ~ +32 dB` · 无滤波 · 无降噪）。

---

## 准备

- **RP2040 Pico mini**（已焊排针，Type-C 接口，`2MB` 闪存，引脚同 `waveshare_rp2040_zero`）
- **INMP441**（已焊排针，24 位 I²S **MEMS 数字麦克风**）
- **2.54 mm 母对母杜邦线 × 6**

> 以上三样合计约 **¥20**，全程无需电烙铁。

## 接线

![接线图](docs/wiring.svg)

> 下表与上图均按 **两块板子的插针面朝向自己** 绘制（`INMP441` 竖放），直接照插，无需翻面。

| INMP441（插针面朝上 · 竖放） | Pico mini（插针面朝上 · Type-C 朝上） | 说明 |
| :--- | :--- | :--- |
| 左列上 `GND` | 右 #2 `GND` | 负极 |
| 左列中 `VDD` | 右 #3 **`3V3`** | **禁止接 `5V`** |
| 左列下 `SD` | 左 #5 `GP4` | 数据 |
| 右列上 `L/R` | 左 #3 `GP2` | 程序输出 `0 V`（左声道，免并线） |
| 右列中 `WS` | 左 #7 `GP6` | 字选择时钟（紧挨位时钟后一位） |
| 右列下 `SCK` | 左 #6 `GP5` | 位时钟 |

> `INMP441` 拾音孔在背面（黑色丝印面正中金圈小孔），装壳时该面朝向出音孔。

## 烧录

1. 从 [Releases](../../releases) 下载固件（二选一）：
   - `memic-v1.0.0.uf2`：无灯版（识别为 **`Memic v1.0.0`**）
   - `memic-v1.0.0-led.uf2`：开灯版（识别为 **`Memic v1.0.0 LED`**，`GP16` <img src="docs/led-standby.svg" width="10" height="10" alt="青蓝"> 青蓝待机 / <img src="docs/led-recording.svg" width="10" height="10" alt="翠绿"> 翠绿录音 / <img src="docs/led-muted.svg" width="10" height="10" alt="暗红"> 暗红静音）
2. 保持 USB 连接，**按住 `BOOT` → 短按 `RESET` → 松开 `BOOT`**（无复位键的开发板按住 `BOOT` 再插 USB）。
3. 拖入 `RPI-RP2` 磁盘，自动重启即可使用。

## 规格

- **拾音**：`INMP441` 底部进音 **MEMS** 数字麦克风（`61 dBA` 信噪比 · `60 Hz – 15 kHz`）
- **协议**：UAC 1.0 免驱（Windows 10/11、macOS、Linux）
- **音频**：单声道，`48 kHz / 24 位`（32 位 I²S 容器高位对齐）
- **链路**：默认 `0 dB` 原始 PCM 直传，开放系统音量滑块（`-8 ~ +32 dB`，`0.5 dB` 步进，24-bit 饱和限幅），无滤波 / 无降噪 / 无自动增益
- **稳定**：RP2040 双核分工（`Core 1` 独占读 PIO、`Core 0` 处理 USB）+ 2048 采样环形缓冲 + 自适应漂移补偿 + 10 ms 淡入
- **实现**：Rust + `Embassy`（`embassy-rp` / `embassy-usb`）

## 编译

复刻仓库后推送至 `main` 分支，GitHub Actions 自动同时产出 `memic.uf2`（无灯版）与 `memic-led.uf2`（开灯版）。

## 开源协议

Copyright © 2026 Frabbit2 · [CC BY-NC 4.0](LICENSE)