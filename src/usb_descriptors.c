#include <string.h>
#include "tusb.h"
#include "pico/unique_id.h"

tusb_desc_device_t const desc_device = {
    .bLength            = sizeof(tusb_desc_device_t),
    .bDescriptorType    = TUSB_DESC_DEVICE,
    .bcdUSB             = 0x0200,
    .bDeviceClass       = TUSB_CLASS_MISC,
    .bDeviceSubClass    = MISC_SUBCLASS_COMMON,
    .bDeviceProtocol    = MISC_PROTOCOL_IAD,
    .bMaxPacketSize0    = CFG_TUD_ENDPOINT0_SIZE,

    .idVendor           = 0xCAFE,
    .idProduct          = 0x4012,
    .bcdDevice          = 0x0300,

    .iManufacturer      = 0x01,
    .iProduct           = 0x02,
    .iSerialNumber      = 0x03,

    .bNumConfigurations = 0x01
};

uint8_t const *tud_descriptor_device_cb(void) {
    return (uint8_t const *)&desc_device;
}

enum {
    ITF_NUM_AUDIO_CONTROL = 0,
    ITF_NUM_AUDIO_STREAMING,
    ITF_NUM_TOTAL
};

#define EPNUM_AUDIO_IN   0x01
#define CONFIG_TOTAL_LEN (TUD_CONFIG_DESC_LEN + CFG_TUD_AUDIO_FUNC_1_DESC_LEN)

// Minimal UAC2 1-ch mic descriptor: NO Feature Unit volume/mute controls (bisect Windows hang)
#define MEMIC_MIC_DESC_LEN (TUD_AUDIO_DESC_IAD_LEN \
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

uint8_t const desc_configuration[] = {
    TUD_CONFIG_DESCRIPTOR(1, ITF_NUM_TOTAL, 0, CONFIG_TOTAL_LEN, 0x00, 100),

    TUD_AUDIO_DESC_IAD(ITF_NUM_AUDIO_CONTROL, 0x02, 0x00),
    TUD_AUDIO_DESC_STD_AC(ITF_NUM_AUDIO_CONTROL, 0x00, 0x00),
    TUD_AUDIO_DESC_CS_AC(
        0x0200,
        AUDIO_FUNC_MICROPHONE,
        TUD_AUDIO_DESC_CLK_SRC_LEN + TUD_AUDIO_DESC_INPUT_TERM_LEN + TUD_AUDIO_DESC_OUTPUT_TERM_LEN,
        0x00
    ),
    TUD_AUDIO_DESC_CLK_SRC(0x04, AUDIO_CLOCK_SOURCE_ATT_INT_FIX_CLK, (AUDIO_CTRL_R << AUDIO_CLOCK_SOURCE_CTRL_CLK_FRQ_POS), 0x01, 0x00),
    TUD_AUDIO_DESC_INPUT_TERM(0x01, AUDIO_TERM_TYPE_IN_GENERIC_MIC, 0x03, 0x04, 0x01, AUDIO_CHANNEL_CONFIG_NON_PREDEFINED, 0x00, 0x0000, 0x00),
    TUD_AUDIO_DESC_OUTPUT_TERM(0x03, AUDIO_TERM_TYPE_USB_STREAMING, 0x01, 0x01, 0x04, 0x0000, 0x00),

    TUD_AUDIO_DESC_STD_AS_INT((uint8_t)(ITF_NUM_AUDIO_CONTROL + 1), 0x00, 0x00, 0x00),
    TUD_AUDIO_DESC_STD_AS_INT((uint8_t)(ITF_NUM_AUDIO_CONTROL + 1), 0x01, 0x01, 0x00),
    TUD_AUDIO_DESC_CS_AS_INT(0x03, AUDIO_CTRL_NONE, AUDIO_FORMAT_TYPE_I, AUDIO_DATA_FORMAT_TYPE_I_PCM, 0x01, AUDIO_CHANNEL_CONFIG_NON_PREDEFINED, 0x00),
    TUD_AUDIO_DESC_TYPE_I_FORMAT(CFG_TUD_AUDIO_FUNC_1_N_BYTES_PER_SAMPLE_TX, CFG_TUD_AUDIO_FUNC_1_N_BITS_USED_PER_SAMPLE_TX),
    TUD_AUDIO_DESC_STD_AS_ISO_EP(0x80 | EPNUM_AUDIO_IN, (uint8_t)(TUSB_XFER_ISOCHRONOUS | TUSB_ISO_EP_ATT_SYNCHRONOUS | TUSB_ISO_EP_ATT_DATA), CFG_TUD_AUDIO_FUNC_1_EP_IN_SZ_MAX, 0x01),
    TUD_AUDIO_DESC_CS_AS_ISO_EP(AUDIO_CS_AS_ISO_DATA_EP_ATT_NON_MAX_PACKETS_OK, AUDIO_CTRL_NONE, AUDIO_CS_AS_ISO_DATA_EP_LOCK_DELAY_UNIT_UNDEFINED, 0x0000)
};

uint8_t const *tud_descriptor_configuration_cb(uint8_t index) {
    (void)index;
    return desc_configuration;
}

static char serial_str[2 * PICO_UNIQUE_BOARD_ID_SIZE_BYTES + 1];

static char const *string_desc_arr[] = {
    (const char[]){0x09, 0x04},     // 0: English
    "DIY Audio",                    // 1: Manufacturer
    "Memic v0.3",                   // 2: Product (includes version)
    serial_str,                     // 3: Serial
    "Memic v0.3",                   // 4: Audio Interface
};

static uint16_t _desc_str[32];

uint16_t const *tud_descriptor_string_cb(uint8_t index, uint16_t langid) {
    (void)langid;
    size_t chr_count;

    if (index == 0) {
        memcpy(&_desc_str[1], string_desc_arr[0], 2);
        chr_count = 1;
    } else {
        if (index == 3 && serial_str[0] == '\0') {
            pico_get_unique_board_id_string(serial_str, sizeof(serial_str));
        }
        if (index >= sizeof(string_desc_arr) / sizeof(string_desc_arr[0])) {
            return NULL;
        }
        const char *str = string_desc_arr[index];
        chr_count = strlen(str);
        if (chr_count > 31) chr_count = 31;
        for (size_t i = 0; i < chr_count; i++) {
            _desc_str[1 + i] = str[i];
        }
    }

    _desc_str[0] = (uint16_t)((TUSB_DESC_STRING << 8) | (2 * chr_count + 2));
    return _desc_str;
}