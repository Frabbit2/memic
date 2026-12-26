# rp2040-inmp441-usb-mic

Zero-solder USB microphone firmware for **RP2040 Pico mini (`2MB Flash`) + INMP441**.  
UAC2 · Mono · `48 kHz / 24-bit` · Raw PCM (0 dB, no DSP, no LED).

---

## 准备

- **RP2040 Pico mini**（已焊排针，Type-C，`2MB QSPI Flash`，同 `waveshare_rp2040_zero` 引脚）
- **INMP441**（已焊排针，24-bit I²S MEMS）
- **2.54 mm 母对母杜邦线 × 6**

## 接线

![Wiring Diagram](docs/wiring.svg)

| INMP441（无针面朝上） | Pico mini（Type-C 朝上） | 说明 |
| :--- | :--- | :--- |
| 上排左 `GND` | 左 #2 `GND` | Ground |
| 上排中 `VDD` | 左 #3 **`3V3`** | **禁止接 `5V`** |
| 上排右 `SD` | 右 #5 `GP4` | I²S Data |
| 下排左 `L/R` | 右 #3 `GP2` | 固件拉低为 `0 V`（左声道，省去 `GND` 并线） |
| 下排右 `SCK` | 右 #6 `GP5` | I²S BCLK |
| 下排中 `WS` | 右 #7 `GP6` | I²S LRCLK（`SCK + 1`） |

> `INMP441` 为底部进音，无排针面正中金圈小孔为拾音孔。

## 烧录

1. 从 [Releases](../../releases) 下载 `rp2040_inmp441_mic.uf2`。
2. 保持 USB 连接，**按住 `BOOT` → 短按 `RESET` → 松开 `BOOT`**（无 `RESET` 板则按住 `BOOT` 再插 USB）。
3. 拖入 `RPI-RP2` 盘，自动重启枚举为 **`RP2040 INMP441 USB Mic`**。

## 规格

- **USB**：UAC2，免驱（Windows 10/11、macOS、Linux）
- **Audio**：1ch Mono，`48 kHz / 24-bit`（32-bit slot MSB-aligned）
- **Signal**：原始 PCM 直传，0 dB，无滤波 / 无降噪 / 无 AGC
- **LED**：`GP16` WS2812 保持熄灭
- **Stack**：Pico SDK `2.1.1` + TinyUSB + custom PIO I²S (`src/i2s_in.pio`)

## 编译

Fork 后修改 `src/main.c`（引脚）或 `src/tusb_config.h`（采样率 / 位深）推送到 `main`，GitHub Actions 自动构建并输出 `.uf2` Artifact。
