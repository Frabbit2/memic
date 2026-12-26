#ifndef _TUSB_CONFIG_H_
#define _TUSB_CONFIG_H_

#ifdef __cplusplus
extern "C" {
#endif

//--------------------------------------------------------------------
// COMMON CONFIGURATION
//--------------------------------------------------------------------
#ifndef CFG_TUSB_MCU
#define CFG_TUSB_MCU                OPT_MCU_RP2040
#endif

#define CFG_TUSB_OS                 OPT_OS_PICO
#define CFG_TUSB_RHPORT0_MODE       OPT_MODE_DEVICE

#define CFG_TUD_ENDPOINT0_SIZE      64

//--------------------------------------------------------------------
// DEVICE CLASSES
//--------------------------------------------------------------------
#define CFG_TUD_AUDIO               1
#define CFG_TUD_CDC                 0
#define CFG_TUD_MSC                 0
#define CFG_TUD_HID                 0
#define CFG_TUD_MIDI                0
#define CFG_TUD_VENDOR              0

//--------------------------------------------------------------------
// AUDIO CLASS CONFIGURATION (UAC2, 1-ch Mono, 48 kHz, 24-bit in 4B slot)
//--------------------------------------------------------------------
#define CFG_TUD_AUDIO_FUNC_1_DESC_LEN                       TUD_AUDIO_MIC_ONE_CH_DESC_LEN
#define CFG_TUD_AUDIO_FUNC_1_N_AS_INT                       1
#define CFG_TUD_AUDIO_FUNC_1_CTRL_BUF_SZ                    64

#define CFG_TUD_AUDIO_ENABLE_EP_IN                          1
#define CFG_TUD_AUDIO_FUNC_1_N_BYTES_PER_SAMPLE_TX          4       // 32-bit slot
#define CFG_TUD_AUDIO_FUNC_1_N_BITS_USED_PER_SAMPLE_TX      24      // 24-bit precision (INMP441 native)
#define CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX                  1       // Mono
#define CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE                    48000

// Packet size: 48 kHz * 1 ch * 4 bytes / 1000 frames/s = 192 bytes/ms (+1 extra sample margin = 196 bytes)
#define CFG_TUD_AUDIO_FUNC_1_EP_IN_SZ_MAX                   196
#define CFG_TUD_AUDIO_FUNC_1_EP_IN_SW_BUF_SZ                (CFG_TUD_AUDIO_FUNC_1_EP_IN_SZ_MAX * 4)

#define CFG_TUD_AUDIO_ENABLE_ENCODING                       0
#define CFG_TUD_AUDIO_FUNC_1_MAX_SAMPLE_RATE                48000

#ifdef __cplusplus
}
#endif

#endif /* _TUSB_CONFIG_H_ */
