#ifndef _TUSB_CONFIG_H_
#define _TUSB_CONFIG_H_

#ifdef __cplusplus
extern "C" {
#endif

#ifndef CFG_TUSB_MCU
#define CFG_TUSB_MCU                OPT_MCU_RP2040
#endif

#define CFG_TUSB_OS                 OPT_OS_PICO
#define CFG_TUSB_RHPORT0_MODE       OPT_MODE_DEVICE

#define CFG_TUD_ENABLED             1
#define CFG_TUD_ENDPOINT0_SIZE      64

#define CFG_TUD_AUDIO               1
#define CFG_TUD_CDC                 0
#define CFG_TUD_MSC                 0
#define CFG_TUD_HID                 0
#define CFG_TUD_MIDI                0
#define CFG_TUD_VENDOR              0

#define CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE                    48000
#define CFG_TUD_AUDIO_FUNC_1_DESC_LEN                       (TUD_AUDIO_DESC_IAD_LEN \
  + TUD_AUDIO_DESC_STD_AC_LEN \
  + TUD_AUDIO_DESC_CS_AC_LEN \
  + TUD_AUDIO_DESC_CLK_SRC_LEN \
  + TUD_AUDIO_DESC_INPUT_TERM_LEN \
  + TUD_AUDIO_DESC_OUTPUT_TERM_LEN \
  + TUD_AUDIO_DESC_STD_AS_INT_LEN \
  + TUD_AUDIO_DESC_STD_AS_INT_LEN \
  + TUD_AUDIO_DESC_CS_AS_INT_LEN \
  + TUD_AUDIO_DESC_TYPE_I_FORMAT_LEN \
  + TUD_AUDIO_DESC_STD_AS_ISO_EP_LEN \
  + TUD_AUDIO_DESC_CS_AS_ISO_EP_LEN)
#define CFG_TUD_AUDIO_FUNC_1_N_AS_INT                       1
#define CFG_TUD_AUDIO_FUNC_1_CTRL_BUF_SZ                    64

#define CFG_TUD_AUDIO_ENABLE_EP_IN                          1
#define CFG_TUD_AUDIO_FUNC_1_N_BYTES_PER_SAMPLE_TX          2
#define CFG_TUD_AUDIO_FUNC_1_N_BITS_USED_PER_SAMPLE_TX      16
#define CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX                  1

#define CFG_TUD_AUDIO_EP_SZ_IN                              98
#define CFG_TUD_AUDIO_FUNC_1_EP_IN_SZ_MAX                   CFG_TUD_AUDIO_EP_SZ_IN
#define CFG_TUD_AUDIO_FUNC_1_EP_IN_SW_BUF_SZ                (CFG_TUD_AUDIO_EP_SZ_IN * 2)

#ifdef __cplusplus
}
#endif

#endif /* _TUSB_CONFIG_H_ */