# rp2040-inmp441-usb-mic

基于 **RP2040 Pico mini（`2MB Flash`）+ INMP441** 的零焊接 USB 麦克风固件。  
免驱单声道 · `48 kHz / 24 位` · 原始直出（`0 dB` · 无滤波 · 无降噪 · 无灯）。

---

## 准备

- **RP2040 Pico mini**（已焊排针，Type-C 接口，`2MB` 闪存，引脚同 `waveshare_rp2040_zero`）
- **INMP441**（已焊排针，24 位 I²S 数字麦克风）
- **2.54 mm 母对母杜邦线 × 6**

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

1. 从 [Releases](../../releases) 下载 `rp2040_inmp441_mic.uf2`。
2. 保持 USB 连接，**按住 `BOOT` → 短按 `RESET` → 松开 `BOOT`**（无复位键的开发板按住 `BOOT` 再插 USB）。
3. 拖入 `RPI-RP2` 磁盘，自动重启并识别为 **`RP2040 INMP441 USB Mic`**。

## 规格

- **协议**：UAC2 免驱（Windows 10/11、macOS、Linux）
- **音频**：单声道，`48 kHz / 24 位`（32 位容器高位对齐）
- **链路**：原始 PCM 直传，`0 dB`，无滤波 / 无降噪 / 无自动增益
- **指示灯**：板载 `GP16` RGB 灯保持熄灭
- **实现**：官方 `Pico SDK 2.1.1` + `TinyUSB` + 自写 `PIO` I²S（`src/i2s_in.pio`）

## 编译

复刻仓库后修改 `src/main.c`（引脚）或 `src/tusb_config.h`（采样率 / 位深）推送至 `main` 分支，GitHub Actions 自动编译并产出 `.uf2` 文件。

## 许可

[CC BY-NC 4.0](LICENSE)（署名-非商业性使用，禁止商用）。
