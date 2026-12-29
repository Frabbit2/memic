# Memic

语音输入用的平价 **MEMS 硅麦**，约 **20 元**、零焊接。  
**RP2040 Pico mini（`2MB Flash`）+ INMP441（MEMS）** · 免驱单声道 · `48 kHz / 24 位` · 默认 `0 dB` 原始直出（系统音量可调 `-8 ~ +32 dB` · 无滤波 · 无降噪 · 无灯）。

---

## 准备

- **RP2040 Pico mini**（已焊排针，Type-C 接口，`2MB` 闪存，引脚同 `waveshare_rp2040_zero`）
- **INMP441**（已焊排针，24 位 I²S **MEMS 数字麦克风**）
- **2.54 mm 母对母杜邦线 × 6**

> 以上三样合计约 **¥20**，全程无需电烙铁。

## 接线

![接线图](docs/wiring.svg)

| INMP441（无针面朝上） | Pico mini（Type-C 朝上） | 说明 |
| :--- | :--- | :--- |
| 上排左 `GND` | 左 #2 `GND` | 负极 |
| 上排中 `VDD` | 左 #3 **`3V3`** | **禁止接 `5V`** |
| 上排右 `SD` | 右 #5 `GP4` | 数据 |
| 下排左 `L/R` | 右 #3 `GP2` | 程序输出 `0 V`（左声道，免并线） |
| 下排右 `SCK` | 右 #6 `GP5` | 位时钟 |
| 下排中 `WS` | 右 #7 `GP6` | 字选择时钟（紧挨位时钟后一位） |

> `INMP441` 为底部进音，无排针面正中金圈小孔为拾音孔。

## 烧录

1. 从 [Releases](../../releases) 下载 `memic-v0.7.0.uf2`。
2. 保持 USB 连接，**按住 `BOOT` → 短按 `RESET` → 松开 `BOOT`**（无复位键的开发板按住 `BOOT` 再插 USB）。
3. 拖入 `RPI-RP2` 磁盘，自动重启并识别为 **`Memic v0.7`**。

## 规格

- **拾音**：`INMP441` 底部进音 **MEMS** 数字麦克风（`61 dBA` 信噪比 · `60 Hz – 15 kHz`）
- **协议**：UAC 1.0 免驱（Windows 10/11、macOS、Linux）
- **音频**：单声道，`48 kHz / 24 位`（32 位 I²S 容器高位对齐）
- **链路**：默认 `0 dB` 原始 PCM 直传，开放系统音量滑块（`-8 ~ +32 dB`，`0.5 dB` 步进，24-bit 饱和限幅），无滤波 / 无降噪 / 无自动增益
- **指示灯**：板载 `GP16` RGB 灯保持熄灭
- **实现**：Rust + `Embassy`（`embassy-rp` / `embassy-usb`）+ PIO & DMA I²S（`src/main.rs`）

## 编译

复刻仓库后修改 `src/main.rs`（引脚 / 采样率 / 增益）推送至 `main` 分支，GitHub Actions 自动编译并产出 `.uf2` 文件。

## 开源协议

Copyright © 2026 Frabbit2 · [CC BY-NC 4.0](LICENSE)