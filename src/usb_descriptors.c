#include <string.h>
#include "bsp/board_api.h"
#include "tusb.h"

#define AUDIO_SUBCLASS_CONTROL   0x01
#define AUDIO_SUBCLASS_STREAMING 0x02

// Pure single-function UAC 1.0 device (loads Windows native usbaudio.sys, not usbccgp/usbaudio2)
tusb_desc_device_t const desc_device = {
    .bLength            = sizeof(tusb_desc_device_t),
    .bDescriptorType    = TUSB_DESC_DEVICE,
    .bcdUSB             = 0x0110,
    .bDeviceClass       = 0x00,
    .bDeviceSubClass    = 0x00,
    .bDeviceProtocol    = 0x00,
    .bMaxPacketSize0    = CFG_TUD_ENDPOINT0_SIZE,

    .idVendor           = 0xCAFE,
    .idProduct          = 0x4014,
    .bcdDevice          = 0x0500,

    .iManufacturer      = 0x01,
    .iProduct           = 0x02,
    .iSerialNumber      = 0x03,

    .bNumConfigurations = 0x01
};

uint8_t const *tud_descriptor_device_cb(void) {
    return (uint8_t const *)&desc_device;
}

#define ITF_AC           0
#define ITF_AS           1
#define EP_AUDIO_IN      0x81
#define AUDIO_PKT_BYTES  96   // 48 kHz * 1 ch * 2 B / 1000
#define AC_TOTAL_LEN     30   // 9 (header) + 12 (IT) + 9 (OT)
#define CONFIG_TOTAL_LEN 100  // 9 + 9 + 30 + 9 + 9 + 7 + 11 + 9 + 7

uint8_t const desc_configuration[] = {
    // Configuration Descriptor (9)
    9, TUSB_DESC_CONFIGURATION,
    U16_TO_U8S_LE(CONFIG_TOTAL_LEN),
    2,      // bNumInterfaces
    1,      // bConfigurationValue
    0,      // iConfiguration
    0x80,   // bmAttributes (bus powered)
    50,     // bMaxPower (100 mA)

    // Standard AC Interface Descriptor (9)
    9, TUSB_DESC_INTERFACE, ITF_AC, 0, 0, TUSB_CLASS_AUDIO, AUDIO_SUBCLASS_CONTROL, 0, 0,

    // Class-specific AC Interface Header (9)
    9, 0x24, 0x01,
    0x00, 0x01,                         // bcdADC = 1.00
    U16_TO_U8S_LE(AC_TOTAL_LEN),
    1,                                  // bInCollection
    ITF_AS,                             // baInterfaceNr[0]

    // Input Terminal Descriptor: Generic Microphone (12)
    12, 0x24, 0x02,
    1,                                  // bTerminalID
    0x01, 0x02,                         // wTerminalType = 0x0201 (Microphone)
    0,                                  // bAssocTerminal
    1,                                  // bNrChannels = 1
    0x00, 0x00,                         // wChannelConfig (mono)
    0,                                  // iChannelNames
    0,                                  // iTerminal

    // Output Terminal Descriptor: USB Streaming (9)
    9, 0x24, 0x03,
    2,                                  // bTerminalID
    0x01, 0x01,                         // wTerminalType = 0x0101 (USB Streaming)
    0,                                  // bAssocTerminal
    1,                                  // bSourceID = Input Terminal 1
    0,                                  // iTerminal

    // Standard AS Interface Alt 0: idle, 0 endpoints (9)
    9, TUSB_DESC_INTERFACE, ITF_AS, 0, 0, TUSB_CLASS_AUDIO, AUDIO_SUBCLASS_STREAMING, 0, 0,

    // Standard AS Interface Alt 1: active, 1 ISO IN endpoint (9)
    9, TUSB_DESC_INTERFACE, ITF_AS, 1, 1, TUSB_CLASS_AUDIO, AUDIO_SUBCLASS_STREAMING, 0, 0,

    // Class-specific AS General Interface Descriptor (7)
    7, 0x24, 0x01,
    2,                                  // bTerminalLink = Output Terminal 2
    1,                                  // bDelay = 1 frame
    0x01, 0x00,                         // wFormatTag = PCM (0x0001)

    // Class-specific AS Type I Format Descriptor: 1 ch, 16-bit, 48 kHz (11)
    11, 0x24, 0x02,
    1,                                  // bFormatType = TYPE_I
    1,                                  // bNrChannels = 1
    2,                                  // bSubframeSize = 2 bytes
    16,                                 // bBitResolution = 16 bits
    1,                                  // bSamFreqType = 1 discrete rate
    0x80, 0xBB, 0x00,                   // 48000 Hz (24-bit LE)

    // Standard AS Isochronous Audio Data Endpoint Descriptor (9, UAC1 format)
    9, TUSB_DESC_ENDPOINT,
    EP_AUDIO_IN,                        // bEndpointAddress = 0x81 (IN)
    0x0D,                               // bmAttributes: Isochronous | Synchronous | Data
    U16_TO_U8S_LE(AUDIO_PKT_BYTES),     // wMaxPacketSize = 96 bytes
    1,                                  // bInterval = 1 ms
    0,                                  // bRefresh
    0,                                  // bSynchAddress

    // Class-specific AS Isochronous Audio Data Endpoint Descriptor (7)
    7, 0x25, 0x01,
    0x00,                               // bmAttributes (no sampling freq / pitch ctrl)
    0,                                  // bLockDelayUnits
    0x00, 0x00                          // wLockDelay
};

TU_VERIFY_STATIC(sizeof(desc_configuration) == CONFIG_TOTAL_LEN, "UAC1 config descriptor length mismatch");

uint8_t const *tud_descriptor_configuration_cb(uint8_t index) {
    (void)index;
    return desc_configuration;
}

static char const *string_desc_arr[] = {
    (const char[]){0x09, 0x04},     // 0: English
    "DIY Audio",                    // 1: Manufacturer
    "Memic v0.5",                   // 2: Product
    NULL,                           // 3: Serial
};

static uint16_t _desc_str[32 + 1];

uint16_t const *tud_descriptor_string_cb(uint8_t index, uint16_t langid) {
    (void)langid;
    size_t chr_count;

    if (index == 0) {
        memcpy(&_desc_str[1], string_desc_arr[0], 2);
        chr_count = 1;
    } else if (index == 3) {
        chr_count = board_usb_get_serial(_desc_str + 1, 32);
    } else {
        if (index >= sizeof(string_desc_arr) / sizeof(string_desc_arr[0])) return NULL;
        const char *str = string_desc_arr[index];
        chr_count = strlen(str);
        if (chr_count > 32) chr_count = 32;
        for (size_t i = 0; i < chr_count; i++) {
            _desc_str[1 + i] = str[i];
        }
    }

    _desc_str[0] = (uint16_t)((TUSB_DESC_STRING << 8) | (2 * chr_count + 2));
    return _desc_str;
}