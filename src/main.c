#include <stdlib.h>
#include <stdio.h>
#include <string.h>

#include "pico/stdlib.h"
#include "hardware/pio.h"
#include "hardware/gpio.h"
#include "hardware/clocks.h"
#include "tusb.h"

#include "i2s_in.pio.h"

#define PIN_I2S_LR          2   // GP2 -> INMP441 L/R (0 V)
#define PIN_I2S_SD          4   // GP4 <- INMP441 SD
#define PIN_I2S_SCK         5   // GP5 -> INMP441 SCK, GP6 -> WS

#define SAMPLE_RATE         CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE
#define SAMPLES_PER_FRAME   (SAMPLE_RATE / 1000)

static uint32_t sampFreq;
static audio_control_range_4_n_t(1) sampleFreqRng;

static PIO  i2s_pio = pio0;
static uint i2s_sm  = 0;

#define RING_SIZE       512u
#define RING_MASK       (RING_SIZE - 1u)
static int16_t  pcm_ring[RING_SIZE];
static uint32_t ring_w = 0;
static uint32_t ring_r = 0;
static int16_t  frame_buf[SAMPLES_PER_FRAME];

static inline uint32_t ring_count(void) {
    return (ring_w - ring_r) & RING_MASK;
}

static void drain_i2s_task(void) {
    static uint32_t word_idx = 0;
    while (!pio_sm_is_rx_fifo_empty(i2s_pio, i2s_sm)) {
        uint32_t raw = pio_sm_get(i2s_pio, i2s_sm);
        if ((word_idx & 1u) == 1u) {
            int16_t s16 = (int16_t)((int32_t)raw >> 16);
            if (ring_count() < RING_MASK) {
                pcm_ring[ring_w & RING_MASK] = s16;
                ring_w++;
            } else {
                ring_r++;
                pcm_ring[ring_w & RING_MASK] = s16;
                ring_w++;
            }
        }
        word_idx++;
    }
}

int main(void) {
    gpio_init(PIN_I2S_LR);
    gpio_set_dir(PIN_I2S_LR, GPIO_OUT);
    gpio_put(PIN_I2S_LR, 0);
    gpio_pull_down(PIN_I2S_SD);

    sampFreq = SAMPLE_RATE;
    sampleFreqRng.wNumSubRanges = 1;
    sampleFreqRng.subrange[0].bMin = SAMPLE_RATE;
    sampleFreqRng.subrange[0].bMax = SAMPLE_RATE;
    sampleFreqRng.subrange[0].bRes = 0;

    uint offset = pio_add_program(i2s_pio, &i2s_in_program);
    i2s_in_program_init(i2s_pio, i2s_sm, offset, PIN_I2S_SD, PIN_I2S_SCK, SAMPLE_RATE);
    pio_sm_set_enabled(i2s_pio, i2s_sm, true);

    tud_init(0);

    while (1) {
        tud_task();
        drain_i2s_task();
    }
}

bool tud_audio_set_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request, uint8_t *pBuff) {
    (void)rhport; (void)p_request; (void)pBuff;
    return false;
}

bool tud_audio_get_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    uint8_t ctrlSel  = TU_U16_HIGH(p_request->wValue);
    uint8_t entityID = TU_U16_HIGH(p_request->wIndex);

    if (entityID == 4 && ctrlSel == AUDIO_CS_CTRL_SAM_FREQ) {
        if (p_request->bRequest == AUDIO_CS_REQ_CUR) {
            return tud_control_xfer(rhport, p_request, &sampFreq, sizeof(sampFreq));
        } else if (p_request->bRequest == AUDIO_CS_REQ_RANGE) {
            return tud_control_xfer(rhport, p_request, &sampleFreqRng, sizeof(sampleFreqRng));
        }
    }
    return false;
}

bool tud_audio_tx_done_pre_load_cb(uint8_t rhport, uint8_t itf, uint8_t ep_in, uint8_t cur_alt_setting) {
    (void)rhport; (void)itf; (void)ep_in;
    if (cur_alt_setting != 1) return true;
    for (uint32_t i = 0; i < SAMPLES_PER_FRAME; i++) {
        if (ring_count() > 0) {
            frame_buf[i] = pcm_ring[ring_r & RING_MASK];
            ring_r++;
        } else {
            frame_buf[i] = 0;
        }
    }
    tud_audio_write(frame_buf, (uint16_t)(SAMPLES_PER_FRAME * sizeof(int16_t)));
    return true;
}

bool tud_audio_set_itf_close_EP_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    (void)rhport; (void)p_request;
    ring_r = 0;
    ring_w = 0;
    return true;
}