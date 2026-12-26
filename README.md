# RP2040 Pico mini + INMP441 纯净 USB 单声道麦克风

最小极简固件（无状态灯、0 dB 原始直出、无滤波、无降噪），使用官方 **Raspberry Pi Pico SDK (v2.1.1) + TinyUSB UAC2** 编译为免驱 `.uf2` 文件。

## 规格
- **协议**：USB Audio Class 2.0（免驱，Windows 10/11、macOS、Linux 即插即用）
- **格式**：单声道（Mono）、**48 kHz / 24-bit**（32-bit 容器 MSB 对齐）
- **处理**：零增益、零滤波、零降噪，直接透传 `INMP441` 原始 PCM 数据
- **目标板**：`RP2040 Pico mini`（2MB QSPI Flash，与 `waveshare_rp2040_zero` 引脚完全一致）
- **板载灯**：`GP16` WS2812 RGB 保持熄灭

## 零焊接接线（6 根母对母杜邦线）

| INMP441（黑色圆形实物图） | Pico mini 排针（Type-C 朝上） | 说明 |
| :--- | :--- | :--- |
| 上排左 `GND` | 左侧第 2 针 `GND` | 公共地 |
| 上排中 `VDD` | 左侧第 3 针 `3V3` | **严禁接 `5V`** |
| 上排右 `SD` | 右侧第 5 针 `GP4` | I2S 数据 |
| 下排左 `L/R` | 右侧第 3 针 `GP2` | 程序内拉低为 `0 V` 锁死左声道 |
| 下排中 `WS` | 右侧第 7 针 `GP6` | I2S 字选择时钟（`SCK + 1`） |
| 下排右 `SCK` | 右侧第 6 针 `GP5` | I2S 位时钟 |

## 烧录方式
1. 断开 USB，按住板上 `BOOT` 键不放再插入 Type-C 数据线。
2. 电脑弹出 **`RPI-RP2`** 盘后松开按键。
3. 把 `rp2040_inmp441_mic.uf2` 直接拖进 `RPI-RP2` 盘，板子自动重启即完成。
