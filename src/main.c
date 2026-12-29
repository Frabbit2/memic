#include <stdlib.h>
#include <stdio.h>
#include <string.h>

#include "bsp/board_api.h"
#include "tusb.h"
#include "device/usbd_pvt.h"

#define EP_AUDIO_IN     0x81
#define AUDIO_PKT_BYTES 96

static bool    s_streaming = false;
static bool    s_ep_open   = false;
static uint8_t s_silence[AUDIO_PKT_BYTES];

static const tusb_desc_endpoint_t s_ep_desc = {
    .bLength          = 7,
    .bDescriptorType  = TUSB_DESC_ENDPOINT,
    .bEndpointAddress = EP_AUDIO_IN,
    .bmAttributes     = { .xfer = TUSB_XFER_ISOCHRONOUS, .sync = TUSB_ISO_EP_ATT_SYNCHRONOUS, .usage = TUSB_ISO_EP_ATT_DATA },
    .wMaxPacketSize   = AUDIO_PKT_BYTES,
    .bInterval        = 1,
};

static void uac1_init(void) {
    s_streaming = false;
    s_ep_open = false;
}

static bool uac1_deinit(void) {
    return true;
}

static void uac1_reset(uint8_t rhport) {
    (void)rhport;
    s_streaming = false;
    s_ep_open = false;
}

static uint16_t uac1_open(uint8_t rhport, tusb_desc_interface_t const *desc_itf, uint16_t max_len) {
    if (desc_itf->bInterfaceClass != TUSB_CLASS_AUDIO) return 0;

    uint16_t drv_len = desc_itf->bLength;
    uint8_t const *p = tu_desc_next(desc_itf);
    uint8_t const *end = ((uint8_t const *)desc_itf) + max_len;

    while (p < end) {
        uint8_t len  = tu_desc_len(p);
        uint8_t type = tu_desc_type(p);
        if (len == 0 || (p + len) > end) break;

        if (type == TUSB_DESC_INTERFACE) {
            tusb_desc_interface_t const *next_itf = (tusb_desc_interface_t const *)p;
            if (next_itf->bInterfaceNumber != desc_itf->bInterfaceNumber) {
                break;
            }
            drv_len += len;
        } else if (type == TUSB_DESC_ENDPOINT) {
            tusb_desc_endpoint_t const *ep = (tusb_desc_endpoint_t const *)p;
            if (ep->bEndpointAddress == EP_AUDIO_IN && !s_ep_open) {
                (void)usbd_edpt_open(rhport, ep);
                s_ep_open = true;
            }
            drv_len += len;
        } else {
            drv_len += len;
        }
        p += len;
    }

    return drv_len;
}

static bool uac1_control_xfer_cb(uint8_t rhport, uint8_t stage, tusb_control_request_t const *request) {
    if (stage != CONTROL_STAGE_SETUP) return true;

    if (request->bmRequestType_bit.type == TUSB_REQ_TYPE_STANDARD &&
        request->bmRequestType_bit.recipient == TUSB_REQ_RCPT_INTERFACE &&
        request->bRequest == TUSB_REQ_SET_INTERFACE &&
        tu_u16_low(request->wIndex) == 1) {

        uint8_t alt = (uint8_t)request->wValue;
        if (alt == 1) {
            if (!s_ep_open) {
                s_ep_open = usbd_edpt_open(rhport, &s_ep_desc);
            }
            s_streaming = true;
            if (s_ep_open && !usbd_edpt_busy(rhport, EP_AUDIO_IN)) {
                (void)usbd_edpt_xfer(rhport, EP_AUDIO_IN, s_silence, AUDIO_PKT_BYTES);
            }
        } else {
            s_streaming = false;
        }
        return tud_control_status(rhport, request);
    }

    // Acknowledge standard GET_INTERFACE if queried
    if (request->bmRequestType_bit.type == TUSB_REQ_TYPE_STANDARD &&
        request->bmRequestType_bit.recipient == TUSB_REQ_RCPT_INTERFACE &&
        request->bRequest == TUSB_REQ_GET_INTERFACE &&
        tu_u16_low(request->wIndex) == 1) {
        static uint8_t cur_alt;
        cur_alt = s_streaming ? 1 : 0;
        return tud_control_xfer(rhport, request, &cur_alt, 1);
    }

    return false;
}

static bool uac1_xfer_cb(uint8_t rhport, uint8_t ep_addr, xfer_result_t result, uint32_t xferred_bytes) {
    (void)result;
    (void)xferred_bytes;
    if (ep_addr == EP_AUDIO_IN && s_streaming) {
        (void)usbd_edpt_xfer(rhport, EP_AUDIO_IN, s_silence, AUDIO_PKT_BYTES);
    }
    return true;
}

static usbd_class_driver_t const s_uac1_driver[] = {
    {
        .name             = "UAC1_MIC",
        .init             = uac1_init,
        .deinit           = uac1_deinit,
        .reset            = uac1_reset,
        .open             = uac1_open,
        .control_xfer_cb  = uac1_control_xfer_cb,
        .xfer_cb          = uac1_xfer_cb,
        .sof              = NULL,
    }
};

usbd_class_driver_t const *usbd_app_driver_get_cb(uint8_t *driver_count) {
    *driver_count = 1;
    return s_uac1_driver;
}

int main(void) {
    board_init();
    tud_init(BOARD_TUD_RHPORT);
    if (board_init_after_tusb) {
        board_init_after_tusb();
    }

    while (1) {
        tud_task();
    }
}